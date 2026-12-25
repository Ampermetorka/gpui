gpui: A `Platform` now keeps what GPUI registers with its `on_*` methods in a
`PlatformCallbacks`, which holds each callback in a `CallbackSlot`.
[Move your platform's callbacks there](#migration).

## Migrate custom `Platform` implementations

- Keep an `Rc<PlatformCallbacks>` in the platform, created with `Rc::default()`, and
  return a clone of it from the new `callbacks` method.
- Remove your `on_*` methods that only store a callback. They now have an
  implementation.
- Call a callback with `callbacks.displays_changed.with(|callback| callback())`. The
  slot keeps the callback usable when it calls back into the platform or registers
  another one.
