use super::CallbackSlot;
use crate::{Action, AppLifecyclePhase, MenuCommandState};

/// The callbacks through which a [`Platform`](crate::Platform) reports to GPUI.
///
/// GPUI registers all of them when the application starts, and a platform calls the ones it has a
/// source for. Call them outside of any application update.
#[derive(Default)]
#[expect(missing_docs)]
pub struct PlatformCallbacks {
    pub open_urls: CallbackSlot<Box<dyn FnMut(Vec<String>)>>,
    pub quit: CallbackSlot<Box<dyn FnMut() -> bool>>,
    pub reopen: CallbackSlot<Box<dyn FnMut()>>,
    pub displays_changed: CallbackSlot<Box<dyn FnMut()>>,
    pub keyboard_layout_change: CallbackSlot<Box<dyn FnMut()>>,
    pub text_scale_factor_change: CallbackSlot<Box<dyn FnMut()>>,
    pub system_sleep: CallbackSlot<Box<dyn FnMut()>>,
    pub system_wake: CallbackSlot<Box<dyn FnMut()>>,
    pub power_mode_change: CallbackSlot<Box<dyn FnMut()>>,
    pub app_lifecycle: CallbackSlot<Box<dyn FnMut(AppLifecyclePhase)>>,
    pub memory_warning: CallbackSlot<Box<dyn FnMut()>>,
    pub app_menu_action: CallbackSlot<Box<dyn FnMut(&dyn Action)>>,
    pub will_open_app_menu: CallbackSlot<Box<dyn FnMut()>>,
    pub validate_app_menu_command:
        CallbackSlot<Box<dyn FnMut(&dyn Action) -> Option<MenuCommandState>>>,
}
