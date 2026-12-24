use smallvec::smallvec;
use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;

use super::*;
use crate::util::ComApartment;

/// What GPUI reads back from the shortcut that it adds to the jump list for `folders`.
fn read_back(folders: &[PathBuf]) -> anyhow::Result<SmallVec<[PathBuf; 2]>> {
    let paths = || folders.iter().map(|path| path.display().to_string());
    let arguments = paths().map(|path| format!("\"{path}\"")).join(" ");
    let description = paths().join("\n");
    let link = create_shell_link(arguments.into(), description.into(), None, "name")?;
    Ok(folders_in_arguments(&link_arguments(&link)?))
}

#[test]
fn removed_folders_with_long_paths_are_recognized() -> anyhow::Result<()> {
    let _apartment = ComApartment::new(COINIT_APARTMENTTHREADED)?;
    let parent: PathBuf = std::iter::once(r"C:\App Data".to_owned())
        .chain((0..12).map(|_| "a".repeat(90)))
        .collect();
    for name in ["first", "second"] {
        let folders = [parent.join(name), PathBuf::from(r"D:\App Data")];
        assert_eq!(read_back(&folders)?.as_slice(), folders);
    }
    Ok(())
}

#[test]
fn removed_folders_are_read_with_and_without_doubled_backslashes() {
    let read = |arguments: &str| folders_in_arguments(&HSTRING::from(arguments));
    let expected: SmallVec<[PathBuf; 2]> = smallvec![r"D:\".into(), r"C:\App Data".into()];
    assert_eq!(read(r#""D:\\" "C:\App Data""#), expected);
    assert_eq!(read(r#""D:\" "C:\App Data""#), expected);
    assert!(read("--dock-action 1").is_empty());
}
