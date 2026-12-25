use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{
    Token, Visibility, braced,
    parse::{Parse, ParseStream, Result},
    parse_macro_input,
};

#[derive(Debug)]
struct StyleableMacroInput {
    method_visibility: Visibility,
}

impl Parse for StyleableMacroInput {
    fn parse(input: ParseStream) -> Result<Self> {
        if !input.peek(syn::token::Brace) {
            return Ok(Self {
                method_visibility: Visibility::Inherited,
            });
        }

        let content;
        braced!(content in input);

        let mut method_visibility = None;

        let ident: syn::Ident = content.parse()?;
        if ident == "visibility" {
            let _colon: Token![:] = content.parse()?;
            method_visibility = Some(content.parse()?);
        }

        Ok(Self {
            method_visibility: method_visibility.unwrap_or(Visibility::Inherited),
        })
    }
}

pub(crate) fn style_helpers(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as StyleableMacroInput);
    let methods = generate_methods(input.method_visibility);
    let output = quote! {
        #(#methods)*
    };

    output.into()
}

pub(crate) fn visibility_style_methods(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as StyleableMacroInput);
    let visibility = input.method_visibility;
    let output = quote! {
        /// Sets the visibility of the element to `visible`.
        /// [Docs](https://tailwindcss.com/docs/visibility)
        #visibility fn visible(mut self) -> Self {
            self.style().visibility = Some(::gpui::Visibility::Visible);
            self
        }

        /// Sets the visibility of the element to `hidden`.
        /// [Docs](https://tailwindcss.com/docs/visibility)
        #visibility fn invisible(mut self) -> Self {
            self.style().visibility = Some(::gpui::Visibility::Hidden);
            self
        }
    };

    output.into()
}

pub(crate) fn margin_style_methods(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as StyleableMacroInput);
    let methods = generate_box_style_methods(
        margin_box_style_prefixes(),
        box_style_suffixes(),
        input.method_visibility,
    );
    let output = quote! {
        #(#methods)*
    };

    output.into()
}

pub(crate) fn padding_style_methods(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as StyleableMacroInput);
    let methods = generate_box_style_methods(
        padding_box_style_prefixes(),
        box_style_suffixes(),
        input.method_visibility,
    );
    let output = quote! {
        #(#methods)*
    };

    output.into()
}

pub(crate) fn position_style_methods(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as StyleableMacroInput);
    let visibility = input.method_visibility;
    let methods = generate_box_style_methods(
        position_box_style_prefixes(),
        box_style_suffixes(),
        visibility.clone(),
    );
    let output = quote! {
        /// Sets the position of the element to `relative`.
        /// [Docs](https://tailwindcss.com/docs/position)
        #visibility fn relative(mut self) -> Self {
            self.style().position = Some(::gpui::Position::Relative);
            self
        }

        /// Sets the position of the element to `absolute`.
        /// [Docs](https://tailwindcss.com/docs/position)
        #visibility fn absolute(mut self) -> Self {
            self.style().position = Some(::gpui::Position::Absolute);
            self
        }

        #(#methods)*
    };

    output.into()
}

pub(crate) fn overflow_style_methods(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as StyleableMacroInput);
    let visibility = input.method_visibility;
    let output = quote! {
        /// Sets the behavior of content that overflows the container to be hidden.
        /// [Docs](https://tailwindcss.com/docs/overflow#hiding-content-that-overflows)
        #visibility fn overflow_hidden(mut self) -> Self {
            self.style().overflow.x = Some(::gpui::Overflow::Hidden);
            self.style().overflow.y = Some(::gpui::Overflow::Hidden);
            self
        }

        /// Sets the behavior of content that overflows the container on the X axis to be hidden.
        /// [Docs](https://tailwindcss.com/docs/overflow#hiding-content-that-overflows)
        #visibility fn overflow_x_hidden(mut self) -> Self {
            self.style().overflow.x = Some(::gpui::Overflow::Hidden);
            self
        }

        /// Sets the behavior of content that overflows the container on the Y axis to be hidden.
        /// [Docs](https://tailwindcss.com/docs/overflow#hiding-content-that-overflows)
        #visibility fn overflow_y_hidden(mut self) -> Self {
            self.style().overflow.y = Some(::gpui::Overflow::Hidden);
            self
        }
    };

    output.into()
}

pub(crate) fn cursor_style_methods(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as StyleableMacroInput);
    let visibility = input.method_visibility;
    let output = quote! {
        /// Set the cursor style when hovering over this element
        #visibility fn cursor(mut self, cursor: ::gpui::CursorStyle) -> Self {
            self.style().mouse_cursor = Some(cursor);
            self
        }

        /// Sets the cursor style when hovering an element to `default`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_default(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::Arrow);
            self
        }

        /// Sets the cursor style when hovering an element to `pointer`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_pointer(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::PointingHand);
            self
        }

        /// Sets cursor style when hovering over an element to `text`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_text(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::IBeam);
            self
        }

        /// Sets cursor style when hovering over an element to `move`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_move(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ClosedHand);
            self
        }

        /// Sets cursor style when hovering over an element to `not-allowed`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_not_allowed(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::OperationNotAllowed);
            self
        }

        /// Sets cursor style when hovering over an element to `context-menu`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_context_menu(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ContextualMenu);
            self
        }

        /// Sets cursor style when hovering over an element to `crosshair`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_crosshair(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::Crosshair);
            self
        }

        /// Sets cursor style when hovering over an element to `vertical-text`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_vertical_text(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::IBeamCursorForVerticalLayout);
            self
        }

        /// Sets cursor style when hovering over an element to `alias`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_alias(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::DragLink);
            self
        }

        /// Sets cursor style when hovering over an element to `copy`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_copy(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::DragCopy);
            self
        }

        /// Sets cursor style when hovering over an element to `no-drop`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_no_drop(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::OperationNotAllowed);
            self
        }

        /// Sets cursor style when hovering over an element to `grab`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_grab(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::OpenHand);
            self
        }

        /// Sets cursor style when hovering over an element to `grabbing`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_grabbing(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ClosedHand);
            self
        }

        /// Sets cursor style when hovering over an element to `ew-resize`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_ew_resize(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ResizeLeftRight);
            self
        }

        /// Sets cursor style when hovering over an element to `ns-resize`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_ns_resize(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ResizeUpDown);
            self
        }

        /// Sets cursor style when hovering over an element to `nesw-resize`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_nesw_resize(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ResizeUpRightDownLeft);
            self
        }

        /// Sets cursor style when hovering over an element to `nwse-resize`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_nwse_resize(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ResizeUpLeftDownRight);
            self
        }

        /// Sets cursor style when hovering over an element to `col-resize`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_col_resize(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ResizeColumn);
            self
        }

        /// Sets cursor style when hovering over an element to `row-resize`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_row_resize(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ResizeRow);
            self
        }

        /// Sets cursor style when hovering over an element to `n-resize`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_n_resize(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ResizeUp);
            self
        }

        /// Sets cursor style when hovering over an element to `e-resize`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_e_resize(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ResizeRight);
            self
        }

        /// Sets cursor style when hovering over an element to `s-resize`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_s_resize(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ResizeDown);
            self
        }

        /// Sets cursor style when hovering over an element to `w-resize`.
        /// [Docs](https://tailwindcss.com/docs/cursor)
        #visibility fn cursor_w_resize(mut self) -> Self {
            self.style().mouse_cursor = Some(::gpui::CursorStyle::ResizeLeft);
            self
        }

    };

    output.into()
}

pub(crate) fn border_style_methods(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as StyleableMacroInput);
    let visibility = input.method_visibility;

    let methods =
        generate_box_style_methods(border_prefixes(), border_suffixes(), visibility.clone());

    let output = quote! {
        /// Sets the border color of the element.
        #visibility fn border_color<C>(mut self, border_color: C) -> Self
        where
            C: Into<::gpui::Hsla>,
            Self: Sized,
        {
            self.style().border_color = Some(border_color.into());
            self
        }

        #(#methods)*
    };

    output.into()
}

pub(crate) fn box_shadow_style_methods(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as StyleableMacroInput);
    let visibility = input.method_visibility;
    let output = quote! {
        /// Sets the box shadow of the element.
        /// [Docs](https://tailwindcss.com/docs/box-shadow)
        #visibility fn shadow(mut self, shadows: std::vec::Vec<::gpui::BoxShadow>) -> Self {
            self.style().box_shadow = Some(shadows);
            self
        }

        /// Clears the box shadow of the element.
        /// [Docs](https://tailwindcss.com/docs/box-shadow)
        #visibility fn shadow_none(mut self) -> Self {
            self.style().box_shadow = Some(Default::default());
            self
        }

        /// Sets the box shadow of the element.
        /// [Docs](https://tailwindcss.com/docs/box-shadow)
        #visibility fn shadow_2xs(mut self) -> Self {
            use ::gpui::{BoxShadow, hsla, px};
            use std::vec;

            self.style().box_shadow = Some(vec![
                BoxShadow::new(px(0.), px(1.), hsla(0., 0., 0., 0.05))
            ]);
            self
        }

        /// Sets the box shadow of the element.
        /// [Docs](https://tailwindcss.com/docs/box-shadow)
        #visibility fn shadow_xs(mut self) -> Self {
            use ::gpui::{BoxShadow, hsla, px};
            use std::vec;

            self.style().box_shadow = Some(vec![
                BoxShadow::new(px(0.), px(1.), hsla(0., 0., 0., 0.05)).blur_radius(px(2.))
            ]);
            self
        }

        /// Sets the box shadow of the element.
        /// [Docs](https://tailwindcss.com/docs/box-shadow)
        #visibility fn shadow_sm(mut self) -> Self {
            use ::gpui::{BoxShadow, hsla, px};
            use std::vec;

            self.style().box_shadow = Some(vec![
                BoxShadow::new(px(0.), px(1.), hsla(0., 0., 0., 0.1)).blur_radius(px(3.)),
                BoxShadow::new(px(0.), px(1.), hsla(0., 0., 0., 0.1)).blur_radius(px(2.)).spread_radius(px(-1.)),
            ]);
            self
        }

        /// Sets the box shadow of the element.
        /// [Docs](https://tailwindcss.com/docs/box-shadow)
        #visibility fn shadow_md(mut self) -> Self {
            use ::gpui::{BoxShadow, hsla, px};
            use std::vec;

            self.style().box_shadow = Some(vec![
                BoxShadow::new(px(0.), px(4.), hsla(0., 0., 0., 0.1)).blur_radius(px(6.)).spread_radius(px(-1.)),
                BoxShadow::new(px(0.), px(2.), hsla(0., 0., 0., 0.1)).blur_radius(px(4.)).spread_radius(px(-2.)),
            ]);
            self
        }

        /// Sets the box shadow of the element.
        /// [Docs](https://tailwindcss.com/docs/box-shadow)
        #visibility fn shadow_lg(mut self) -> Self {
            use ::gpui::{BoxShadow, hsla, px};
            use std::vec;

            self.style().box_shadow = Some(vec![
                BoxShadow::new(px(0.), px(10.), hsla(0., 0., 0., 0.1)).blur_radius(px(15.)).spread_radius(px(-3.)),
                BoxShadow::new(px(0.), px(4.), hsla(0., 0., 0., 0.1)).blur_radius(px(6.)).spread_radius(px(-4.)),
            ]);
            self
        }

        /// Sets the box shadow of the element.
        /// [Docs](https://tailwindcss.com/docs/box-shadow)
        #visibility fn shadow_xl(mut self) -> Self {
            use ::gpui::{BoxShadow, hsla, px};
            use std::vec;

            self.style().box_shadow = Some(vec![
                BoxShadow::new(px(0.), px(20.), hsla(0., 0., 0., 0.1)).blur_radius(px(25.)).spread_radius(px(-5.)),
                BoxShadow::new(px(0.), px(8.), hsla(0., 0., 0., 0.1)).blur_radius(px(10.)).spread_radius(px(-6.)),
            ]);
            self
        }

        /// Sets the box shadow of the element.
        /// [Docs](https://tailwindcss.com/docs/box-shadow)
        #visibility fn shadow_2xl(mut self) -> Self {
            use ::gpui::{BoxShadow, hsla, px};
            use std::vec;

            self.style().box_shadow = Some(vec![
                BoxShadow::new(px(0.), px(25.), hsla(0., 0., 0., 0.25)).blur_radius(px(50.)).spread_radius(px(-12.))
            ]);
            self
        }
    };

    output.into()
}

enum LengthKind {
    General,
    Definite,
    Absolute,
}

struct BoxStylePrefix {
    prefix: &'static str,
    length: LengthKind,
    fields: Vec<TokenStream2>,
    doc_string_prefix: &'static str,
}

struct BoxStyleSuffix {
    name: &'static str,
    value: TokenStream2,
    doc: &'static str,
}

fn preset(name: &'static str, value: TokenStream2, doc: &'static str) -> BoxStyleSuffix {
    BoxStyleSuffix { name, value, doc }
}

enum Sign {
    Positive,
    Negative,
}

fn generate_box_style_methods(
    prefixes: Vec<BoxStylePrefix>,
    suffixes: Vec<BoxStyleSuffix>,
    visibility: Visibility,
) -> Vec<TokenStream2> {
    let mut methods = Vec::new();

    for prefix in prefixes {
        methods.push(generate_custom_value_setter(&visibility, &prefix));
        for suffix in &suffixes {
            let signs: &[Sign] = match (&prefix.length, suffix.name) {
                (LengthKind::General, "auto") => &[Sign::Positive],
                (LengthKind::Definite | LengthKind::Absolute, "auto") => continue,
                (LengthKind::Absolute, _) => &[Sign::Positive],
                (LengthKind::General | LengthKind::Definite, _) => {
                    &[Sign::Positive, Sign::Negative]
                }
            };
            let doc = format!("{}\n\n{}", prefix.doc_string_prefix, suffix.doc);
            for sign in signs {
                methods.push(generate_predefined_setter(
                    &visibility,
                    &prefix,
                    suffix,
                    sign,
                    &doc,
                ));
            }
        }
    }

    methods
}

fn generate_methods(visibility: Visibility) -> Vec<TokenStream2> {
    let mut methods =
        generate_box_style_methods(box_prefixes(), box_style_suffixes(), visibility.clone());

    methods.extend(generate_box_style_methods(
        corner_prefixes(),
        corner_suffixes(),
        visibility,
    ));
    methods
}

fn generate_predefined_setter(
    visibility: &Visibility,
    prefix: &BoxStylePrefix,
    suffix: &BoxStyleSuffix,
    sign: &Sign,
    doc_string: &str,
) -> TokenStream2 {
    let (negation_qualifier, negation_token) = match sign {
        Sign::Positive => ("", quote! {}),
        Sign::Negative => ("_neg", quote! { - }),
    };
    let method_name = format_ident!("{}{}_{}", prefix.prefix, negation_qualifier, suffix.name);
    let length_tokens = &suffix.value;
    let field_assignments = prefix
        .fields
        .iter()
        .map(|field_tokens| {
            quote! {
                style.#field_tokens = Some((#negation_token ::gpui::#length_tokens).into());
            }
        })
        .collect::<Vec<_>>();

    let method = quote! {
        #[doc = #doc_string]
        #visibility fn #method_name(mut self) -> Self {
            let style = self.style();
            #(#field_assignments)*
            self
        }
    };

    method
}

fn generate_custom_value_setter(visibility: &Visibility, prefix: &BoxStylePrefix) -> TokenStream2 {
    let length_type = match prefix.length {
        LengthKind::General => quote! { Length },
        LengthKind::Definite => quote! { DefiniteLength },
        LengthKind::Absolute => quote! { AbsoluteLength },
    };
    let method_name = format_ident!("{}", prefix.prefix);
    let doc_string = prefix.doc_string_prefix;
    let mut iter = prefix.fields.iter();
    let last = iter.next_back().unwrap();
    let field_assignments = iter
        .map(|field_tokens| {
            quote! {
                style.#field_tokens = Some(length.clone().into());
            }
        })
        .chain(std::iter::once(quote! {
            style.#last = Some(length.into());
        }))
        .collect::<Vec<_>>();

    let method = quote! {
        #[doc = #doc_string]
        #visibility fn #method_name(mut self, length: impl std::clone::Clone + Into<::gpui::#length_type>) -> Self {
            let style = self.style();
            #(#field_assignments)*
            self
        }
    };

    method
}

fn margin_box_style_prefixes() -> Vec<BoxStylePrefix> {
    vec![
        BoxStylePrefix {
            prefix: "m",
            length: LengthKind::General,
            fields: vec![
                quote! { margin.top },
                quote! { margin.bottom },
                quote! { margin.left },
                quote! { margin.right },
            ],
            doc_string_prefix: "Sets the margin of the element. [Docs](https://tailwindcss.com/docs/margin)",
        },
        BoxStylePrefix {
            prefix: "mt",
            length: LengthKind::General,
            fields: vec![quote! { margin.top }],
            doc_string_prefix: "Sets the top margin of the element. [Docs](https://tailwindcss.com/docs/margin#add-margin-to-a-single-side)",
        },
        BoxStylePrefix {
            prefix: "mb",
            length: LengthKind::General,
            fields: vec![quote! { margin.bottom }],
            doc_string_prefix: "Sets the bottom margin of the element. [Docs](https://tailwindcss.com/docs/margin#add-margin-to-a-single-side)",
        },
        BoxStylePrefix {
            prefix: "my",
            length: LengthKind::General,
            fields: vec![quote! { margin.top }, quote! { margin.bottom }],
            doc_string_prefix: "Sets the vertical margin of the element. [Docs](https://tailwindcss.com/docs/margin#add-vertical-margin)",
        },
        BoxStylePrefix {
            prefix: "mx",
            length: LengthKind::General,
            fields: vec![quote! { margin.left }, quote! { margin.right }],
            doc_string_prefix: "Sets the horizontal margin of the element. [Docs](https://tailwindcss.com/docs/margin#add-horizontal-margin)",
        },
        BoxStylePrefix {
            prefix: "ml",
            length: LengthKind::General,
            fields: vec![quote! { margin.left }],
            doc_string_prefix: "Sets the left margin of the element. [Docs](https://tailwindcss.com/docs/margin#add-margin-to-a-single-side)",
        },
        BoxStylePrefix {
            prefix: "mr",
            length: LengthKind::General,
            fields: vec![quote! { margin.right }],
            doc_string_prefix: "Sets the right margin of the element. [Docs](https://tailwindcss.com/docs/margin#add-margin-to-a-single-side)",
        },
    ]
}

fn padding_box_style_prefixes() -> Vec<BoxStylePrefix> {
    vec![
        BoxStylePrefix {
            prefix: "p",
            length: LengthKind::Definite,
            fields: vec![
                quote! { padding.top },
                quote! { padding.bottom },
                quote! { padding.left },
                quote! { padding.right },
            ],
            doc_string_prefix: "Sets the padding of the element. [Docs](https://tailwindcss.com/docs/padding)",
        },
        BoxStylePrefix {
            prefix: "pt",
            length: LengthKind::Definite,
            fields: vec![quote! { padding.top }],
            doc_string_prefix: "Sets the top padding of the element. [Docs](https://tailwindcss.com/docs/padding#add-padding-to-a-single-side)",
        },
        BoxStylePrefix {
            prefix: "pb",
            length: LengthKind::Definite,
            fields: vec![quote! { padding.bottom }],
            doc_string_prefix: "Sets the bottom padding of the element. [Docs](https://tailwindcss.com/docs/padding#add-padding-to-a-single-side)",
        },
        BoxStylePrefix {
            prefix: "px",
            length: LengthKind::Definite,
            fields: vec![quote! { padding.left }, quote! { padding.right }],
            doc_string_prefix: "Sets the horizontal padding of the element. [Docs](https://tailwindcss.com/docs/padding#add-horizontal-padding)",
        },
        BoxStylePrefix {
            prefix: "py",
            length: LengthKind::Definite,
            fields: vec![quote! { padding.top }, quote! { padding.bottom }],
            doc_string_prefix: "Sets the vertical padding of the element. [Docs](https://tailwindcss.com/docs/padding#add-vertical-padding)",
        },
        BoxStylePrefix {
            prefix: "pl",
            length: LengthKind::Definite,
            fields: vec![quote! { padding.left }],
            doc_string_prefix: "Sets the left padding of the element. [Docs](https://tailwindcss.com/docs/padding#add-padding-to-a-single-side)",
        },
        BoxStylePrefix {
            prefix: "pr",
            length: LengthKind::Definite,
            fields: vec![quote! { padding.right }],
            doc_string_prefix: "Sets the right padding of the element. [Docs](https://tailwindcss.com/docs/padding#add-padding-to-a-single-side)",
        },
    ]
}

fn position_box_style_prefixes() -> Vec<BoxStylePrefix> {
    vec![
        BoxStylePrefix {
            prefix: "inset",
            length: LengthKind::General,
            fields: vec![
                quote! { inset.top },
                quote! { inset.right },
                quote! { inset.bottom },
                quote! { inset.left },
            ],
            doc_string_prefix: "Sets the top, right, bottom, and left values of a positioned element. [Docs](https://tailwindcss.com/docs/top-right-bottom-left)",
        },
        BoxStylePrefix {
            prefix: "top",
            length: LengthKind::General,
            fields: vec![quote! { inset.top }],
            doc_string_prefix: "Sets the top value of a positioned element. [Docs](https://tailwindcss.com/docs/top-right-bottom-left)",
        },
        BoxStylePrefix {
            prefix: "bottom",
            length: LengthKind::General,
            fields: vec![quote! { inset.bottom }],
            doc_string_prefix: "Sets the bottom value of a positioned element. [Docs](https://tailwindcss.com/docs/top-right-bottom-left)",
        },
        BoxStylePrefix {
            prefix: "left",
            length: LengthKind::General,
            fields: vec![quote! { inset.left }],
            doc_string_prefix: "Sets the left value of a positioned element. [Docs](https://tailwindcss.com/docs/top-right-bottom-left)",
        },
        BoxStylePrefix {
            prefix: "right",
            length: LengthKind::General,
            fields: vec![quote! { inset.right }],
            doc_string_prefix: "Sets the right value of a positioned element. [Docs](https://tailwindcss.com/docs/top-right-bottom-left)",
        },
    ]
}

fn box_prefixes() -> Vec<BoxStylePrefix> {
    vec![
        BoxStylePrefix {
            prefix: "w",
            length: LengthKind::General,
            fields: vec![quote! { size.width }],
            doc_string_prefix: "Sets the width of the element. [Docs](https://tailwindcss.com/docs/width)",
        },
        BoxStylePrefix {
            prefix: "h",
            length: LengthKind::General,
            fields: vec![quote! { size.height }],
            doc_string_prefix: "Sets the height of the element. [Docs](https://tailwindcss.com/docs/height)",
        },
        BoxStylePrefix {
            prefix: "size",
            length: LengthKind::General,
            fields: vec![quote! {size.width}, quote! {size.height}],
            doc_string_prefix: "Sets the width and height of the element.",
        },
        BoxStylePrefix {
            prefix: "min_size",
            length: LengthKind::General,
            fields: vec![quote! {min_size.width}, quote! {min_size.height}],
            doc_string_prefix: "Sets the minimum width and height of the element.",
        },
        BoxStylePrefix {
            prefix: "min_w",
            length: LengthKind::General,
            fields: vec![quote! { min_size.width }],
            doc_string_prefix: "Sets the minimum width of the element. [Docs](https://tailwindcss.com/docs/min-width)",
        },
        // TODO: These don't use the same size ramp as the others
        // see https://tailwindcss.com/docs/max-width
        BoxStylePrefix {
            prefix: "min_h",
            length: LengthKind::General,
            fields: vec![quote! { min_size.height }],
            doc_string_prefix: "Sets the minimum height of the element. [Docs](https://tailwindcss.com/docs/min-height)",
        },
        BoxStylePrefix {
            prefix: "max_size",
            length: LengthKind::General,
            fields: vec![quote! {max_size.width}, quote! {max_size.height}],
            doc_string_prefix: "Sets the maximum width and height of the element.",
        },
        // TODO: These don't use the same size ramp as the others
        // see https://tailwindcss.com/docs/max-width
        BoxStylePrefix {
            prefix: "max_w",
            length: LengthKind::General,
            fields: vec![quote! { max_size.width }],
            doc_string_prefix: "Sets the maximum width of the element. [Docs](https://tailwindcss.com/docs/max-width)",
        },
        // TODO: These don't use the same size ramp as the others
        // see https://tailwindcss.com/docs/max-width
        BoxStylePrefix {
            prefix: "max_h",
            length: LengthKind::General,
            fields: vec![quote! { max_size.height }],
            doc_string_prefix: "Sets the maximum height of the element. [Docs](https://tailwindcss.com/docs/max-height)",
        },
        BoxStylePrefix {
            prefix: "gap",
            length: LengthKind::Definite,
            fields: vec![quote! { gap.width }, quote! { gap.height }],
            doc_string_prefix: "Sets the gap between rows and columns in flex layouts. [Docs](https://tailwindcss.com/docs/gap)",
        },
        BoxStylePrefix {
            prefix: "gap_x",
            length: LengthKind::Definite,
            fields: vec![quote! { gap.width }],
            doc_string_prefix: "Sets the gap between columns in flex layouts. [Docs](https://tailwindcss.com/docs/gap#changing-row-and-column-gaps-independently)",
        },
        BoxStylePrefix {
            prefix: "gap_y",
            length: LengthKind::Definite,
            fields: vec![quote! { gap.height }],
            doc_string_prefix: "Sets the gap between rows in flex layouts. [Docs](https://tailwindcss.com/docs/gap#changing-row-and-column-gaps-independently)",
        },
    ]
}

fn box_style_suffixes() -> Vec<BoxStyleSuffix> {
    vec![
        preset("0", quote! { px(0.) }, "0px"),
        preset("0p5", quote! { rems(0.125) }, "2px (0.125rem)"),
        preset("1", quote! { rems(0.25) }, "4px (0.25rem)"),
        preset("1p5", quote! { rems(0.375) }, "6px (0.375rem)"),
        preset("2", quote! { rems(0.5) }, "8px (0.5rem)"),
        preset("2p5", quote! { rems(0.625) }, "10px (0.625rem)"),
        preset("3", quote! { rems(0.75) }, "12px (0.75rem)"),
        preset("3p5", quote! { rems(0.875) }, "14px (0.875rem)"),
        preset("4", quote! { rems(1.) }, "16px (1rem)"),
        preset("5", quote! { rems(1.25) }, "20px (1.25rem)"),
        preset("6", quote! { rems(1.5) }, "24px (1.5rem)"),
        preset("7", quote! { rems(1.75) }, "28px (1.75rem)"),
        preset("8", quote! { rems(2.0) }, "32px (2rem)"),
        preset("9", quote! { rems(2.25) }, "36px (2.25rem)"),
        preset("10", quote! { rems(2.5) }, "40px (2.5rem)"),
        preset("11", quote! { rems(2.75) }, "44px (2.75rem)"),
        preset("12", quote! { rems(3.) }, "48px (3rem)"),
        preset("16", quote! { rems(4.) }, "64px (4rem)"),
        preset("20", quote! { rems(5.) }, "80px (5rem)"),
        preset("24", quote! { rems(6.) }, "96px (6rem)"),
        preset("32", quote! { rems(8.) }, "128px (8rem)"),
        preset("40", quote! { rems(10.) }, "160px (10rem)"),
        preset("48", quote! { rems(12.) }, "192px (12rem)"),
        preset("56", quote! { rems(14.) }, "224px (14rem)"),
        preset("64", quote! { rems(16.) }, "256px (16rem)"),
        preset("72", quote! { rems(18.) }, "288px (18rem)"),
        preset("80", quote! { rems(20.) }, "320px (20rem)"),
        preset("96", quote! { rems(24.) }, "384px (24rem)"),
        preset("112", quote! { rems(28.) }, "448px (28rem)"),
        preset("128", quote! { rems(32.) }, "512px (32rem)"),
        preset("auto", quote! { auto() }, "Auto"),
        preset("px", quote! { px(1.) }, "1px"),
        preset("full", quote! { relative(1.) }, "100%"),
        preset("1_2", quote! { relative(0.5) }, "50% (1/2)"),
        preset("1_3", quote! { relative(1./3.) }, "33% (1/3)"),
        preset("2_3", quote! { relative(2./3.) }, "66% (2/3)"),
        preset("1_4", quote! { relative(0.25) }, "25% (1/4)"),
        preset("2_4", quote! { relative(0.5) }, "50% (2/4)"),
        preset("3_4", quote! { relative(0.75) }, "75% (3/4)"),
        preset("1_5", quote! { relative(0.2) }, "20% (1/5)"),
        preset("2_5", quote! { relative(0.4) }, "40% (2/5)"),
        preset("3_5", quote! { relative(0.6) }, "60% (3/5)"),
        preset("4_5", quote! { relative(0.8) }, "80% (4/5)"),
        preset("1_6", quote! { relative(1./6.) }, "16% (1/6)"),
        preset("5_6", quote! { relative(5./6.) }, "80% (5/6)"),
        preset("1_12", quote! { relative(1./12.) }, "8% (1/12)"),
    ]
}

fn corner_prefixes() -> Vec<BoxStylePrefix> {
    vec![
        BoxStylePrefix {
            prefix: "rounded",
            length: LengthKind::Absolute,
            fields: vec![
                quote! { corner_radii.top_left },
                quote! { corner_radii.top_right },
                quote! { corner_radii.bottom_right },
                quote! { corner_radii.bottom_left },
            ],
            doc_string_prefix: "Sets the border radius of the element. [Docs](https://tailwindcss.com/docs/border-radius)",
        },
        BoxStylePrefix {
            prefix: "rounded_t",
            length: LengthKind::Absolute,
            fields: vec![
                quote! { corner_radii.top_left },
                quote! { corner_radii.top_right },
            ],
            doc_string_prefix: "Sets the border radius of the top side of the element. [Docs](https://tailwindcss.com/docs/border-radius#rounding-sides-separately)",
        },
        BoxStylePrefix {
            prefix: "rounded_b",
            length: LengthKind::Absolute,
            fields: vec![
                quote! { corner_radii.bottom_left },
                quote! { corner_radii.bottom_right },
            ],
            doc_string_prefix: "Sets the border radius of the bottom side of the element. [Docs](https://tailwindcss.com/docs/border-radius#rounding-sides-separately)",
        },
        BoxStylePrefix {
            prefix: "rounded_r",
            length: LengthKind::Absolute,
            fields: vec![
                quote! { corner_radii.top_right },
                quote! { corner_radii.bottom_right },
            ],
            doc_string_prefix: "Sets the border radius of the right side of the element. [Docs](https://tailwindcss.com/docs/border-radius#rounding-sides-separately)",
        },
        BoxStylePrefix {
            prefix: "rounded_l",
            length: LengthKind::Absolute,
            fields: vec![
                quote! { corner_radii.top_left },
                quote! { corner_radii.bottom_left },
            ],
            doc_string_prefix: "Sets the border radius of the left side of the element. [Docs](https://tailwindcss.com/docs/border-radius#rounding-sides-separately)",
        },
        BoxStylePrefix {
            prefix: "rounded_tl",
            length: LengthKind::Absolute,
            fields: vec![quote! { corner_radii.top_left }],
            doc_string_prefix: "Sets the border radius of the top left corner of the element. [Docs](https://tailwindcss.com/docs/border-radius#rounding-corners-separately)",
        },
        BoxStylePrefix {
            prefix: "rounded_tr",
            length: LengthKind::Absolute,
            fields: vec![quote! { corner_radii.top_right }],
            doc_string_prefix: "Sets the border radius of the top right corner of the element. [Docs](https://tailwindcss.com/docs/border-radius#rounding-corners-separately)",
        },
        BoxStylePrefix {
            prefix: "rounded_bl",
            length: LengthKind::Absolute,
            fields: vec![quote! { corner_radii.bottom_left }],
            doc_string_prefix: "Sets the border radius of the bottom left corner of the element. [Docs](https://tailwindcss.com/docs/border-radius#rounding-corners-separately)",
        },
        BoxStylePrefix {
            prefix: "rounded_br",
            length: LengthKind::Absolute,
            fields: vec![quote! { corner_radii.bottom_right }],
            doc_string_prefix: "Sets the border radius of the bottom right corner of the element. [Docs](https://tailwindcss.com/docs/border-radius#rounding-corners-separately)",
        },
    ]
}

fn corner_suffixes() -> Vec<BoxStyleSuffix> {
    vec![
        preset("none", quote! { px(0.) }, "0px"),
        preset("xs", quote! { rems(0.125) }, "2px (0.125rem)"),
        preset("sm", quote! { rems(0.25) }, "4px (0.25rem)"),
        preset("md", quote! { rems(0.375) }, "6px (0.375rem)"),
        preset("lg", quote! { rems(0.5) }, "8px (0.5rem)"),
        preset("xl", quote! { rems(0.75) }, "12px (0.75rem)"),
        preset("2xl", quote! { rems(1.) }, "16px (1rem)"),
        preset("3xl", quote! { rems(1.5) }, "24px (1.5rem)"),
        preset("full", quote! { px(9999.) }, "9999px"),
    ]
}

fn border_prefixes() -> Vec<BoxStylePrefix> {
    vec![
        BoxStylePrefix {
            prefix: "border",
            length: LengthKind::Absolute,
            fields: vec![
                quote! { border_widths.top },
                quote! { border_widths.right },
                quote! { border_widths.bottom },
                quote! { border_widths.left },
            ],
            doc_string_prefix: "Sets the border width of the element. [Docs](https://tailwindcss.com/docs/border-width)",
        },
        BoxStylePrefix {
            prefix: "border_t",
            length: LengthKind::Absolute,
            fields: vec![quote! { border_widths.top }],
            doc_string_prefix: "Sets the border width of the top side of the element. [Docs](https://tailwindcss.com/docs/border-width#individual-sides)",
        },
        BoxStylePrefix {
            prefix: "border_b",
            length: LengthKind::Absolute,
            fields: vec![quote! { border_widths.bottom }],
            doc_string_prefix: "Sets the border width of the bottom side of the element. [Docs](https://tailwindcss.com/docs/border-width#individual-sides)",
        },
        BoxStylePrefix {
            prefix: "border_r",
            length: LengthKind::Absolute,
            fields: vec![quote! { border_widths.right }],
            doc_string_prefix: "Sets the border width of the right side of the element. [Docs](https://tailwindcss.com/docs/border-width#individual-sides)",
        },
        BoxStylePrefix {
            prefix: "border_l",
            length: LengthKind::Absolute,
            fields: vec![quote! { border_widths.left }],
            doc_string_prefix: "Sets the border width of the left side of the element. [Docs](https://tailwindcss.com/docs/border-width#individual-sides)",
        },
        BoxStylePrefix {
            prefix: "border_x",
            length: LengthKind::Absolute,
            fields: vec![
                quote! { border_widths.left },
                quote! { border_widths.right },
            ],
            doc_string_prefix: "Sets the border width of the vertical sides of the element. [Docs](https://tailwindcss.com/docs/border-width#horizontal-and-vertical-sides)",
        },
        BoxStylePrefix {
            prefix: "border_y",
            length: LengthKind::Absolute,
            fields: vec![
                quote! { border_widths.top },
                quote! { border_widths.bottom },
            ],
            doc_string_prefix: "Sets the border width of the horizontal sides of the element. [Docs](https://tailwindcss.com/docs/border-width#horizontal-and-vertical-sides)",
        },
    ]
}

fn border_suffixes() -> Vec<BoxStyleSuffix> {
    vec![
        preset("0", quote! { px(0.) }, "0px"),
        preset("1", quote! { px(1.) }, "1px"),
        preset("2", quote! { px(2.) }, "2px"),
        preset("3", quote! { px(3.) }, "3px"),
        preset("4", quote! { px(4.) }, "4px"),
        preset("5", quote! { px(5.) }, "5px"),
        preset("6", quote! { px(6.) }, "6px"),
        preset("7", quote! { px(7.) }, "7px"),
        preset("8", quote! { px(8.) }, "8px"),
        preset("9", quote! { px(9.) }, "9px"),
        preset("10", quote! { px(10.) }, "10px"),
        preset("11", quote! { px(11.) }, "11px"),
        preset("12", quote! { px(12.) }, "12px"),
        preset("16", quote! { px(16.) }, "16px"),
        preset("20", quote! { px(20.) }, "20px"),
        preset("24", quote! { px(24.) }, "24px"),
        preset("32", quote! { px(32.) }, "32px"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn auto_and_negative_presets_follow_the_length_type() {
        let names = |prefixes, suffixes| {
            generate_box_style_methods(prefixes, suffixes, Visibility::Inherited)
                .into_iter()
                .map(|tokens| {
                    syn::parse2::<syn::ImplItemFn>(tokens)
                        .unwrap()
                        .sig
                        .ident
                        .to_string()
                })
                .collect::<HashSet<_>>()
        };
        let sizes = names(box_prefixes(), box_style_suffixes());
        assert!(sizes.contains("w_auto"));
        assert!(!sizes.contains("w_neg_auto"));
        assert!(sizes.contains("gap_neg_2"));
        assert!(!sizes.contains("gap_auto"));
        let corners = names(corner_prefixes(), corner_suffixes());
        assert!(corners.contains("rounded_md"));
        assert!(!corners.contains("rounded_neg_md"));
        let borders = names(border_prefixes(), border_suffixes());
        assert!(borders.contains("border_2"));
        assert!(!borders.contains("border_neg_2"));
    }
}
