gpui_platform_linux: The keyboard map is read when the first key binding with Shift
needs it instead of at start, which saves work on the main thread of a starting app.
