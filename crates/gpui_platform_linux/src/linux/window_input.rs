use std::{cell::RefCell, rc::Rc};

use gpui::{
    Bounds, FileDropEvent, Modifiers, MouseButton, Pixels, PlatformInput, PlatformInputHandler,
    TouchPhase, WindowCallbacks,
};
use smallvec::SmallVec;

use super::{ComposeField, ImeInput};

/// The input of a window and the text of its focused field, the same on X11 and Wayland.
pub(crate) struct WindowInput {
    callbacks: Rc<WindowCallbacks>,
    pressed_buttons: RefCell<PressedButtons>,
}

impl WindowInput {
    pub(crate) fn new(callbacks: Rc<WindowCallbacks>) -> Rc<Self> {
        Rc::new(Self {
            callbacks,
            pressed_buttons: RefCell::default(),
        })
    }

    /// Passes an input on to GPUI, unless a dialog blocks the window.
    pub(crate) fn handle(&self, input: PlatformInput, is_blocked: bool, has_keyboard: bool) {
        let ends_press = self.pressed_buttons.borrow_mut().follow(&input, is_blocked);
        let input = match input {
            input if !is_blocked || ends_press => input,
            input if reaches_blocked_window(&input, has_keyboard) => input,
            // A file drag can still leave a blocked window, which has to end the drag.
            PlatformInput::FileDrop(FileDropEvent::Exited | FileDropEvent::Ended) => input,
            // A dialog opened during the drag. The window takes no files, but the drag is over.
            PlatformInput::FileDrop(
                FileDropEvent::Submit { .. } | FileDropEvent::ContentSubmit { .. },
            ) => PlatformInput::FileDrop(FileDropEvent::Exited),
            _ => return,
        };
        if self.callbacks.dispatch_input(input.clone()) {
            return;
        }
        if let PlatformInput::KeyDown(event) = input
            // Only shift may be held while a key types text.
            && event.keystroke.modifiers.is_subset_of(&Modifiers::shift())
            && let Some(key_char) = &event.keystroke.key_char
        {
            self.callbacks
                .input_handler
                .with(|input_handler| input_handler.replace_text_in_range(None, key_char));
        }
    }

    /// Gives the focused field what the input method sent.
    pub(crate) fn handle_ime(&self, ime: ImeInput) {
        self.callbacks
            .input_handler
            .with(|input_handler| ime.dispatch(input_handler));
    }

    /// Whether the focused field still shows a composition.
    pub(crate) fn is_marked(&self) -> bool {
        self.callbacks
            .input_handler
            .query(|input_handler| input_handler.marked_text_range().is_some())
            .unwrap_or(false)
    }

    pub(crate) fn compose_field(&self) -> ComposeField {
        self.callbacks
            .input_handler
            .query(ComposeField::new)
            .unwrap_or_default()
    }

    /// Where the input method shows its candidates.
    pub(crate) fn ime_area(&self) -> Option<Bounds<Pixels>> {
        self.callbacks
            .input_handler
            .query(PlatformInputHandler::ime_candidate_bounds)
            .flatten()
    }
}

/// The mouse buttons that went down in a window.
///
/// A dialog can open before they are up again. The window needs the release then, as with a finger:
/// it ends a selection or the drag of a scrollbar, which would go on once the dialog has closed.
#[derive(Default)]
struct PressedButtons(SmallVec<[MouseButton; 2]>);

impl PressedButtons {
    /// Follows an input that the window gets unless a dialog blocks it. Returns whether it is the
    /// release of a button that went down in the window.
    fn follow(&mut self, input: &PlatformInput, is_blocked: bool) -> bool {
        match input {
            PlatformInput::MouseDown(event) if !is_blocked => {
                if !self.0.contains(&event.button) {
                    self.0.push(event.button);
                }
                false
            }
            PlatformInput::MouseUp(event) => {
                let pressed = self.0.len();
                self.0.retain(|button| *button != event.button);
                self.0.len() < pressed
            }
            // The release of a button that drags files out of the window doesn't reach it.
            PlatformInput::FileDrop(FileDropEvent::Ended) => {
                self.0.retain(|button| *button != MouseButton::Left);
                false
            }
            _ => false,
        }
    }
}

/// Whether a window gets this input while a dialog blocks it. The pointer and the keyboard can still
/// leave the window, which ends its hover and releases its modifiers.
fn reaches_blocked_window(input: &PlatformInput, is_active: bool) -> bool {
    match input {
        PlatformInput::MouseExited(_) => true,
        // A finger that landed before the dialog opened still has to lift.
        PlatformInput::Touch(event) => {
            matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled)
        }
        // While the window has the keyboard, the release of a modifier can run a key binding.
        PlatformInput::ModifiersChanged(event) => {
            !is_active && event.modifiers == Modifiers::default()
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_of_files_takes_the_release_of_its_button() {
        let [left, right] = [MouseButton::Left, MouseButton::Right];
        let mut pressed = PressedButtons::default();
        for button in [left, right] {
            let down = gpui::MouseDownEvent {
                button,
                ..Default::default()
            };
            pressed.follow(&PlatformInput::MouseDown(down), false);
        }
        pressed.follow(&PlatformInput::FileDrop(FileDropEvent::Ended), false);
        // A dialog blocks the window now, and only the right button went down in it.
        let mut is_released = |button| {
            let up = gpui::MouseUpEvent {
                button,
                ..Default::default()
            };
            pressed.follow(&PlatformInput::MouseUp(up), true)
        };
        assert!(!is_released(left));
        assert!(is_released(right));
    }
}
