use crate::{
    AppContext as _, Context, CornerCurve, Entity, IntoElement, Render, StyleRefinement,
    Styled as _, TestAppContext, Window, canvas, div, px,
};

struct Child {
    renders: usize,
}

impl Render for Child {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        div().size_full().rounded(px(8.)).bg(crate::red())
    }
}

struct Root {
    child: Entity<Child>,
    curve: CornerCurve,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let child = self.child.clone();
        let curve = self.curve;
        canvas(
            move |bounds, window, cx| {
                let mut child = child
                    .cached(StyleRefinement::default().size(px(40.)))
                    .into_any_element();
                child.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                child
            },
            move |_, mut child, window, cx| {
                window.with_corner_curve(curve, |window| child.paint(window, cx));
            },
        )
        .size_full()
    }
}

#[gpui::test]
fn cached_view_follows_the_corner_curve(cx: &mut TestAppContext) {
    let child = cx.new(|_| Child { renders: 0 });
    let (root, mut cx) = cx.add_window_view(|_, _| Root {
        child: child.clone(),
        curve: CornerCurve::Circular,
    });
    let cx = &mut cx;
    let mut draw = |curve| {
        root.update(cx, |root, cx| {
            root.curve = curve;
            cx.notify();
        });
        for _ in 0..3 {
            cx.run_until_parked_with_frame();
        }
        let renders = child.read_with(cx, |child, _| child.renders);
        let quads = cx.update(|window, _| window.painted_quads());
        let mut curves = quads
            .iter()
            .map(|quad| quad.corner_curve)
            .collect::<Vec<_>>();
        curves.dedup();
        (curves, renders)
    };

    let (curves, initial) = draw(CornerCurve::Circular);
    assert_eq!(curves, [CornerCurve::Circular]);
    for (curve, renders) in [
        (CornerCurve::Continuous, initial + 1),
        (CornerCurve::Continuous, initial + 1),
        (CornerCurve::Circular, initial + 2),
    ] {
        assert_eq!(draw(curve), (vec![curve], renders));
    }
}
