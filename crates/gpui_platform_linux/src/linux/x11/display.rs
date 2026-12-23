use anyhow::Context as _;
use uuid::Uuid;
use x11rb::{
    connection::Connection as _,
    protocol::xproto::{self, AtomEnum, ConnectionExt as _},
    xcb_ffi::XCBConnection,
};

use super::{XcbAtoms, get_reply};
use gpui::{Bounds, DisplayId, Pixels, PlatformDisplay, point, px, size};
use gpui_util::ResultExt as _;

#[derive(Debug)]
pub(crate) struct X11Display {
    x_screen_index: usize,
    bounds: Bounds<Pixels>,
    /// The part of `bounds` that panels leave free.
    visible_bounds: Bounds<Pixels>,
    uuid: Uuid,
}

impl X11Display {
    pub(crate) fn new(
        xcb: &XCBConnection,
        atoms: &XcbAtoms,
        scale_factor: f32,
        x_screen_index: usize,
    ) -> anyhow::Result<Self> {
        let screen = xcb
            .setup()
            .roots
            .get(x_screen_index)
            .with_context(|| format!("No screen found with index {x_screen_index}"))?;
        // The setup keeps the size that the screen had when the connection was made.
        let root = get_reply(
            || "Failed to get the size of the X screen",
            xcb.get_geometry(screen.root),
        )?;
        let logical = |value: i32| px(value as f32 / scale_factor);
        let device_bounds = Bounds::new(
            point(0, 0),
            size(i32::from(root.width), i32::from(root.height)),
        );
        let work_area = work_area(xcb, atoms, screen.root, device_bounds).unwrap_or(device_bounds);
        Ok(Self {
            x_screen_index,
            bounds: device_bounds.map(logical),
            visible_bounds: work_area.map(logical),
            uuid: Uuid::from_bytes([0; 16]),
        })
    }
}

impl PlatformDisplay for X11Display {
    // An X screen spans every monitor, so it has no single refresh rate.
    fn refresh_interval(&self) -> Option<std::time::Duration> {
        None
    }

    fn id(&self) -> DisplayId {
        DisplayId::new(self.x_screen_index as u64)
    }

    fn uuid(&self) -> anyhow::Result<Uuid> {
        Ok(self.uuid)
    }

    fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    fn visible_bounds(&self) -> Bounds<Pixels> {
        self.visible_bounds
    }
}

/// The work area that the window manager reports for the current desktop, inside of `screen`.
fn work_area(
    xcb: &XCBConnection,
    atoms: &XcbAtoms,
    root: xproto::Window,
    screen: Bounds<i32>,
) -> Option<Bounds<i32>> {
    let read = |property, offset, length| {
        let reply = get_reply(
            || "Failed to get the work area",
            xcb.get_property(false, root, property, AtomEnum::CARDINAL, offset, length),
        )
        .log_err()?;
        Some(reply.value32()?.collect::<Vec<_>>())
    };
    let desktop = read(atoms._NET_CURRENT_DESKTOP, 0, 1)?;
    // There is an area of four numbers for each desktop.
    let offset = desktop.first().copied()?.checked_mul(4)?;
    let area = read(atoms._NET_WORKAREA, offset, 4)?;
    work_area_in(screen, &area)
}

fn work_area_in(screen: Bounds<i32>, area: &[u32]) -> Option<Bounds<i32>> {
    let &[x, y, width, height] = area else {
        return None;
    };
    let origin = point(x as i32, y as i32);
    let end = point(
        origin.x.saturating_add_unsigned(width),
        origin.y.saturating_add_unsigned(height),
    );
    let area = Bounds::from_corners(origin, end).intersect(&screen);
    // A window manager that quit may have left its property on a screen of another size.
    (!area.is_empty()).then_some(area)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_work_area_stays_on_the_screen() {
        let bounds = |x, y, width, height| Bounds::new(point(x, y), size(width, height));
        let screen = bounds(0, 0, 1920, 1080);

        let below_a_panel = [0, 32, 1920, 1048];
        let expected = Some(bounds(0, 32, 1920, 1048));
        assert_eq!(work_area_in(screen, &below_a_panel), expected);

        // The property of a larger screen.
        let expected = Some(bounds(0, 32, 1920, 1048));
        assert_eq!(work_area_in(screen, &[0, 32, 2560, 1408]), expected);

        for unusable in [&[][..], &[0, 32, 1920], &[2000, 0, 100, 100], &[0; 4]] {
            assert_eq!(work_area_in(screen, unusable), None, "{unusable:?}");
        }
    }
}
