gpui_platform_linux: Respect `WindowOptions::is_movable` and
`WindowOptions::is_minimizable` on X11, and ignore `Window::start_window_move` in
Wayland windows that aren't movable.
