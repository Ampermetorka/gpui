use gpui::{Styled, auto, div, px, relative, rems};

#[test]
fn box_styles_set_only_the_requested_edges_and_corners() {
    let mut panel = div()
        .size_full()
        .m_auto()
        .mx_neg_2()
        .py_4()
        .top(px(3.))
        .rounded_t_md()
        .border_x_2();
    let style = panel.style();
    assert_eq!(style.size.width, Some(relative(1.).into()));
    assert_eq!(style.size.height, Some(relative(1.).into()));
    assert_eq!(style.margin.top, Some(auto()));
    assert_eq!(style.margin.left, Some((-rems(0.5)).into()));
    assert_eq!(style.padding.bottom, Some(rems(1.).into()));
    assert_eq!(style.padding.left, None);
    assert_eq!(style.inset.top, Some(px(3.).into()));
    assert_eq!(style.corner_radii.top_left, Some(rems(0.375).into()));
    assert_eq!(style.corner_radii.top_right, Some(rems(0.375).into()));
    assert_eq!(style.corner_radii.bottom_left, None);
    assert_eq!(style.border_widths.left, Some(px(2.).into()));
    assert_eq!(style.border_widths.right, Some(px(2.).into()));
    assert_eq!(style.border_widths.top, None);
}
