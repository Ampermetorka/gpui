use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT};

use super::*;

#[test]
fn save_dialog_only_offers_places_with_a_path() -> Result<()> {
    let _apartment = ComApartment::new(COINIT_APARTMENTTHREADED)?;
    // SAFETY: COM is initialized on this thread, and the dialog is never shown.
    let dialog: IFileSaveDialog = unsafe { CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL)? };
    // SAFETY: The dialog belongs to this thread.
    let defaults = unsafe { dialog.GetOptions()? };
    assert!(defaults.contains(FOS_OVERWRITEPROMPT));
    assert!(!defaults.contains(FOS_FORCEFILESYSTEM));

    require_file_system(&dialog)?;

    // SAFETY: The dialog belongs to this thread.
    let options = unsafe { dialog.GetOptions()? };
    assert_eq!(options, defaults | FOS_FORCEFILESYSTEM);
    Ok(())
}
