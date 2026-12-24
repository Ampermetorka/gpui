use super::*;

#[test]
fn empty_text_does_not_hide_the_image_beside_it() {
    let text = |text: &str| ClipboardEntry::from(ClipboardString::new(text.into()));
    let image = ClipboardEntry::from(Image::from_bytes(ImageFormat::PNG, vec![1, 2, 3]));
    let marked = ClipboardEntry::from(ClipboardString::new(String::new()).with_json_metadata(5));

    for (entries, expected) in [
        (vec![text(""), image.clone()], vec![image.clone()]),
        (vec![image.clone(), text("")], vec![image.clone()]),
        (
            vec![text("caption"), image.clone()],
            vec![text("caption"), image.clone()],
        ),
        (vec![marked.clone(), image.clone()], vec![marked, image]),
        (vec![text("")], vec![text("")]),
    ] {
        assert_eq!(without_empty_text(entries), expected);
    }
}
