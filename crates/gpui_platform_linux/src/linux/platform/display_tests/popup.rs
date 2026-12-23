//! Popups anchored to a window: where they are, who gets the input, and when they close.
use super::{Event, Probe, device_point, open_window, x11_window};
use async_process::Command;
use futures::{StreamExt, channel::mpsc};
use gpui::{
    AnyWindowHandle, AsyncApp, Bounds, Pixels, Point, Size, Window, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, point,
    popup::{PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupOptions},
    prelude::*,
    px, size,
};
use std::time::Duration;
use x11rb::{
    connection::Connection as _,
    protocol::xproto::{ConnectionExt as _, InputFocus},
};

/// A window that reports its input.
struct Reporting {
    handle: WindowHandle<Probe>,
    events: mpsc::UnboundedReceiver<Event>,
}

impl Reporting {
    async fn open(options: WindowOptions, cx: &mut AsyncApp) -> Self {
        let (send, events) = mpsc::unbounded();
        let build = move |window: &mut Window, cx: &mut gpui::App| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            cx.new(|_| Probe {
                focus,
                events: send,
                copy: None,
            })
        };
        let handle = cx.open_window(options, build).await.unwrap();
        Self { handle, events }
    }

    async fn open_popup(
        parent: impl Into<AnyWindowHandle>,
        change: impl FnOnce(&mut PopupOptions),
        cx: &mut AsyncApp,
    ) -> Self {
        let mut popup = PopupOptions {
            parent: parent.into(),
            anchor_rect: Bounds::new(point(px(10.), px(100.)), size(px(80.), px(20.))),
            anchor: PopupAnchor::BottomLeft,
            gravity: PopupGravity::BottomRight,
            constraint_adjustment: PopupConstraintAdjustment::empty(),
            offset: Point::default(),
            grab: true,
        };
        change(&mut popup);
        let bounds = Bounds::new(Point::default(), size(px(120.), px(110.)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: WindowKind::AnchoredPopup(popup),
            ..Default::default()
        };
        Self::open(options, cx).await
    }

    fn update<R>(&self, cx: &mut AsyncApp, change: impl FnOnce(&mut Window) -> R) -> R {
        let handle = self.handle;
        handle.update(cx, |_, window, _| change(window)).unwrap()
    }

    /// Where the window is on the root window, in device pixels.
    fn bounds(&self, cx: &mut AsyncApp) -> Bounds<i32> {
        let id = x11_window(self.handle, cx).parse().unwrap();
        let (connection, screen) = x11rb::connect(None).unwrap();
        let root = connection.setup().roots[screen].root;
        let geometry = connection.get_geometry(id).unwrap().reply().unwrap();
        let origin = connection.translate_coordinates(id, root, 0, 0).unwrap();
        let origin = origin.reply().unwrap();
        Bounds::new(
            point(origin.dst_x.into(), origin.dst_y.into()),
            size(geometry.width.into(), geometry.height.into()),
        )
    }

    async fn wait_for_bounds(&self, expected: Bounds<i32>, cx: &mut AsyncApp) {
        wait_until(cx, |cx| self.bounds(cx) == expected).await;
    }

    async fn wait_until_active(&self, cx: &mut AsyncApp) {
        wait_until(cx, |cx| self.update(cx, |window| window.is_window_active())).await;
        assert_eq!(cx.update(|cx| cx.active_window()), Some(self.handle.into()));
    }

    async fn expect_key(&mut self, key: &str) {
        xdotool(&["key", key]).await;
        let name = key.to_lowercase();
        assert_eq!(
            self.events.next().await,
            Some(Event::Down(name.clone(), false))
        );
        assert_eq!(self.events.next().await, Some(Event::Up(name)));
    }

    /// Clicks on the window without giving it the focus.
    async fn expect_click(&mut self, cx: &mut AsyncApp) {
        let id = x11_window(self.handle, cx);
        xdotool(&["mousemove", "--window", &id, "20", "30", "click", "1"]).await;
        let scale_factor = self.update(cx, |window| window.scale_factor());
        let at = device_point(
            point(px(20. / scale_factor), px(30. / scale_factor)),
            scale_factor,
        );
        let press = self.events.next().await;
        assert!(matches!(press, Some(Event::Press(position, _)) if position == at));
        assert!(matches!(self.events.next().await, Some(Event::Release(..))));
    }

    async fn wait_until_closed(&self, cx: &mut AsyncApp) {
        wait_until(cx, |cx| self.handle.update(cx, |_, _, _| ()).is_err()).await;
    }
}

pub(super) async fn check(cx: &mut AsyncApp) {
    let origin = point(px(40.), px(40.));
    let (send, events) = mpsc::unbounded();
    let handle = open_window(cx, origin, move |focus| Probe {
        focus,
        events: send,
        copy: None,
    })
    .await;
    let mut window = Reporting { handle, events };
    xdotool(&["windowfocus", &x11_window(handle, cx)]).await;
    window.wait_until_active(cx).await;

    check_menu(&mut window, cx).await;
    check_tooltip(&mut window, origin, cx).await;
}

async fn check_menu(window: &mut Reporting, cx: &mut AsyncApp) {
    let mut menu = Reporting::open_popup(window.handle, |_| {}, cx).await;
    menu.wait_until_active(cx).await;
    let window_origin = window.bounds(cx).origin;
    let menu_bounds = Bounds::new(window_origin + point(10, 120), size(120, 110));
    assert_eq!(menu.bounds(cx), menu_bounds);
    menu.expect_key("F8").await;
    menu.expect_click(cx).await;

    let beside = |options: &mut PopupOptions| {
        options.anchor = PopupAnchor::TopRight;
        options.offset = point(px(3.), px(-4.));
    };
    let mut submenu = Reporting::open_popup(menu.handle, beside, cx).await;
    submenu.wait_until_active(cx).await;
    let submenu_origin = menu_bounds.origin + point(93, 96);
    let submenu_bounds = Bounds::new(submenu_origin, size(120, 110));
    assert_eq!(submenu.bounds(cx), submenu_bounds);
    submenu.expect_key("F8").await;
    // The rest of the application still gets clicks, and decides itself what they close.
    menu.expect_click(cx).await;
    window.expect_click(cx).await;
    submenu.expect_key("F8").await;

    // Closing the submenu leaves the menu with the grab.
    submenu.update(cx, |window| window.remove_window());
    menu.wait_until_active(cx).await;
    menu.expect_key("F8").await;

    let mut submenu = Reporting::open_popup(menu.handle, beside, cx).await;
    submenu.wait_until_active(cx).await;
    // Moves and scrolling in other applications change nothing.
    xdotool(&["mousemove", "900", "700", "click", "4"]).await;
    submenu.expect_key("F8").await;
    xdotool(&["click", "1"]).await;
    submenu.wait_until_closed(cx).await;
    menu.wait_until_closed(cx).await;
    window.wait_until_active(cx).await;
    window.expect_key("F8").await;

    // Another window takes the focus.
    let menu = Reporting::open_popup(window.handle, |_| {}, cx).await;
    menu.wait_until_active(cx).await;
    let (connection, _) = x11rb::connect(None).unwrap();
    let focus = connection.set_input_focus(InputFocus::NONE, x11rb::NONE, x11rb::CURRENT_TIME);
    focus.unwrap().check().unwrap();
    menu.wait_until_closed(cx).await;
    xdotool(&["windowfocus", &x11_window(window.handle, cx)]).await;
    window.wait_until_active(cx).await;
}

async fn check_tooltip(window: &mut Reporting, origin: Point<Pixels>, cx: &mut AsyncApp) {
    let above = |options: &mut PopupOptions| {
        options.anchor = PopupAnchor::TopRight;
        options.gravity = PopupGravity::TopLeft;
        options.constraint_adjustment = PopupConstraintAdjustment::SLIDE_Y;
        options.grab = false;
    };
    let tooltip = Reporting::open_popup(window.handle, above, cx).await;
    let anchor = window.bounds(cx).origin + point(90, 100);
    let placed = |anchor: Point<i32>, size: Size<i32>| {
        let origin = anchor - point(size.width, size.height);
        Bounds::new(point(origin.x, origin.y.max(0)), size)
    };
    tooltip
        .wait_for_bounds(placed(anchor, size(120, 110)), cx)
        .await;
    window.wait_until_active(cx).await;
    window.expect_key("F8").await;

    tooltip.update(cx, |window| window.resize(size(px(150.), px(90.))));
    tooltip
        .wait_for_bounds(placed(anchor, size(150, 90)), cx)
        .await;

    let moved = origin + point(px(100.), px(200.));
    let id = x11_window(window.handle, cx);
    let [x, y] = [moved.x, moved.y].map(|value| f32::from(value).to_string());
    xdotool(&["windowmove", &id, &x, &y]).await;
    let anchor = anchor + point(100, 200);
    tooltip
        .wait_for_bounds(placed(anchor, size(150, 90)), cx)
        .await;

    window.update(cx, |window| window.remove_window());
    tooltip.wait_until_closed(cx).await;
}

async fn wait_until(cx: &mut AsyncApp, mut condition: impl FnMut(&mut AsyncApp) -> bool) {
    while !condition(cx) {
        let pause = Duration::from_millis(5);
        cx.background_executor().timer(pause).await;
    }
}

async fn xdotool(args: &[&str]) {
    let status = Command::new("xdotool").args(args).status().await.unwrap();
    assert!(status.success());
}
