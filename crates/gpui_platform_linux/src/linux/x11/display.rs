use anyhow::Context as _;
use uuid::Uuid;
use x11rb::{
    connection::Connection as _, protocol::xproto::ConnectionExt as _, xcb_ffi::XCBConnection,
};

use super::get_reply;
use gpui::{Bounds, DisplayId, Pixels, PlatformDisplay, Size, px};
use gpui_util::ResultExt as _;
use x11rb::protocol::xproto;

#[derive(Debug)]
pub(crate) struct X11Display {
    x_screen_index: usize,
    bounds: Bounds<Pixels>,
    uuid: Uuid,
    /// What panels leave free, if the window manager tells.
    work_area: Option<Bounds<Pixels>>,
}

impl X11Display {
    pub(crate) fn new(
        xcb: &XCBConnection,
        atoms: &super::XcbAtoms,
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
        Ok(Self {
            x_screen_index,
            bounds: Bounds {
                origin: Default::default(),
                size: Size {
                    width: px(root.width as f32 / scale_factor),
                    height: px(root.height as f32 / scale_factor),
                },
            },
            uuid: Uuid::from_bytes([0; 16]),
            work_area: work_area(xcb, atoms, screen.root, scale_factor),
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
        self.work_area
            .map(|area| area.intersect(&self.bounds))
            .filter(|area| !area.is_empty())
            .unwrap_or(self.bounds)
    }
}

/// The work area that the window manager reports for the current desktop.
fn work_area(
    xcb: &XCBConnection,
    atoms: &super::XcbAtoms,
    root: xproto::Window,
    scale_factor: f32,
) -> Option<Bounds<Pixels>> {
    let read = |property, offset, length| {
        let reply = super::get_reply(
            || "Failed to get the work area",
            xproto::get_property(
                xcb,
                false,
                root,
                property,
                xproto::AtomEnum::CARDINAL,
                offset,
                length,
            ),
        )
        .log_err()?;
        Some(reply.value32()?.collect::<Vec<_>>())
    };
    let desktop = read(atoms._NET_CURRENT_DESKTOP, 0, 1)?;
    // There is an area of four numbers for each desktop.
    let offset = desktop.first().copied()?.checked_mul(4)?;
    let area = read(atoms._NET_WORKAREA, offset, 4)?;
    let &[x, y, width, height] = area.as_slice() else {
        return None;
    };
    let logical = |value| px(value as f32 / scale_factor);
    Some(Bounds {
        origin: gpui::point(logical(x), logical(y)),
        size: Size {
            width: logical(width),
            height: logical(height),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_work_area_stays_on_the_screen() {
        let bounds = |x, y, width, height| {
            Bounds::new(gpui::point(px(x), px(y)), gpui::size(px(width), px(height)))
        };
        let screen = bounds(0., 0., 1920., 1080.);
        let visible = |work_area| {
            let display = X11Display {
                x_screen_index: 0,
                bounds: screen,
                uuid: Uuid::nil(),
                work_area,
            };
            display.visible_bounds()
        };
        let below_a_panel = bounds(0., 32., 1920., 1048.);

        assert_eq!(visible(None), screen);
        assert_eq!(visible(Some(below_a_panel)), below_a_panel);
        // A window manager that quit may have left its property on a screen of another size.
        assert_eq!(visible(Some(bounds(0., 32., 2560., 1408.))), below_a_panel);
        assert_eq!(visible(Some(bounds(2000., 0., 100., 100.))), screen);
        assert_eq!(visible(Some(bounds(0., 0., 0., 0.))), screen);
    }
}
