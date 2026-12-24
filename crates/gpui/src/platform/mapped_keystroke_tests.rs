#![cfg(target_os = "windows")]

use super::{KeybindingKeystroke, Keystroke, Modifiers};

#[test]
fn editing_a_shortcut_preserves_shift_already_in_the_key() {
    // The Windows mapper displays @ as Shift+2 on a US keyboard.
    let mut binding = KeybindingKeystroke::new(
        Keystroke::parse("@").unwrap(),
        Modifiers::shift(),
        "2".into(),
    );
    let modifiers = *binding.modifiers() | Modifiers::control();
    binding.set_modifiers(modifiers);

    assert_eq!(*binding.modifiers(), Modifiers::control_shift());
    assert!(Keystroke::parse("ctrl-@").unwrap().should_match(&binding));

    let mut letter = KeybindingKeystroke::from_keystroke(Keystroke::parse("shift-a").unwrap());
    letter.set_modifiers(modifiers);
    assert!(
        Keystroke::parse("ctrl-shift-a")
            .unwrap()
            .should_match(&letter)
    );
}
