//! Touchscreens. Each finger is followed from `TouchBegin` until it is lifted and goes to its
//! window as raw touches, which GPUI turns into taps, pans and long presses. The first finger moves
//! the pointer too, but the server presses no button for it in windows that ask for touches.

use std::time::{Duration, Instant};

use gpui::{GestureTuning, Pixels, PlatformInput, Point, TouchEvent, TouchId, TouchPhase};
use gpui_util::ResultExt as _;
use smallvec::SmallVec;
use x11rb::protocol::{
    xinput::{self, ConnectionExt as _},
    xproto,
};

use super::{X11Client, check_reply, client::xinput_event_position};

/// The fingers on the touchscreens.
#[derive(Default)]
pub(super) struct Touches {
    down: SmallVec<[Touch; 2]>,
    /// Whether a finger was pressed after the last button of a mouse.
    pub(super) are_last_press: bool,
}

struct Touch {
    /// The server doesn't give the ID of a lifted finger to another one.
    id: u32,
    device: xinput::DeviceId,
    x_window: xproto::Window,
    start: Point<Pixels>,
    /// When the finger was pressed, on the server's clock and on ours.
    started_at: (xproto::Timestamp, Instant),
    /// Whether the finger moves the pointer.
    is_pointer: bool,
    /// Whether lifting the finger now would be a tap.
    is_tap: bool,
    /// Whether the window manager follows the finger. The server then ends the touch.
    is_handed_over: bool,
}

/// How long a touch can wait for a slow frame. The touches queued behind it come sooner after it
/// than they were sampled, so it is taken to have waited this long, or they would seem to be in
/// the future.
const MAX_WAIT: Duration = Duration::from_secs(1);

impl Touches {
    fn start(&mut self, event: &xinput::TouchBeginEvent, position: Point<Pixels>, now: Instant) {
        // GPUI recognizes the gestures of one finger at a time.
        let is_tap = !self.down.iter().any(|touch| touch.x_window == event.event);
        self.down.push(Touch {
            id: event.detail,
            device: event.deviceid,
            x_window: event.event,
            start: position,
            started_at: (event.time, now.checked_sub(MAX_WAIT).unwrap_or(now)),
            is_pointer: event
                .flags
                .contains(xinput::TouchEventFlags::TOUCH_EMULATING_POINTER),
            is_tap,
            is_handed_over: false,
        });
        self.are_last_press = true;
    }

    pub(super) fn forget_window(&mut self, x_window: xproto::Window) {
        self.down.retain(|touch| touch.x_window != x_window);
    }
}

impl Touch {
    fn move_to(&mut self, position: Point<Pixels>) {
        let slop = f64::from(GestureTuning::default().touch_slop);
        self.is_tap &= (position - self.start).magnitude() <= slop;
    }

    fn sampled_at(&self, time: xproto::Timestamp) -> Instant {
        let (start_time, start) = self.started_at;
        start + Duration::from_millis(time.wrapping_sub(start_time).into())
    }
}

impl X11Client {
    pub(super) fn handle_touch(
        &self,
        event: &xinput::TouchBeginEvent,
        mut phase: TouchPhase,
    ) -> Option<()> {
        let window = self.get_window(event.event)?;
        let mut state = self.0.borrow_mut();
        let position = xinput_event_position(event.event_x, event.event_y, state.scale_factor);
        let is_blocked = window.is_blocked();
        if phase == TouchPhase::Started {
            // The fingers on a touchpad scroll and pinch, which has its own events.
            let is_touchscreen = state
                .pointer_device_states
                .get(&event.sourceid)
                .is_some_and(|device| device.is_touchscreen);
            if is_blocked || !is_touchscreen {
                return None;
            }
            state.touches.start(event, position, Instant::now());
        }

        let touches = &mut state.touches.down;
        let index = touches.iter().position(|touch| touch.id == event.detail)?;
        let touch = &mut touches[index];
        touch.move_to(position);
        // A dialog can open under a finger. GPUI must not wait for the finger after that.
        if is_blocked || (touch.is_handed_over && phase == TouchPhase::Ended) {
            phase = TouchPhase::Cancelled;
        }
        let timestamp = touch.sampled_at(event.time);
        let is_tap = touch.is_tap && phase == TouchPhase::Ended;
        if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            touches.remove(index);
        }
        drop(state);

        if is_tap {
            self.end_composition(&window);
        }
        window.handle_input(PlatformInput::Touch(TouchEvent {
            id: TouchId(event.detail.into()),
            phase,
            position,
            predicted_position: None,
            force: None,
            timestamp: Some(timestamp),
        }));
        Some(())
    }

    /// Hands the finger on the window over to the window manager, which can only follow the
    /// pointer. Returns whether the pointer is pressed. A tap is told after the finger is lifted,
    /// so the window manager would wait for a release that never comes.
    pub(super) fn hand_over_pointer(&self, x_window: xproto::Window) -> bool {
        let mut state = self.0.borrow_mut();
        let state = &mut *state;
        if !state.touches.are_last_press {
            return true;
        }
        let Some(touch) = (state.touches.down.iter_mut())
            .find(|touch| touch.x_window == x_window && touch.is_pointer)
        else {
            return false;
        };
        if !touch.is_handed_over {
            // The server ends a rejected touch and presses the pointer's button instead.
            touch.is_handed_over = check_reply(
                || "X11 XiAllowEvents to reject a touch failed.",
                state.xcb_connection.xinput_xi_allow_events(
                    x11rb::CURRENT_TIME,
                    touch.device,
                    xinput::EventMode::REJECT_TOUCH,
                    touch.id,
                    x_window,
                ),
            )
            .log_err()
            .is_some();
        }
        touch.is_handed_over
    }
}
