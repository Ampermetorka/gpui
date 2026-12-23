use gpui::{
    Bounds, Pixels, Point, Size, point,
    popup::{PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupOptions},
    size,
};

use super::X11WindowStatePtr;

/// What places a popup, which gets a new place when its size, its shadow or its parent changes.
pub(super) struct Popup {
    pub(super) parent: X11WindowStatePtr,
    pub(super) options: PopupOptions,
    /// The size that the application asked for, in device pixels. The window can be smaller.
    pub(super) requested_size: Size<i32>,
}

impl Popup {
    /// The area of the window on the root window, given the insets `[left, right, top, bottom]`
    /// of the shadow that it draws. Only the part inside of the shadow is anchored.
    pub(super) fn place(
        &self,
        insets: [u32; 4],
        scale_factor: f32,
        monitors: &[Bounds<i32>],
    ) -> Bounds<i32> {
        let [left, right, top, bottom] = insets.map(|inset| inset as i32);
        let shadow = size(left + right, top + bottom);
        let placed = place(
            &self.options,
            (self.requested_size - shadow).map(|length| length.max(1)),
            self.parent.root_bounds().origin,
            scale_factor,
            monitors,
        );
        Bounds::new(placed.origin - point(left, top), placed.size + shadow)
    }
}

/// Which end of an axis an edge or a direction is at.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Start,
    Center,
    Stop,
}

impl End {
    fn flipped(self) -> Self {
        match self {
            End::Start => End::Stop,
            End::Center => End::Center,
            End::Stop => End::Start,
        }
    }
}

struct Adjustment {
    flip: bool,
    slide: bool,
    resize: bool,
}

/// Places a popup like the `xdg_positioner` of Wayland does.
fn place(
    options: &PopupOptions,
    size: Size<i32>,
    parent_origin: Point<i32>,
    scale_factor: f32,
    monitors: &[Bounds<i32>],
) -> Bounds<i32> {
    let device = |value: Pixels| f32::from(value) * scale_factor;
    let anchor_rect = options.anchor_rect.map(device);
    let anchor_origin = parent_origin.map(|value| value as f32) + anchor_rect.origin;
    let offset = options.offset.map(device);
    let monitor = nearest_monitor(
        anchor_origin + point(anchor_rect.size.width / 2., anchor_rect.size.height / 2.),
        monitors,
    );
    let (anchor_x, anchor_y) = anchor_ends(options.anchor);
    let (gravity_x, gravity_y) = gravity_ends(options.gravity);
    let adjustment = options.constraint_adjustment;
    let (x, width) = place_on_axis(
        (anchor_origin.x, anchor_rect.size.width),
        (anchor_x, gravity_x),
        offset.x,
        size.width,
        monitor.map(|monitor| (monitor.origin.x, monitor.size.width)),
        Adjustment {
            flip: adjustment.contains(PopupConstraintAdjustment::FLIP_X),
            slide: adjustment.contains(PopupConstraintAdjustment::SLIDE_X),
            resize: adjustment.contains(PopupConstraintAdjustment::RESIZE_X),
        },
    );
    let (y, height) = place_on_axis(
        (anchor_origin.y, anchor_rect.size.height),
        (anchor_y, gravity_y),
        offset.y,
        size.height,
        monitor.map(|monitor| (monitor.origin.y, monitor.size.height)),
        Adjustment {
            flip: adjustment.contains(PopupConstraintAdjustment::FLIP_Y),
            slide: adjustment.contains(PopupConstraintAdjustment::SLIDE_Y),
            resize: adjustment.contains(PopupConstraintAdjustment::RESIZE_Y),
        },
    );
    Bounds::new(point(x, y), gpui::size(width, height))
}

/// Returns the start and the length of the popup on one axis. `anchor` and `monitor` are a start
/// and a length too.
fn place_on_axis(
    (anchor_start, anchor_length): (f32, f32),
    (anchor, gravity): (End, End),
    offset: f32,
    length: i32,
    monitor: Option<(i32, i32)>,
    adjustment: Adjustment,
) -> (i32, i32) {
    let start_with = |anchor: End, gravity: End| {
        let point = match anchor {
            End::Start => anchor_start,
            End::Center => anchor_start + anchor_length / 2.,
            End::Stop => anchor_start + anchor_length,
        };
        let before = match gravity {
            End::Start => length as f32,
            End::Center => length as f32 / 2.,
            End::Stop => 0.,
        };
        (point - before + offset).round() as i32
    };
    let mut start = start_with(anchor, gravity);
    let Some((area_start, area_length)) = monitor else {
        return (start, length);
    };
    let area_stop = area_start + area_length;
    let fits = |start: i32| start >= area_start && start + length <= area_stop;

    if !fits(start) && adjustment.flip {
        let flipped = start_with(anchor.flipped(), gravity.flipped());
        if fits(flipped) {
            start = flipped;
        }
    }
    if !fits(start) && adjustment.slide {
        // What doesn't fit at all keeps the edge that it extends away from on the monitor.
        start = if gravity == End::Start {
            start.max(area_start).min(area_stop - length)
        } else {
            start.min(area_stop - length).max(area_start)
        };
    }
    if !fits(start) && adjustment.resize {
        let visible_start = start.max(area_start);
        let visible_length = (start + length).min(area_stop) - visible_start;
        if visible_length > 0 {
            return (visible_start, visible_length);
        }
    }
    (start, length)
}

/// The monitor that shows `position`, or the one that is closest to it.
fn nearest_monitor(position: Point<f32>, monitors: &[Bounds<i32>]) -> Option<Bounds<i32>> {
    let distance = |monitor: &Bounds<i32>| {
        let monitor = monitor.map(|value| value as f32);
        let end = monitor.bottom_right();
        let x = position.x - position.x.clamp(monitor.origin.x, end.x);
        let y = position.y - position.y.clamp(monitor.origin.y, end.y);
        x * x + y * y
    };
    let by_distance = |a: &&Bounds<i32>, b: &&Bounds<i32>| distance(a).total_cmp(&distance(b));
    monitors.iter().min_by(by_distance).copied()
}

fn anchor_ends(anchor: PopupAnchor) -> (End, End) {
    match anchor {
        PopupAnchor::Center => (End::Center, End::Center),
        PopupAnchor::Top => (End::Center, End::Start),
        PopupAnchor::Bottom => (End::Center, End::Stop),
        PopupAnchor::Left => (End::Start, End::Center),
        PopupAnchor::Right => (End::Stop, End::Center),
        PopupAnchor::TopLeft => (End::Start, End::Start),
        PopupAnchor::BottomLeft => (End::Start, End::Stop),
        PopupAnchor::TopRight => (End::Stop, End::Start),
        PopupAnchor::BottomRight => (End::Stop, End::Stop),
    }
}

fn gravity_ends(gravity: PopupGravity) -> (End, End) {
    match gravity {
        PopupGravity::Center => (End::Center, End::Center),
        PopupGravity::Top => (End::Center, End::Start),
        PopupGravity::Bottom => (End::Center, End::Stop),
        PopupGravity::Left => (End::Start, End::Center),
        PopupGravity::Right => (End::Stop, End::Center),
        PopupGravity::TopLeft => (End::Start, End::Start),
        PopupGravity::BottomLeft => (End::Start, End::Stop),
        PopupGravity::TopRight => (End::Stop, End::Start),
        PopupGravity::BottomRight => (End::Stop, End::Stop),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Empty, WindowHandle, px};

    const MONITORS: [Bounds<i32>; 2] = [
        Bounds {
            origin: Point { x: 0, y: 0 },
            size: Size {
                width: 1000,
                height: 800,
            },
        },
        Bounds {
            origin: Point { x: 1000, y: 0 },
            size: Size {
                width: 1000,
                height: 800,
            },
        },
    ];

    /// A menu of 200x100 that drops down from a button of 80x20 in a window at `parent`.
    fn drop_down(
        parent: (i32, i32),
        constraint_adjustment: PopupConstraintAdjustment,
    ) -> Bounds<i32> {
        let options = options(constraint_adjustment);
        place(
            &options,
            size(200, 100),
            point(parent.0, parent.1),
            1.,
            &MONITORS,
        )
    }

    fn options(constraint_adjustment: PopupConstraintAdjustment) -> PopupOptions {
        PopupOptions {
            parent: WindowHandle::<Empty>::new(1.into()).into(),
            anchor_rect: Bounds::new(point(px(10.), px(30.)), size(px(80.), px(20.))),
            anchor: PopupAnchor::BottomLeft,
            gravity: PopupGravity::BottomRight,
            constraint_adjustment,
            offset: point(px(0.), px(5.)),
            grab: true,
        }
    }

    fn bounds(x: i32, y: i32, width: i32, height: i32) -> Bounds<i32> {
        Bounds::new(point(x, y), size(width, height))
    }

    #[test]
    fn popups_extend_from_their_anchor() {
        let none = PopupConstraintAdjustment::empty();
        assert_eq!(drop_down((100, 200), none), bounds(110, 255, 200, 100));

        for (anchor, gravity, origin) in [
            (PopupAnchor::Center, PopupGravity::Center, (50, 195)),
            (PopupAnchor::Top, PopupGravity::Top, (50, 135)),
            (PopupAnchor::Right, PopupGravity::Right, (190, 195)),
            (PopupAnchor::Left, PopupGravity::Left, (-90, 195)),
            (PopupAnchor::TopRight, PopupGravity::BottomRight, (190, 235)),
            (PopupAnchor::BottomRight, PopupGravity::TopLeft, (-10, 155)),
        ] {
            let options = PopupOptions {
                anchor,
                gravity,
                ..options(none)
            };
            let placed = place(&options, size(200, 100), point(100, 200), 1., &MONITORS);
            assert_eq!(placed, bounds(origin.0, origin.1, 200, 100), "{anchor:?}");
        }

        // The options are in logical pixels, everything else is in device pixels.
        let placed = place(
            &options(none),
            size(200, 100),
            point(100, 200),
            1.5,
            &MONITORS,
        );
        assert_eq!(placed, bounds(115, 283, 200, 100));
    }

    #[test]
    fn popups_stay_on_the_monitor_of_their_anchor() {
        use PopupConstraintAdjustment as Adjustment;

        let at_bottom = (100, 700);
        let flip = Adjustment::FLIP_X | Adjustment::FLIP_Y;
        let slide = Adjustment::SLIDE_X | Adjustment::SLIDE_Y;
        let resize = Adjustment::RESIZE_X | Adjustment::RESIZE_Y;
        for (parent, adjustment, expected) in [
            (at_bottom, Adjustment::empty(), bounds(110, 755, 200, 100)),
            (at_bottom, flip, bounds(110, 635, 200, 100)),
            (at_bottom, slide, bounds(110, 700, 200, 100)),
            (at_bottom, resize, bounds(110, 755, 200, 45)),
            (at_bottom, flip | slide | resize, bounds(110, 635, 200, 100)),
            // The button is at the right end of the left monitor.
            ((900, 200), slide, bounds(800, 255, 200, 100)),
            ((900, 200), flip, bounds(790, 255, 200, 100)),
            // The button is off the screen.
            ((-300, 200), slide, bounds(0, 255, 200, 100)),
        ] {
            assert_eq!(drop_down(parent, adjustment), expected, "{adjustment:?}");
        }
    }

    #[test]
    fn popups_larger_than_the_monitor_are_cut_at_their_far_end() {
        let adjustment = PopupConstraintAdjustment::all();
        let place = |gravity| {
            let options = PopupOptions {
                gravity,
                ..options(adjustment)
            };
            place(&options, size(200, 900), point(100, 200), 1., &MONITORS)
        };
        assert_eq!(place(PopupGravity::BottomRight), bounds(110, 0, 200, 800));
        assert_eq!(place(PopupGravity::TopRight), bounds(110, 0, 200, 800));

        let slide = PopupConstraintAdjustment::SLIDE_Y;
        let options = |gravity| PopupOptions {
            gravity,
            ..options(slide)
        };
        let place =
            |options| super::place(&options, size(200, 900), point(100, 200), 1., &MONITORS);
        assert_eq!(place(options(PopupGravity::BottomRight)).origin.y, 0);
        assert_eq!(place(options(PopupGravity::TopRight)).origin.y, -100);
    }
}
