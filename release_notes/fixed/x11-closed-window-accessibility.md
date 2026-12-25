gpui_platform_linux: Take a closed X11 window out of the accessibility tree
while a dialog that was opened from it is still open, as on Wayland. Screen
readers kept listing it.
