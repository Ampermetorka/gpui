use super::{DirectManipulationEventHandler, GestureKind};
use gpui::{PlatformInput, TouchPhase};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use windows::Win32::{
    Graphics::DirectManipulation::{
        DIRECTMANIPULATION_INERTIA as INERTIA, DIRECTMANIPULATION_READY as READY,
        DIRECTMANIPULATION_RUNNING as RUNNING, IDirectManipulationViewportEventHandler,
    },
    UI::WindowsAndMessaging::GetDesktopWindow,
};
use windows_core::ComObject;

#[test]
fn a_scroll_ends_once_when_the_fingers_lift() {
    use GestureKind::{None, Pinch, Scroll};
    use TouchPhase::Ended;

    let events = Rc::new(RefCell::new(Vec::new()));
    let handler = ComObject::new(DirectManipulationEventHandler::new(
        // SAFETY: The desktop window stays alive throughout the test.
        unsafe { GetDesktopWindow() },
        Rc::new(Cell::new(1.0)),
        Rc::new(Cell::new(true)),
        events.clone(),
    ));
    let viewport = handler.to_interface::<IDirectManipulationViewportEventHandler>();
    // Returns the gesture after each change of the status and the phases it reports.
    let follow = |gesture, statuses: &[_]| {
        handler.gesture_kind.set(gesture);
        let step = |pair: &[_]| {
            // SAFETY: The handler accepts a missing viewport.
            unsafe { viewport.OnViewportStatusChanged(Option::None, pair[1], pair[0]) }.unwrap();
            let phase = |event| match event {
                PlatformInput::Scroll(scroll) => scroll.touch_phase,
                PlatformInput::Pinch(pinch) => pinch.phase,
                _ => panic!("expected a scroll or a pinch"),
            };
            let phases = events.take().into_iter().map(phase).collect::<Vec<_>>();
            (handler.gesture_kind.get(), phases)
        };
        statuses.windows(2).map(step).collect::<Vec<_>>()
    };

    let glide = [(Scroll, vec![Ended]), (None, vec![])];
    assert_eq!(follow(Scroll, &[RUNNING, INERTIA, READY]), glide);
    // A touch during the glide starts a new gesture.
    assert_eq!(follow(Scroll, &[RUNNING, INERTIA, RUNNING]), glide);
    assert_eq!(follow(Scroll, &[RUNNING, READY]), [(None, vec![Ended])]);
    assert_eq!(
        follow(Pinch, &[RUNNING, INERTIA, READY]),
        [(Pinch, vec![]), (None, vec![Ended])]
    );
}
