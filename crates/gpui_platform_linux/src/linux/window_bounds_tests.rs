use gpui::{DevicePixels, Size, px, size};

#[test]
fn x11_window_size_and_resize_clamping_prevent_negative_and_wrapping_bounds() {
    use super::x11::{clamp_initial_x11_size, clamp_x11_resize};

    assert_eq!(
        clamp_initial_x11_size(Size {
            width: DevicePixels(-10),
            height: DevicePixels(400),
        }),
        (
            Size {
                width: DevicePixels(800),
                height: DevicePixels(600),
            },
            true
        )
    );
    assert_eq!(
        clamp_initial_x11_size(Size {
            width: DevicePixels(0),
            height: DevicePixels(0),
        }),
        (
            Size {
                width: DevicePixels(800),
                height: DevicePixels(600),
            },
            true
        )
    );
    assert_eq!(
        clamp_initial_x11_size(Size {
            width: DevicePixels(100_000),
            height: DevicePixels(500),
        }),
        (
            Size {
                width: DevicePixels(u16::MAX as i32),
                height: DevicePixels(500),
            },
            false
        )
    );

    assert_eq!(clamp_x11_resize(size(px(0.), px(-20.)), 2.0), (1, 1));
    assert_eq!(clamp_x11_resize(size(px(120.), px(80.)), 1.5), (180, 120));
}
