use eframe::egui::{self, ColorImage, IconData, TextureHandle, TextureOptions};

const LOGO_SVG: &[u8] = include_bytes!("../assets/tetherust.svg");

fn rasterize_svg_premultiplied(size: u32) -> Option<Vec<u8>> {
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(LOGO_SVG, &opt).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let sx = size as f32 / tree.size().width();
    let sy = size as f32 / tree.size().height();
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(sx, sy),
        &mut pixmap.as_mut(),
    );
    Some(pixmap.take())
}

fn unpremultiply_rgba(premul: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(premul.len());
    for px in premul.chunks_exact(4) {
        let a = px[3];
        if a == 0 || a == 255 {
            out.extend_from_slice(px);
        } else {
            let af = a as f32 / 255.0;
            out.push(((px[0] as f32 / af).round().clamp(0.0, 255.0)) as u8);
            out.push(((px[1] as f32 / af).round().clamp(0.0, 255.0)) as u8);
            out.push(((px[2] as f32 / af).round().clamp(0.0, 255.0)) as u8);
            out.push(a);
        }
    }
    out
}

/// Rasterizes the embedded `assets/tetherust.svg` for the native OS window icon.
pub fn load_window_icon() -> Option<IconData> {
    let size = 64;
    let premul = rasterize_svg_premultiplied(size)?;
    let rgba = unpremultiply_rgba(&premul);
    Some(IconData {
        rgba,
        width: size,
        height: size,
    })
}

/// Rasterizes the embedded `assets/tetherust.svg` as a crisp HiDPI `egui` texture.
pub fn load_logo_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let size = 128;
    let premul = rasterize_svg_premultiplied(size)?;
    let image = ColorImage::from_rgba_premultiplied([size as usize, size as usize], &premul);
    Some(ctx.load_texture("tetherust_logo", image, TextureOptions::LINEAR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_svg_rasterizes_cleanly() {
        let icon = load_window_icon().expect("assets/tetherust.svg should rasterize");
        assert_eq!(icon.width, 64);
        assert_eq!(icon.height, 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
        // Ensure non-empty pixels were drawn
        assert!(icon.rgba.iter().any(|&b| b != 0));
    }
}
