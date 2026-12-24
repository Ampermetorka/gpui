//! Tells a benchmark which part of a frame the thread is working on.
//!
//! Without the `frame-stages` feature the calls compile to nothing.

#[cfg(feature = "frame-stages")]
use std::cell::Cell;
use std::fmt::Debug;

/// A part of the work that a frame takes. Stages nest: while `Glyphs` runs inside `Draw`, only
/// `Glyphs` is being worked on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameStage {
    /// Answering a frame request of the platform, as far as no other stage covers it.
    Frame,
    /// Laying out and painting elements, and sorting the scene.
    Draw,
    /// Rasterizing glyphs, icons and images that the atlas lacks, and uploading them.
    Tiles,
    /// Turning the scene into commands, or into pixels where the processor draws them.
    Encode,
    /// Waiting for a texture to draw into.
    Acquire,
    /// Closing the command buffer and handing it to the driver.
    Submit,
    /// Handing the finished picture to the window system.
    Present,
}

/// What an observer of frame stages is told.
#[derive(Clone, Copy, Debug)]
pub enum FrameStageEvent<'a> {
    /// The stage begins. The one around it pauses.
    Entered(FrameStage),
    /// The innermost stage ends. The one around it goes on.
    Left,
    /// How the frame reaches the screen.
    Presented {
        /// The graphics API.
        api: &'a str,
        /// The present mode, as that API calls it.
        mode: &'a dyn Debug,
    },
}

#[cfg(feature = "frame-stages")]
thread_local! {
    static OBSERVER: Cell<Option<fn(FrameStageEvent<'_>)>> = const { Cell::new(None) };
}

/// Calls `observer` whenever a stage of a frame begins or ends on this thread.
#[cfg(feature = "frame-stages")]
pub fn observe_frame_stages(observer: Option<fn(FrameStageEvent<'_>)>) {
    OBSERVER.set(observer);
}

#[cfg(feature = "frame-stages")]
fn notify(event: FrameStageEvent<'_>) {
    if let Some(observer) = OBSERVER.get() {
        observer(event);
    }
}

/// Ends its stage when dropped.
#[doc(hidden)]
#[must_use]
pub struct FrameStageGuard(());

#[doc(hidden)]
#[inline(always)]
pub fn enter_frame_stage(_stage: FrameStage) -> FrameStageGuard {
    #[cfg(feature = "frame-stages")]
    notify(FrameStageEvent::Entered(_stage));
    FrameStageGuard(())
}

#[doc(hidden)]
#[inline(always)]
pub fn note_frame_presented(_api: &str, _mode: &dyn Debug) {
    #[cfg(feature = "frame-stages")]
    notify(FrameStageEvent::Presented {
        api: _api,
        mode: _mode,
    });
}

impl Drop for FrameStageGuard {
    #[inline(always)]
    fn drop(&mut self) {
        #[cfg(feature = "frame-stages")]
        notify(FrameStageEvent::Left);
    }
}

#[cfg(all(test, feature = "frame-stages"))]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    fn record(event: FrameStageEvent<'_>) {
        SEEN.with_borrow_mut(|seen| seen.push(format!("{event:?}")));
    }

    #[test]
    fn stages_nest_and_end_without_an_observer() {
        observe_frame_stages(Some(record));
        let draw = enter_frame_stage(FrameStage::Draw);
        drop(enter_frame_stage(FrameStage::Tiles));
        drop(draw);
        note_frame_presented("vulkan", &"Fifo");
        observe_frame_stages(None);
        drop(enter_frame_stage(FrameStage::Encode));
        assert_eq!(
            SEEN.take(),
            [
                "Entered(Draw)",
                "Entered(Tiles)",
                "Left",
                "Left",
                "Presented { api: \"vulkan\", mode: \"Fifo\" }",
            ]
        );
    }
}
