gpui_platform_linux: Support `WindowKind::AnchoredPopup` on X11. Applications
that fell back to in-window popovers after a `PopupNotSupportedError` now get
native popups there too.
