gpui_platform_macos, gpui_platform_windows: `Window::set_input_region` works on macOS and Windows, so
clicks pass through an overlay window with an empty region. Around the rectangles of another region,
the window ignores clicks, but keeps them from other applications.
