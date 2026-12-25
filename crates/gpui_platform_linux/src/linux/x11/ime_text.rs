//! The text that an input method composes in a window.
use crate::linux::ImeInput;

#[derive(Default)]
pub(super) struct ComposedText {
    shown: String,
    /// The text of a composition that has ended without the input method. IBus and fcitx 4 still
    /// send that text when they are reset.
    kept: Option<String>,
}

impl ComposedText {
    /// Call this for everything that the window gets from the input method. Returns whether the
    /// window already has the text.
    pub(super) fn is_copy(&mut self, input: &ImeInput) -> bool {
        match input {
            ImeInput::SetMarkedText(text, _) => {
                self.shown.clone_from(text);
                // A key can start the next composition before IBus sends the kept text. A
                // composition that gets to the same text commits it itself.
                if self.kept.as_ref() == Some(text) {
                    self.kept = None;
                }
            }
            ImeInput::UnmarkText => self.keep(),
            ImeInput::InsertText(text) => {
                self.shown.clear();
                return self.kept.take().as_ref() == Some(text);
            }
            _ => self.shown.clear(),
        }
        false
    }

    /// Call this when a composition ends without the input method, because its text stays in the
    /// window or the app has replaced it.
    pub(super) fn keep(&mut self) {
        self.kept = self.take_shown();
    }

    /// Ends the composition and returns the text to put in its place.
    pub(super) fn commit(&mut self) -> Option<String> {
        self.keep();
        self.kept.clone()
    }

    fn take_shown(&mut self) -> Option<String> {
        Some(std::mem::take(&mut self.shown)).filter(|text| !text.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(composed: &mut ComposedText, texts: &[&str]) {
        for text in texts {
            assert!(!composed.is_copy(&ImeInput::SetMarkedText(text.to_string(), None)));
        }
    }

    fn is_copy(composed: &mut ComposedText, text: &str) -> bool {
        composed.is_copy(&ImeInput::InsertText(text.to_owned()))
    }

    #[test]
    fn a_late_copy_is_ignored_when_the_next_composition_has_started() {
        let mut composed = ComposedText::default();
        show(&mut composed, &["ㄱ", "그", "글"]);
        composed.keep();
        show(&mut composed, &["", "ㅎ", ""]);
        assert!(is_copy(&mut composed, "글"));
        show(&mut composed, &["하", "한", ""]);
        assert!(!is_copy(&mut composed, "한"));
    }

    #[test]
    fn the_same_text_can_be_composed_again() {
        let mut composed = ComposedText::default();
        show(&mut composed, &["ㄱ", "그", "글"]);
        assert_eq!(composed.commit().as_deref(), Some("글"));
        show(&mut composed, &["ㄱ", "그", "글", ""]);
        assert!(!is_copy(&mut composed, "글"));
        assert_eq!(composed.commit(), None);
    }
}
