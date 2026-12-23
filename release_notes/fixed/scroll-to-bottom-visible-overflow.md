gpui: `ScrollHandle::scroll_to_bottom` no longer moves the content of an element
that does not scroll vertically, such as one with only `overflow_x_scroll`. The
user had no way to scroll it back.
