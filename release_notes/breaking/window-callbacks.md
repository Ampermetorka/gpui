gpui: A `PlatformWindow` now keeps what GPUI registers with its `on_*` methods in a
`WindowCallbacks`, which holds each callback in a `CallbackSlot`.
[Move your window's callbacks there](#migration).

## Migrate custom `PlatformWindow` implementations

- Keep an `Rc<WindowCallbacks>` in the window, created with `Rc::default()`, and
  return a clone of it from the new `callbacks` method.
- Remove your `on_*` methods, which now have an implementation. Keep one only if it
  does more than store the callback.
- Call a callback with `callbacks.resize.with(|callback| callback(size, scale_factor))`,
  and pass input with `callbacks.dispatch_input(input)`. The slot keeps the callback
  usable when it calls back into the window or registers another one.
