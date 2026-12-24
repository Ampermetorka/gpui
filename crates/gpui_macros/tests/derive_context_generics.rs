use gpui::{Context, Window};
use gpui_macros::{AppContext, WindowContext};

#[test]
fn contexts_can_name_their_generics_like_the_trait_methods_do() {
    #[derive(AppContext, WindowContext)]
    struct _ViewContext<'y, 'z, T: 'static, R: 'static, G: 'static, F: 'static, V: 'static> {
        #[app]
        app: &'y mut Context<'z, T>,
        #[window]
        window: &'y mut Window,
        state: (R, G, F, V),
    }
}
