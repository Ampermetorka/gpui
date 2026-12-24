use super::{DWRITE_FONT_METRICS1, font_bounding_box};

#[test]
fn font_bounds_can_span_more_than_i16_max_design_units() {
    let metrics = DWRITE_FONT_METRICS1 {
        glyphBoxLeft: -18000,
        glyphBoxRight: 20000,
        glyphBoxBottom: -12000,
        glyphBoxTop: 22000,
        ..Default::default()
    };
    let bounds = font_bounding_box(&metrics);
    assert_eq!(bounds.origin.x, -18000.);
    assert_eq!(bounds.origin.y, -12000.);
    assert_eq!(bounds.size.width, 38000.);
    assert_eq!(bounds.size.height, 34000.);
}
