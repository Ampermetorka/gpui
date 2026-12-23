use std::{fs::File, io::Write as _, os::fd::AsFd as _};

use anyhow::Context as _;
use gpui::BgraImage;
use rustix::fs::{MemfdFlags, memfd_create};
use wayland_client::protocol::wl_shm;
use wayland_protocols::xdg::shell::client::xdg_toplevel;

use super::client::Globals;

const BYTES_PER_PIXEL: usize = 4;

/// Shows an icon for one window instead of the one of its application. It applies with the next
/// commit of the window's surface.
pub(super) fn set_window_icon(
    globals: &Globals,
    toplevel: &xdg_toplevel::XdgToplevel,
    image: &BgraImage,
) -> anyhow::Result<()> {
    let Some(manager) = &globals.toplevel_icon_manager else {
        return Ok(());
    };
    let side = image.size().width.0.max(image.size().height.0);
    let stride = side.checked_mul(BYTES_PER_PIXEL as i32);
    let length = stride.and_then(|stride| stride.checked_mul(side));
    let (stride, length) = stride.zip(length).context("The window icon is too large")?;
    let mut file = File::from(memfd_create("gpui-window-icon", MemfdFlags::CLOEXEC)?);
    file.write_all(&square_pixels(image, side as usize))?;

    let qh = &globals.qh;
    let pool = globals.shm.create_pool(file.as_fd(), length, qh, ());
    let format = wl_shm::Format::Argb8888;
    let buffer = pool.create_buffer(0, side, side, stride, format, qh, ());
    let icon = manager.create_icon(qh, ());
    icon.add_buffer(&buffer, 1);
    manager.set_icon(toplevel, Some(&icon));
    // The window keeps the icon, and only the icon needs its buffer.
    icon.destroy();
    buffer.destroy();
    pool.destroy();
    Ok(())
}

/// The premultiplied pixels of a transparent square with the image in its middle, as the
/// protocol only takes squares.
fn square_pixels(image: &BgraImage, side: usize) -> Vec<u8> {
    let [width, height] = [image.size().width, image.size().height].map(|side| side.0 as usize);
    let mut square = vec![[0; BYTES_PER_PIXEL]; side * side];
    let (left, top) = ((side - width) / 2, (side - height) / 2);
    let rows = square.chunks_exact_mut(side).skip(top);
    for (row, pixels) in rows.zip(image.pixels().chunks_exact(width)) {
        row[left..left + width].copy_from_slice(pixels);
    }
    if !image.is_premultiplied() {
        for [colors @ .., alpha] in &mut square {
            for color in colors {
                *color = ((u16::from(*color) * u16::from(*alpha) + 127) / 255) as u8;
            }
        }
    }
    square.into_flattened()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_icon_becomes_a_premultiplied_square() {
        let wide = vec![255, 128, 0, 128, 10, 20, 30, 255];
        let pixels = [[128, 64, 0, 128, 10, 20, 30, 255], [0; 8]];
        let image = BgraImage::from_bgra(2, 1, wide).unwrap();
        assert_eq!(square_pixels(&image, 2), pixels.concat());

        let tall = BgraImage::keep_premultiplied(1, 3, vec![9; 12]).unwrap();
        let row = [0, 0, 0, 0, 9, 9, 9, 9, 0, 0, 0, 0];
        assert_eq!(square_pixels(&tall, 3), [row; 3].concat());
    }
}
