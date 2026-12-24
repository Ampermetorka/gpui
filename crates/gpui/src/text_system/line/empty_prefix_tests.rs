use super::{Arc, LineLayout, ShapedLine, SharedString, point, px};
use crate::{FontId, GlyphId, ShapedGlyph, ShapedRun};

#[test]
fn empty_prefix_does_not_consume_the_first_glyph_offset() {
    let line = ShapedLine {
        text: SharedString::from("a"),
        layout: Arc::new(LineLayout {
            font_size: px(16.),
            width: px(10.),
            ascent: px(12.),
            descent: px(4.),
            len: 1,
            runs: vec![ShapedRun {
                font_id: FontId(0),
                glyphs: [ShapedGlyph {
                    id: GlyphId(1),
                    position: point(px(3.), px(0.)),
                    index: 0,
                    is_emoji: false,
                }]
                .into_iter()
                .collect(),
            }],
        }),
        decoration_runs: Default::default(),
    };

    let (empty, rest) = line.split_at(0);
    assert_eq!(empty.width(), px(0.));
    assert_eq!(rest.width(), line.width());
    assert_eq!(rest.runs[0].glyphs[0].position.x, px(3.));

    let mut cursor = line.cursor();
    assert_eq!(cursor.take_until(0).width(), px(0.));
    assert_eq!(cursor.x_offset(), px(0.));
    let rest = cursor.take_until(1);
    assert_eq!(rest.width(), line.width());
    assert_eq!(rest.runs[0].glyphs[0].position.x, px(3.));
}
