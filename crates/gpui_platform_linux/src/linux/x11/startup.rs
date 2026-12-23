use gpui_util::ResultExt as _;
use x11rb::{
    protocol::xproto::{Atom, ClientMessageEvent, ConnectionExt as _, EventMask, PropMode, Window},
    wrapper::ConnectionExt as _,
    xcb_ffi::XCBConnection,
};

use super::{XcbAtoms, check_reply, xcb_flush};

/// The bytes that one client message carries.
const CHUNK_LENGTH: usize = 20;

pub(crate) fn take_startup_id_from_environment() -> Option<String> {
    const STARTUP_ID_ENV_VAR: &str = "DESKTOP_STARTUP_ID";
    let id = std::env::var(STARTUP_ID_ENV_VAR)
        .ok()
        .filter(|id| !id.is_empty());
    // Per the startup notification spec, so that programs we launch don't inherit the ID.
    crate::linux::change_environment(STARTUP_ID_ENV_VAR, None);
    id
}

/// The launch of this program, which the desktop shows with a busy cursor or in the taskbar until
/// it hears that a window appeared.
pub(super) struct StartupSequence {
    pub(super) id: String,
}

impl StartupSequence {
    /// Marks a window as part of the launch, so that it gets the focus and the workspace of it.
    pub(super) fn add_window(&self, xcb: &XCBConnection, atoms: &XcbAtoms, window: Window) {
        check_reply(
            || "X11 ChangeProperty for _NET_STARTUP_ID failed.",
            xcb.change_property8(
                PropMode::REPLACE,
                window,
                atoms._NET_STARTUP_ID,
                atoms.UTF8_STRING,
                self.id.as_bytes(),
            ),
        )
        .log_err();
    }

    /// Tells the desktop that the program has started.
    pub(super) fn complete(
        self,
        xcb: &XCBConnection,
        atoms: &XcbAtoms,
        root: Window,
        from: Window,
    ) {
        let mut type_: Atom = atoms._NET_STARTUP_INFO_BEGIN;
        for chunk in message_chunks(&self.id) {
            check_reply(
                || "X11 SendEvent for the end of the startup sequence failed.",
                xcb.send_event(
                    false,
                    root,
                    EventMask::PROPERTY_CHANGE,
                    ClientMessageEvent::new(8, from, type_, chunk),
                ),
            )
            .log_err();
            type_ = atoms._NET_STARTUP_INFO;
        }
        xcb_flush(xcb);
    }
}

/// The message that ends the startup sequence, with the zero byte that ends the message.
fn message_chunks(id: &str) -> Vec<[u8; CHUNK_LENGTH]> {
    let id = id.replace('\\', "\\\\").replace('"', "\\\"");
    let message = format!("remove: ID=\"{id}\"\0");
    message
        .as_bytes()
        .chunks(CHUNK_LENGTH)
        .map(|bytes| {
            let mut chunk = [0; CHUNK_LENGTH];
            chunk[..bytes.len()].copy_from_slice(bytes);
            chunk
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_messages_are_escaped_and_end_with_a_zero() {
        let text = |id| String::from_utf8(message_chunks(id).concat()).unwrap();

        assert_eq!(
            text("a_TIME1"),
            format!("{:\0<40}", "remove: ID=\"a_TIME1\"")
        );
        assert_eq!(
            text(r#"a "b\c"#),
            format!("{:\0<40}", r#"remove: ID="a \"b\\c""#)
        );
        // The zero gets a message of its own when the text fills the last one.
        assert_eq!(
            text("1234567"),
            format!("{:\0<40}", "remove: ID=\"1234567\"")
        );
        assert_eq!(message_chunks("123456").len(), 1);
    }
}
