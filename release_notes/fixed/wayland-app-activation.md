gpui_platform_linux: Make `App::activate` work on Wayland. A dropped file brings its
window forward, and the app comes back to the last focused window. `App::window_stack`
lists the visible windows there, and a file dialog keeps its window as parent while the
app has no focus.
