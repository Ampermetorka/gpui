gpui_platform_linux: `App::register_url_scheme` now makes the app the default one
for a URL scheme. It needs the identifier given to `App::set_app_identity` to
have an installed desktop entry, and `xdg-mime`.
