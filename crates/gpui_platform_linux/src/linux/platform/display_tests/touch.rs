//! Xvfb has no touchscreen, so the client is told about touches as a server with one would do it.
use super::{small_window, x11_client};
use gpui::{
    AnyWindowHandle, DispatchEventResult, Empty, PlatformInput, TouchEvent, TouchPhase,
    WindowHandle, WindowKind, point, px,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::RefCell, rc::Rc, time::Duration};
use x11rb::{
    connection::Connection as _,
    protocol::{
        Event,
        xinput::{
            ButtonPressEvent, ConnectionExt as _, MotionEvent, PointerEventFlags, TouchBeginEvent,
            XIEventMask,
        },
        xproto::{ChangeWindowAttributesAux, ConnectionExt as _, EventMask},
    },
    rust_connection::RustConnection,
};

const TOUCHSCREEN: u16 = 1000;
const TOUCHPAD: u16 = 1001;

fn fixed(value: i32) -> i32 {
    value << 16
}

/// How many moves and resizes the window manager was asked for.
fn window_manager_requests(connection: &RustConnection) -> usize {
    connection.get_input_focus().unwrap().reply().unwrap();
    std::iter::from_fn(|| connection.poll_for_event().unwrap())
        .filter(|event| matches!(event, Event::ClientMessage(_)))
        .count()
}

pub(super) fn check() {
    use TouchPhase::{Cancelled, Ended, Moved, Started};

    let (connection, screen) = x11rb::connect(None).unwrap();
    let root = connection.setup().roots[screen].root;
    connection
        .change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY),
        )
        .unwrap()
        .check()
        .unwrap();

    let event_loop = calloop::EventLoop::try_new().unwrap();
    let client = x11_client(&event_loop);
    let handle = |id: u64| AnyWindowHandle::from(WindowHandle::<Empty>::new(id.into()));
    let window = client
        .open_window(handle(1), small_window(WindowKind::Normal))
        .unwrap();
    let RawWindowHandle::Xcb(raw) = window.window_handle().unwrap().as_raw() else {
        panic!("expected an XCB window");
    };
    let x_window = raw.window.get();
    let received = Rc::new(RefCell::new(Vec::new()));
    window.on_input(Box::new({
        let received = received.clone();
        move |input| {
            received.borrow_mut().push(input);
            DispatchEventResult::default()
        }
    }));
    let touches = || -> Vec<TouchEvent> {
        (received.take().into_iter())
            .map(|input| match input {
                PlatformInput::Touch(touch) => touch,
                input => panic!("expected a touch: {input:?}"),
            })
            .collect()
    };
    let phases = || -> Vec<TouchPhase> { touches().iter().map(|touch| touch.phase).collect() };

    let selected = (client.0.borrow().xcb_connection)
        .xinput_xi_get_selected_events(x_window)
        .unwrap()
        .reply()
        .unwrap();
    assert!(
        (selected.masks.iter()).any(|mask| mask.mask[0].contains(XIEventMask::TOUCH_BEGIN)),
        "the window doesn't ask for touches"
    );
    (client.0.borrow_mut().pointer_device_states)
        .entry(TOUCHSCREEN)
        .or_default()
        .is_touchscreen = true;
    let scale_factor = client.0.borrow().scale_factor;
    let touch = |detail, sourceid, y, time| TouchBeginEvent {
        detail,
        sourceid,
        time,
        event: x_window,
        event_x: fixed(10),
        event_y: fixed(y),
        ..Default::default()
    };
    let begin = |id, y| Event::XinputTouchBegin(touch(id, TOUCHSCREEN, y, 0));
    let update = |id, y, time| Event::XinputTouchUpdate(touch(id, TOUCHSCREEN, y, time));
    let end = |id, y| Event::XinputTouchEnd(touch(id, TOUCHSCREEN, y, 40));
    let send = |events: &[Event]| {
        for event in events {
            client.handle_event(event.clone());
        }
    };

    // The server also moves the pointer to the finger.
    send(&[Event::XinputMotion(MotionEvent {
        event: x_window,
        button_mask: vec![0],
        valuator_mask: vec![3],
        flags: PointerEventFlags::POINTER_EMULATED,
        ..Default::default()
    })]);
    client.0.borrow_mut().pre_edit_text = Some("´".into());
    send(&[begin(1, 10), update(1, 50, 30), end(1, 50)]);
    let pan = touches();
    assert_eq!(
        pan.iter().map(|touch| touch.phase).collect::<Vec<_>>(),
        [Started, Moved, Ended]
    );
    assert_eq!(
        pan[1].position,
        point(px(10. / scale_factor), px(50. / scale_factor))
    );
    // They arrived together, but were sampled at different times.
    assert_eq!(
        pan[1].timestamp.unwrap() - pan[0].timestamp.unwrap(),
        Duration::from_millis(30)
    );
    assert!(client.0.borrow().pre_edit_text.is_some());

    send(&[begin(2, 10), end(2, 10)]);
    assert!(matches!(
        received.take()[..],
        [PlatformInput::Touch(_), PlatformInput::Touch(_)]
    ));
    assert_eq!(client.0.borrow().pre_edit_text, None);

    send(&[
        Event::XinputTouchBegin(touch(3, TOUCHPAD, 10, 0)),
        Event::XinputTouchEnd(touch(3, TOUCHPAD, 10, 0)),
    ]);
    assert_eq!(phases(), []);

    // The finger of the tap is lifted, so the window manager could not follow it.
    window_manager_requests(&connection);
    window.start_window_move();
    assert_eq!(window_manager_requests(&connection), 0);
    send(&[Event::XinputButtonPress(ButtonPressEvent {
        detail: 1,
        event: x_window,
        ..Default::default()
    })]);
    received.take();
    window.start_window_move();
    assert_eq!(window_manager_requests(&connection), 1);

    // A dialog opens under the finger.
    client.0.borrow_mut().keyboard_focused_window = Some(x_window);
    send(&[begin(4, 10)]);
    let dialog = client
        .open_window(handle(2), small_window(WindowKind::Dialog))
        .unwrap();
    send(&[update(4, 20, 10), begin(5, 10), end(5, 10), end(4, 20)]);
    assert_eq!(phases(), [Started, Cancelled]);
    drop(dialog);
}
