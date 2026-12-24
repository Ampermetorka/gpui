gpui_platform_linux: Keep the last size when an app resizes a window twice in
quick succession on Wayland. Compositors like Sway answer each resize, and the
answer to the first one brought its size back.
