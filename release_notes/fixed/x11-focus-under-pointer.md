gpui_platform_linux: Don't report an X11 window as active when it is only under
the pointer. A window that was minimized under KWin could stay active until it was
used again.
