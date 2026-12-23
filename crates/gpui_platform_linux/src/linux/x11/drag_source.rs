//! The source side of [XDND](https://www.freedesktop.org/wiki/Specifications/XDND/), for dragging
//! files out of a window.
//!
//! The X server keeps sending the pointer events to the window where the button was pressed, so
//! the window follows the pointer, finds the window under it, and tells that one about the drag.
use smallvec::{SmallVec, smallvec};
use x11rb::protocol::xproto;

/// The version of XDND that a window announces, and the oldest one a target may support.
pub(super) const XDND_VERSION: u32 = 5;
pub(super) const XDND_MIN_VERSION: u32 = 3;

/// A drag of files out of `window`.
pub(super) struct DragSource {
    pub(super) window: xproto::Window,
    pub(super) uri_list: Vec<u8>,
    /// When `window` took the XDND selection.
    pub(super) started_at: xproto::Timestamp,
    phase: Phase,
    target: Option<Target>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Dragging,
    /// The button was released, but the target has not answered the last position yet.
    Released(xproto::Timestamp),
    /// The target was asked to take the files, and reports when it is done.
    Dropped,
}

/// The window under the pointer that supports XDND.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct DragTarget {
    pub(super) window: xproto::Window,
    pub(super) version: u32,
}

struct Target {
    window: xproto::Window,
    /// The target's last answer.
    accepts: bool,
    awaits_answer: bool,
    /// Where the pointer went before the target answered.
    next_position: Option<PointerPosition>,
}

/// The pointer in root coordinates.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct PointerPosition {
    pub(super) root: xproto::Window,
    pub(super) x: i16,
    pub(super) y: i16,
    pub(super) time: xproto::Timestamp,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum DragMessage {
    Enter { version: u32 },
    Position(PointerPosition),
    Leave,
    Drop(xproto::Timestamp),
}

/// What to send, in order, and whether the drag is over after that.
#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct DragStep {
    pub(super) messages: SmallVec<[(xproto::Window, DragMessage); 3]>,
    pub(super) ended: bool,
}

impl DragSource {
    pub(super) fn new(
        window: xproto::Window,
        uri_list: Vec<u8>,
        started_at: xproto::Timestamp,
    ) -> Self {
        Self {
            window,
            uri_list,
            started_at,
            phase: Phase::Dragging,
            target: None,
        }
    }

    /// Whether the pointer still moves the files.
    pub(super) fn follows_pointer(&self) -> bool {
        self.phase == Phase::Dragging
    }

    /// The pointer moved to `position`, over `target`.
    pub(super) fn moved(
        &mut self,
        target: Option<DragTarget>,
        position: PointerPosition,
    ) -> DragStep {
        let mut step = DragStep::default();
        if let Some(current) = &mut self.target {
            if target.is_some_and(|target| target.window == current.window) {
                if current.awaits_answer {
                    current.next_position = Some(position);
                } else {
                    current.awaits_answer = true;
                    let message = DragMessage::Position(position);
                    step.messages.push((current.window, message));
                }
                return step;
            }
            step.messages.push((current.window, DragMessage::Leave));
        }
        self.target = target.map(|target| {
            let version = target.version.min(XDND_VERSION);
            step.messages.extend([
                (target.window, DragMessage::Enter { version }),
                (target.window, DragMessage::Position(position)),
            ]);
            Target {
                window: target.window,
                accepts: false,
                awaits_answer: true,
                next_position: None,
            }
        });
        step
    }

    /// `window` answered whether it accepts a drop at the last position.
    pub(super) fn answered(&mut self, window: xproto::Window, accepts: bool) -> DragStep {
        let Some(target) = &mut self.target else {
            return DragStep::default();
        };
        if target.window != window || self.phase == Phase::Dropped {
            return DragStep::default();
        }
        target.accepts = accepts;
        target.awaits_answer = false;
        if let Some(position) = target.next_position.take() {
            target.awaits_answer = true;
            return DragStep {
                messages: smallvec![(window, DragMessage::Position(position))],
                ended: false,
            };
        }
        match self.phase {
            Phase::Released(time) => self.released(time),
            Phase::Dragging | Phase::Dropped => DragStep::default(),
        }
    }

    /// The button that drags the files was released.
    pub(super) fn released(&mut self, time: xproto::Timestamp) -> DragStep {
        match &self.target {
            Some(target) if target.awaits_answer => {
                self.phase = Phase::Released(time);
                DragStep::default()
            }
            Some(target) if target.accepts => {
                self.phase = Phase::Dropped;
                DragStep {
                    messages: smallvec![(target.window, DragMessage::Drop(time))],
                    ended: false,
                }
            }
            Some(_) | None => self.cancel(),
        }
    }

    /// Ends the drag. The target of a finished drop is not told, because it may still be busy.
    pub(super) fn cancel(&mut self) -> DragStep {
        let messages = match self.target.take() {
            Some(target) if self.phase != Phase::Dropped => {
                smallvec![(target.window, DragMessage::Leave)]
            }
            Some(_) | None => SmallVec::new(),
        };
        DragStep {
            messages,
            ended: true,
        }
    }

    /// Whether `window` is the one that was asked to take the files.
    pub(super) fn dropped_on(&self, window: xproto::Window) -> bool {
        self.phase == Phase::Dropped
            && self
                .target
                .as_ref()
                .is_some_and(|target| target.window == window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: DragTarget = DragTarget {
        window: 10,
        version: 5,
    };
    const SECOND: DragTarget = DragTarget {
        window: 20,
        version: 3,
    };

    fn at(x: i16, time: xproto::Timestamp) -> PointerPosition {
        PointerPosition {
            root: 1,
            x,
            y: 7,
            time,
        }
    }

    fn drag() -> DragSource {
        DragSource::new(2, b"file:///tmp/a\r\n".to_vec(), 0)
    }

    #[track_caller]
    fn assert_sent(step: DragStep, messages: &[(xproto::Window, DragMessage)]) {
        assert_eq!((step.messages.as_slice(), step.ended), (messages, false));
    }

    #[track_caller]
    fn assert_ended(step: DragStep, messages: &[(xproto::Window, DragMessage)]) {
        assert_eq!((step.messages.as_slice(), step.ended), (messages, true));
    }

    #[test]
    fn a_target_gets_one_position_at_a_time() {
        let mut drag = drag();
        assert_sent(drag.moved(None, at(0, 1)), &[]);
        assert_sent(
            drag.moved(Some(FIRST), at(1, 2)),
            &[
                (10, DragMessage::Enter { version: 5 }),
                (10, DragMessage::Position(at(1, 2))),
            ],
        );
        assert_sent(drag.moved(Some(FIRST), at(2, 3)), &[]);
        assert_sent(drag.moved(Some(FIRST), at(3, 4)), &[]);
        assert_sent(
            drag.answered(10, true),
            &[(10, DragMessage::Position(at(3, 4)))],
        );
        assert_sent(drag.answered(10, true), &[]);
        assert_sent(
            drag.moved(Some(FIRST), at(4, 5)),
            &[(10, DragMessage::Position(at(4, 5)))],
        );
    }

    #[test]
    fn a_target_that_does_not_answer_is_left() {
        let mut drag = drag();
        drag.moved(Some(FIRST), at(1, 1));
        assert_sent(
            drag.moved(Some(SECOND), at(2, 2)),
            &[
                (10, DragMessage::Leave),
                (20, DragMessage::Enter { version: 3 }),
                (20, DragMessage::Position(at(2, 2))),
            ],
        );
        // The answer of the first one doesn't count for the second.
        assert_sent(drag.answered(10, true), &[]);
        assert_sent(drag.released(3), &[]);
        assert_ended(drag.answered(20, false), &[(20, DragMessage::Leave)]);
    }

    #[test]
    fn a_drop_waits_for_the_answer_to_the_last_position() {
        let mut drag = drag();
        drag.moved(Some(FIRST), at(1, 1));
        drag.moved(Some(FIRST), at(2, 2));
        assert_sent(drag.released(3), &[]);
        assert!(!drag.follows_pointer());
        assert_sent(
            drag.answered(10, false),
            &[(10, DragMessage::Position(at(2, 2)))],
        );
        assert!(!drag.dropped_on(10));
        assert_sent(drag.answered(10, true), &[(10, DragMessage::Drop(3))]);
        assert!(drag.dropped_on(10));
        assert!(!drag.dropped_on(20));
        assert_sent(drag.answered(10, false), &[]);
        // The target didn't report that it is done.
        assert_ended(drag.cancel(), &[]);
    }

    #[test]
    fn a_release_over_nothing_ends_the_drag() {
        assert_ended(drag().released(1), &[]);

        let mut drag = drag();
        drag.moved(Some(FIRST), at(1, 1));
        assert_sent(drag.moved(None, at(2, 2)), &[(10, DragMessage::Leave)]);
        assert_ended(drag.released(3), &[]);
    }

    #[test]
    fn a_cancelled_drag_leaves_its_target() {
        let mut drag = drag();
        drag.moved(Some(FIRST), at(1, 1));
        drag.answered(10, true);
        assert_ended(drag.cancel(), &[(10, DragMessage::Leave)]);
    }
}
