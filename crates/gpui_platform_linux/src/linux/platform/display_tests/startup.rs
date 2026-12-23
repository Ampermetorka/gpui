//! What a launcher sees of the program that it started, over a second X11 client.
use super::{Probe, x11_window};
use gpui::{AsyncApp, WindowHandle};
use x11rb::{
    connection::Connection as _,
    protocol::{
        Event,
        xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask},
    },
    rust_connection::RustConnection,
};

const VARIABLE: &str = "DESKTOP_STARTUP_ID";
const ID: &str = r#"launcher/"gpui"-1-host_TIME1234"#;

pub(super) struct Launcher {
    connection: RustConnection,
}

impl Launcher {
    /// Runs before the platform exists, which reads the ID from the environment.
    pub(super) fn launch() -> Self {
        crate::linux::change_environment(VARIABLE, Some(ID));
        let (connection, screen) = x11rb::connect(None).unwrap();
        let root = connection.setup().roots[screen].root;
        let events = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        connection
            .change_window_attributes(root, &events)
            .unwrap()
            .check()
            .unwrap();
        Self { connection }
    }

    /// Checks what the program sent to the launcher while it ran.
    pub(super) fn check(self) {
        let mut messages = Vec::new();
        while let Some(event) = self.connection.poll_for_event().unwrap() {
            let Event::ClientMessage(event) = event else {
                continue;
            };
            let name = self.connection.get_atom_name(event.type_).unwrap();
            let name = name.reply().unwrap().name;
            messages.push((String::from_utf8(name).unwrap(), event.data.as_data8()));
        }
        let mut names = messages.iter().map(|(name, _)| name.as_str());
        assert_eq!(names.next(), Some("_NET_STARTUP_INFO_BEGIN"));
        assert!(names.all(|name| name == "_NET_STARTUP_INFO"));
        let bytes = messages.iter().flat_map(|(_, bytes)| *bytes);
        assert_eq!(
            String::from_utf8(bytes.take_while(|&byte| byte != 0).collect()).unwrap(),
            r#"remove: ID="launcher/\"gpui\"-1-host_TIME1234""#
        );
    }
}

pub(super) fn check_first_window(handle: WindowHandle<Probe>, cx: &mut AsyncApp) {
    // Programs that this one starts must not take the ID for theirs.
    assert_eq!(std::env::var_os(VARIABLE), None);

    let id = x11_window(handle, cx).parse().unwrap();
    let (connection, _) = x11rb::connect(None).unwrap();
    let atom = connection.intern_atom(false, b"_NET_STARTUP_ID").unwrap();
    let atom = atom.reply().unwrap().atom;
    let property = connection
        .get_property(false, id, atom, AtomEnum::ANY, 0, 64)
        .unwrap()
        .reply()
        .unwrap();
    assert_eq!(property.value, ID.as_bytes());
}
