//! Uses the menu of a window over D-Bus, like a desktop with a global menu.
use super::{LinuxPlatform, open_window, run_app, x11_window};
use crate::linux::test_bus::TestBus;
use ashpd::zbus::{self, OwnedVariant, Variant, connection};
use async_process::Command;
use futures::{FutureExt as _, StreamExt as _, channel::mpsc};
use gpui::{
    AsyncApp, FocusHandle, Menu, MenuItem, Window, WindowHandle, WindowingModes, actions, div,
    point, prelude::*, px,
};
use std::{rc::Rc, sync::OnceLock, time::Duration};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, InputFocus};

actions!(app_menu_display_tests, [Run]);

static BUS_ADDRESS: OnceLock<String> = OnceLock::new();

struct View {
    focus: FocusHandle,
    ran: mpsc::UnboundedSender<()>,
}

impl Render for View {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Run, _, _| this.ran.unbounded_send(()).unwrap()))
    }
}

pub(super) fn check() {
    let (_bus, address) = TestBus::start().unwrap();
    let address = BUS_ADDRESS.get_or_init(|| address);
    let platform = Rc::new(LinuxPlatform::new(WindowingModes::all()));
    let app_menu = platform.with_common(|common| common.app_menu.clone());
    app_menu.connect(connection::Builder::address(address.as_str()));
    run_app(platform, |cx| {
        Box::pin(async move {
            let timeout = cx.background_executor().timer(Duration::from_secs(20));
            futures::select! {
                _ = use_menu(cx).fuse() => {},
                _ = timeout.fuse() => panic!("timed out waiting for the menu"),
            }
        })
    });
}

async fn use_menu(cx: &mut AsyncApp) {
    const RUN: i32 = 1;
    const FILE: i32 = 2;

    let (ran, mut runs) = mpsc::unbounded();
    let origin = point(px(40.), px(40.));
    let handle = open_window(cx, origin, |focus| View { focus, ran }).await;
    let id = x11_window(handle, cx);
    let (x11, _) = x11rb::connect(None).unwrap();
    let property = |name: &str| {
        let atom = x11.intern_atom(false, name.as_bytes()).unwrap();
        let atom = atom.reply().unwrap().atom;
        let window = id.parse().unwrap();
        let property = x11.get_property(false, window, atom, AtomEnum::STRING, 0, 64);
        String::from_utf8(property.unwrap().reply().unwrap().value).unwrap()
    };
    let service = || property("_KDE_NET_WM_APPMENU_SERVICE_NAME");
    let path = || property("_KDE_NET_WM_APPMENU_OBJECT_PATH");
    assert_eq!((service(), path()), Default::default());

    let menu = Menu::new("File").items([MenuItem::action("Run", Run)]);
    cx.update(|cx| cx.set_menus([menu]));
    wait_until(cx, |_| !path().is_empty()).await;

    // A panel can take the focus away from the window to show its menu.
    let is_active = |cx: &mut AsyncApp| is_active(handle, cx);
    let focus = Command::new("xdotool").args(["windowfocus", &id]).status();
    assert!(focus.await.unwrap().success());
    wait_until(cx, is_active).await;
    let nothing = x11rb::NONE;
    let unfocus = x11.set_input_focus(InputFocus::NONE, nothing, x11rb::CURRENT_TIME);
    unfocus.unwrap().check().unwrap();
    wait_until(cx, |cx| !is_active(cx)).await;

    let bus = connection::Builder::address(BUS_ADDRESS.get().unwrap().as_str());
    let bus = bus.build().await.unwrap();
    let interface = "com.canonical.dbusmenu";
    let desktop = zbus::Proxy::new_owned(bus, service(), path(), interface);
    let desktop = desktop.await.unwrap();
    let _: bool = desktop.call("AboutToShow", &FILE).await.unwrap();
    let is_enabled: OwnedVariant = desktop
        .call("GetProperty", &(RUN, "enabled"))
        .await
        .unwrap();
    assert_eq!(*is_enabled, Variant::from(true));
    let click = (RUN, "clicked", Variant::from(0i32), 0u32);
    let _: () = desktop.call("Event", &click).await.unwrap();
    runs.next().await.unwrap();
    assert!(cx.update(|cx| cx.active_window()).is_none());

    cx.update(|cx| cx.set_menus([]));
    assert_eq!((service(), path()), Default::default());
}

fn is_active(handle: WindowHandle<View>, cx: &mut AsyncApp) -> bool {
    let is_active = handle.update(cx, |_, window, _| window.is_window_active());
    is_active.unwrap()
}

async fn wait_until(cx: &mut AsyncApp, is_done: impl Fn(&mut AsyncApp) -> bool) {
    while !is_done(cx) {
        let pause = cx.background_executor().timer(Duration::from_millis(10));
        pause.await;
    }
}
