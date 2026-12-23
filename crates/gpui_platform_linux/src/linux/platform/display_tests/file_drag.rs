//! Drag files out of a window with the pointer, over a second X11 client that speaks XDND.
use super::{open_window, x11_window};
use async_process::Command;
use futures::{
    StreamExt,
    channel::{mpsc, oneshot},
};
use gpui::{
    AsyncApp, Empty, ExternalDragPayload, FileDragPaths, Window, WindowHandle, div, point,
    prelude::*, px,
};
use std::time::Duration;
use x11rb::{
    connection::Connection as _,
    protocol::{
        Event,
        xproto::{
            AtomEnum, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, PropMode,
            WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

const URI_LIST: &str = "file:///tmp/dragged%20file\r\nfile:///tmp/%D1%91\r\n";

struct Files;

struct DragOrigin {
    returned: mpsc::UnboundedSender<()>,
}

impl Render for DragOrigin {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_drop(cx.listener(|this, _: &Files, _, _| {
                let _ = this.returned.unbounded_send(());
            }))
            .child(
                div()
                    .id("files")
                    .size(px(96.))
                    .on_drag(Files, |_, _, _, cx| cx.new(|_| Empty))
                    .external_drag_payload(|_: &Files, _, _| {
                        let paths = ["/tmp/dragged file", "/tmp/ё"];
                        Some(ExternalDragPayload::Files(FileDragPaths::new(
                            paths.map(|path| (path.into(), false)),
                        )))
                    }),
            )
    }
}

/// What the other client got after the files entered its window.
#[derive(Debug, Eq, PartialEq)]
enum Outcome {
    Left,
    Dropped(Vec<u8>),
}

pub(super) async fn check(cx: &mut AsyncApp) {
    let (returned, mut returns) = mpsc::unbounded();
    let handle = open_window(cx, point(px(40.), px(40.)), move |_| DragOrigin {
        returned,
    })
    .await;
    let id = x11_window(handle, cx);

    for (accepts, end, expected) in [
        (
            true,
            &["mouseup", "1"][..],
            Outcome::Dropped(URI_LIST.into()),
        ),
        (false, &["mouseup", "1"], Outcome::Left),
        (true, &["key", "Escape", "mouseup", "1"], Outcome::Left),
    ] {
        let target = OtherClient::open(accepts);
        let received = cx
            .background_executor()
            .spawn(async move { target.receive() });
        drag_out(&id, &["mousemove", "700", "200", "mousemove", "710", "210"]).await;
        // The key press goes to the window that the drag started in.
        xdotool(&[&["windowfocus", &id][..], end].concat()).await;
        assert_eq!(received.await, expected);
        wait_for_end(handle, cx).await;
    }

    // The files can come back to the window.
    let inside = ["mousemove", "--window", &id, "48", "160", "mouseup", "1"];
    drag_out(&id, &inside).await;
    assert!(returns.next().await.is_some());
    wait_for_end(handle, cx).await;
    assert!(returns.try_recv().is_err());

    handle
        .update(cx, |_, window, _| window.remove_window())
        .unwrap();
}

async fn xdotool(args: &[&str]) {
    let status = Command::new("xdotool").args(args).status().await.unwrap();
    assert!(status.success());
}

/// Drags the files over the right edge of the window, and then along `path`.
async fn drag_out(id: &str, path: &[&str]) {
    let start = ["mousemove", "--window", id, "32", "32", "mousedown", "1"];
    let inside = ["mousemove", "--window", id, "64", "64"];
    let outside = ["mousemove", "550", "160"];
    xdotool(&[&start[..], &inside, &outside, path].concat()).await;
}

/// Waits until the window gives up the selection, which it does when the drag ends, and is drawn
/// again, so that the next drag can start.
async fn wait_for_end(handle: WindowHandle<DragOrigin>, cx: &mut AsyncApp) {
    let (connection, _) = x11rb::connect(None).unwrap();
    let selection = super::file_drop::atom(&connection, "XdndSelection");
    let owner = || {
        let reply = connection.get_selection_owner(selection).unwrap().reply();
        reply.unwrap().owner
    };
    while owner() != x11rb::NONE {
        cx.background_executor()
            .timer(Duration::from_millis(5))
            .await;
    }
    let (send, drawn) = oneshot::channel();
    handle
        .update(cx, |_, window, _| {
            window.refresh();
            window.on_next_frame(move |window, _| {
                window.on_next_frame(move |_, _| {
                    let _ = send.send(());
                });
            });
        })
        .unwrap();
    drawn.await.unwrap();
}

struct OtherClient {
    connection: RustConnection,
    window: u32,
    accepts: bool,
}

impl OtherClient {
    fn open(accepts: bool) -> Self {
        let (connection, screen) = x11rb::connect(None).unwrap();
        let screen = &connection.setup().roots[screen];
        let window = connection.generate_id().unwrap();
        connection
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                window,
                screen.root,
                600,
                100,
                200,
                200,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                &CreateWindowAux::new().override_redirect(1),
            )
            .unwrap();
        let client = Self {
            window,
            accepts,
            connection,
        };
        let replace = PropMode::REPLACE;
        client
            .connection
            .change_property32(
                replace,
                window,
                client.atom("XdndAware"),
                AtomEnum::ATOM,
                &[5],
            )
            .unwrap();
        client.connection.map_window(window).unwrap();
        client.connection.sync().unwrap();
        client
    }

    fn atom(&self, name: &str) -> u32 {
        super::file_drop::atom(&self.connection, name)
    }

    fn send(&self, source: u32, name: &str, data: [u32; 5]) {
        let message = ClientMessageEvent::new(32, source, self.atom(name), data);
        self.connection
            .send_event(false, source, EventMask::NO_EVENT, message)
            .unwrap();
        self.connection.flush().unwrap();
    }

    /// The dragged data as `target`, or `None` if the source refuses.
    fn read(&self, target: u32, time: u32) -> Option<Vec<u8>> {
        let (selection, property) = (self.atom("XdndSelection"), self.atom("GPUI_TEST_DATA"));
        self.connection
            .convert_selection(self.window, selection, target, property, time)
            .unwrap();
        self.connection.flush().unwrap();
        loop {
            if let Event::SelectionNotify(event) = self.connection.wait_for_event().unwrap() {
                return (event.property != x11rb::NONE).then(|| {
                    self.connection
                        .get_property(true, self.window, property, AtomEnum::ANY, 0, 1024)
                        .unwrap()
                        .reply()
                        .unwrap()
                        .value
                });
            }
        }
    }

    fn receive(self) -> Outcome {
        let uri_list = self.atom("text/uri-list");
        let [enter, position, leave, drop] =
            ["XdndEnter", "XdndPosition", "XdndLeave", "XdndDrop"].map(|name| self.atom(name));
        let copy = self.atom("XdndActionCopy");
        let mut positions = Vec::new();
        loop {
            let Event::ClientMessage(message) = self.connection.wait_for_event().unwrap() else {
                continue;
            };
            let [source, first, second, time, action] = message.data.as_data32();
            if message.type_ == enter {
                assert_eq!((first, second, time, action), (5 << 24, uri_list, 0, 0));
            } else if message.type_ == position {
                assert_eq!(action, copy);
                positions.push((second >> 16, second & 0xffff));
                let action = if self.accepts { copy } else { x11rb::NONE };
                let accepts = u32::from(self.accepts);
                self.send(source, "XdndStatus", [self.window, accepts, 0, 0, action]);
            } else if message.type_ == leave {
                assert_eq!(positions.last(), Some(&(710, 210)));
                return Outcome::Left;
            } else if message.type_ == drop {
                assert_eq!(positions.last(), Some(&(710, 210)));
                assert_eq!(self.read(self.atom("image/png"), second), None);
                let types = self.read(self.atom("TARGETS"), second).unwrap();
                assert!(types.chunks(4).any(|atom| atom == uri_list.to_ne_bytes()));
                let files = self.read(uri_list, second).unwrap();
                self.send(source, "XdndFinished", [self.window, 1, copy, 0, 0]);
                return Outcome::Dropped(files);
            }
        }
    }
}
