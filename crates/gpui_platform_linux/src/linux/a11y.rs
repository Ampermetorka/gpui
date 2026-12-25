use gpui::{A11yCallbacks, Bounds, Pixels};

/// The connection of a window to screen readers, on X11 and Wayland.
#[derive(Default)]
pub(crate) struct LinuxA11yAdapter {
    adapter: Option<accesskit_unix::Adapter>,
    #[cfg(test)]
    pub(crate) last_focus: Option<bool>,
    #[cfg(test)]
    pub(crate) last_bounds: Option<accesskit::Rect>,
}

impl LinuxA11yAdapter {
    pub(crate) fn init(&mut self, callbacks: A11yCallbacks, focused: bool) {
        let (activation_handler, action_handler, deactivation_handler) = callbacks.into_handlers();
        self.adapter = Some(accesskit_unix::Adapter::new(
            activation_handler,
            action_handler,
            deactivation_handler,
        ));
        self.update_focus(focused);
    }

    pub(crate) fn clear(&mut self) {
        self.adapter.take();
    }

    #[cfg(test)]
    pub(crate) fn is_initialized(&self) -> bool {
        self.adapter.is_some()
    }

    pub(crate) fn update_tree(&mut self, tree_update: accesskit::TreeUpdate) {
        if let Some(adapter) = self.adapter.as_mut() {
            adapter.update_if_active(|| tree_update);
        }
    }

    pub(crate) fn update_focus(&mut self, focused: bool) {
        if let Some(adapter) = self.adapter.as_mut() {
            adapter.update_window_focus_state(focused);
            #[cfg(test)]
            {
                self.last_focus = Some(focused);
            }
        }
    }

    pub(crate) fn update_bounds(&mut self, bounds: Bounds<Pixels>, scale: f32) {
        if let Some(adapter) = self.adapter.as_mut() {
            let rect = root_window_rect(bounds, scale);
            // Node bounds start at the window's origin, so client-side insets
            // are already part of them and must not move the inner rect.
            adapter.set_root_window_bounds(rect, rect);
            #[cfg(test)]
            {
                self.last_bounds = Some(rect);
            }
        }
    }
}

fn root_window_rect(bounds: Bounds<Pixels>, scale: f32) -> accesskit::Rect {
    let x = f32::from(bounds.origin.x);
    let y = f32::from(bounds.origin.y);
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);

    accesskit::Rect {
        x0: (x * scale) as f64,
        y0: (y * scale) as f64,
        x1: ((x + width) * scale) as f64,
        y1: ((y + height) * scale) as f64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    #[test]
    fn the_scale_applies_to_the_origin_and_the_size() {
        let bounds = Bounds::new(point(px(100.), px(50.)), size(px(800.), px(600.)));
        assert_eq!(
            root_window_rect(bounds, 1.5),
            accesskit::Rect::new(150.0, 75.0, 1350.0, 975.0)
        );
    }
}
