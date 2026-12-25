gpui: Lay out and paint `div` elements faster and with fewer allocations, above all in long
lists and tables, and skip the mouse listeners and quads of elements that are scrolled out of view.
