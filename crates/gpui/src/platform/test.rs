mod display;
mod platform;
mod window;

pub use platform::TestPlatform;
pub use window::TestWindow;

use display::TestDisplay;
use std::rc::Rc;

/// Asks the app to quit, and keeps the callback if the app doesn't shut down.
pub(super) fn request_quit(
    callbacks: &Rc<crate::PlatformCallbacks>,
    executor: &crate::ForegroundExecutor,
) {
    let callbacks = callbacks.clone();
    executor
        .spawn(async move {
            if let Some(mut quit) = callbacks.quit.take()
                && !quit()
            {
                callbacks.quit.set(quit);
            }
        })
        .detach();
}
