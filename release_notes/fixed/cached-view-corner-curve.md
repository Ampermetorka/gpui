gpui: Draw a cached view with the corner shape of its parent when that shape
changes in `Window::with_corner_curve`. It kept the old one until something else in
the view changed.
