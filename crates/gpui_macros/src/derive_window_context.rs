use proc_macro::TokenStream;
use quote::quote;
use syn::{DeriveInput, parse_macro_input};

use crate::get_simple_attribute_field;

pub(crate) fn derive_window_context(input: TokenStream) -> TokenStream {
    let ast = parse_macro_input!(input as DeriveInput);

    let Some(window_variable) = get_simple_attribute_field(&ast, "window") else {
        return quote! {
            compile_error!("Derive must have a #[window] attribute to detect the &mut Window field");
        }
        .into();
    };

    let Some(app_variable) = get_simple_attribute_field(&ast, "app") else {
        return quote! {
            compile_error!("Derive must have a #[app] attribute to detect the &mut App field");
        }
        .into();
    };

    let type_name = &ast.ident;
    let (impl_generics, type_generics, where_clause) = ast.generics.split_for_impl();

    let r#gen = quote! {
        impl #impl_generics ::gpui::WindowContext for #type_name #type_generics
        #where_clause
        {
            type Result<__T> = __T;

            fn window_handle(&self) -> ::gpui::AnyWindowHandle {
                self.#window_variable.window_handle()
            }

            fn update_context_window<__R>(
                &mut self,
                update: impl FnOnce(&mut ::gpui::Window, &mut ::gpui::App) -> __R,
            ) -> __R {
                update(self.#window_variable, self.#app_variable)
            }

            fn update_window_entity<__T: 'static, __R>(
                &mut self,
                entity: &::gpui::Entity<__T>,
                update: impl FnOnce(&mut __T, &mut ::gpui::Window, &mut ::gpui::Context<__T>) -> __R,
            ) -> __R {
                ::gpui::AppContext::update_entity(self.#app_variable, entity, |entity, cx| {
                    update(entity, self.#window_variable, cx)
                })
            }
        }
    };

    r#gen.into()
}
