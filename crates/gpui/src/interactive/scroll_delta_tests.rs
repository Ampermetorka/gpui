use super::ScrollDelta;
use crate::{point, px};

#[test]
#[allow(deprecated)]
fn scrolling_on_one_axis_preserves_the_other_axis() {
    let first = ScrollDelta::Pixels(point(px(-4.), px(2.)));
    let next = ScrollDelta::Pixels(point(px(0.), px(-1.)));
    let ScrollDelta::Pixels(delta) = first.coalesce(next) else {
        panic!("expected pixels");
    };
    assert_eq!(delta, point(px(-4.), px(-1.)));

    let first = ScrollDelta::Lines(point(1., -2.));
    let next = ScrollDelta::Lines(point(2., 0.));
    let ScrollDelta::Lines(delta) = first.coalesce(next) else {
        panic!("expected lines");
    };
    assert_eq!(delta, point(3., -2.));

    let first = ScrollDelta::Pages(point(1., -2.));
    let next = ScrollDelta::Pages(point(0., 1.));
    let ScrollDelta::Pages(delta) = first.coalesce(next) else {
        panic!("expected pages");
    };
    assert_eq!(delta, point(1., 1.));
}
