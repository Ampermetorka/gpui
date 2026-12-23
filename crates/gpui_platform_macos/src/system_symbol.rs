use gpui::{BgraImage, FontWeight, Pixels, Size, px, size};
use objc2_app_kit::{NSGraphicsContext, NSImage, NSImageSymbolConfiguration};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo,
    kCGColorSpaceSRGB,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

const MAX_SIDE: f64 = 4096.;

/// A system symbol drawn in black, with its size in points.
pub struct SystemSymbol {
    /// The size AppKit gives the symbol, before rounding up to whole device pixels.
    pub size: Size<Pixels>,
    /// Premultiplied pixels. The symbol starts at the bottom left corner.
    pub image: BgraImage,
}

/// Draws the SF Symbol `name` at `points` and `weight`, with `scale` device pixels per point.
///
/// With `fills_pixels` AppKit draws the symbol at the size of the whole bitmap, one point per
/// pixel, instead of scaling the context. The outline is then not adjusted to the point size, as
/// in a bitmap that a layer shows with a contents gravity.
///
/// Returns `None` when this version of macOS has no such symbol, or when the size is unusable.
pub fn system_symbol(
    name: &str,
    points: f32,
    weight: FontWeight,
    scale: f32,
    fills_pixels: bool,
) -> Option<SystemSymbol> {
    if !(points > 0. && points.is_finite() && scale > 0. && scale.is_finite()) {
        return None;
    }
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    )?;
    let look = NSImageSymbolConfiguration::configurationWithPointSize_weight(
        points.into(),
        appkit_weight(weight),
    );
    let image = image.imageWithSymbolConfiguration(&look)?;
    let points = image.size();
    let [width, height] =
        [points.width, points.height].map(|side| (side * f64::from(scale)).ceil());
    if !(1. ..=MAX_SIDE).contains(&width) || !(1. ..=MAX_SIDE).contains(&height) {
        return None;
    }
    let (columns, rows) = (width as usize, height as usize);
    let mut pixels = vec![0; columns * rows * 4];
    // SAFETY: `pixels` holds `rows` rows of `columns` 4-byte pixels and outlives the context,
    // which nothing keeps after the graphics state is restored.
    unsafe {
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB))?;
        let context = CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            columns,
            rows,
            8,
            columns * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0,
        )?;
        let area = if fills_pixels {
            NSSize::new(width, height)
        } else {
            CGContext::scale_ctm(Some(&context), scale.into(), scale.into());
            points
        };
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(
            &NSGraphicsContext::graphicsContextWithCGContext_flipped(&context, false),
        ));
        image.drawInRect(NSRect::new(NSPoint::new(0., 0.), area));
        NSGraphicsContext::restoreGraphicsState_class();
    }
    Some(SystemSymbol {
        size: size(px(points.width as f32), px(points.height as f32)),
        image: BgraImage::keep_premultiplied(columns as u32, rows as u32, pixels).ok()?,
    })
}

/// The nearest `NSFontWeight`.
fn appkit_weight(weight: FontWeight) -> f64 {
    match weight.0 {
        ..150. => -0.8,
        150. ..250. => -0.6,
        250. ..350. => -0.4,
        350. ..450. => 0.,
        450. ..550. => 0.23,
        550. ..650. => 0.3,
        650. ..750. => 0.4,
        750. ..850. => 0.56,
        _ => 0.62,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coverage(symbol: &SystemSymbol) -> u64 {
        symbol
            .image
            .as_bytes()
            .chunks_exact(4)
            .map(|pixel| u64::from(pixel[3]))
            .sum()
    }

    #[test]
    fn a_symbol_follows_its_size_scale_and_weight() {
        let draw = |weight, scale| system_symbol("lock.fill", 20., weight, scale, false).unwrap();
        let plain = draw(FontWeight::NORMAL, 1.);
        let sharp = draw(FontWeight::NORMAL, 2.);
        let heavy = draw(FontWeight::BLACK, 2.);
        assert!(plain.size.width > px(5.) && plain.size.height > px(10.));
        assert_eq!(plain.size, sharp.size);
        assert_eq!(
            sharp.image.size().width.0,
            (f32::from(sharp.size.width) * 2.).ceil() as i32
        );
        assert!(coverage(&sharp) > 3 * coverage(&plain));
        assert_ne!(coverage(&heavy), coverage(&sharp));
        let filled = system_symbol("lock.fill", 20., FontWeight::NORMAL, 2., true).unwrap();
        assert_eq!(filled.image.size(), sharp.image.size());
        assert!(coverage(&filled) > 3 * coverage(&plain));
    }

    #[test]
    fn an_unknown_name_or_size_draws_nothing() {
        let weight = FontWeight::NORMAL;
        assert!(system_symbol("no.such.symbol", 20., weight, 1., false).is_none());
        assert!(system_symbol("", 20., weight, 1., false).is_none());
        assert!(system_symbol("lock.fill", 0., weight, 1., false).is_none());
        assert!(system_symbol("lock.fill", f32::NAN, weight, 1., false).is_none());
        assert!(system_symbol("lock.fill", 20., weight, f32::INFINITY, false).is_none());
        assert!(system_symbol("lock.fill", 1e6, weight, 8., false).is_none());
    }
}
