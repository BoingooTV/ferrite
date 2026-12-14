//! Ferrite: the Nyan Cat and BMO progress bar snippets, drawn natively.
//! The GIFs are the snippets' own images, bundled from assets/spotify-rust.

use std::sync::Arc;

use egui::{Color32, Rect, TextureHandle, TextureOptions, Ui, pos2, vec2};
use image::AnimationDecoder;

use crate::settings::ProgressSprite;

const NYAN_GIF: &[u8] = include_bytes!("../../assets/spotify-rust/nyan.gif");
const BMO_GIF: &[u8] = include_bytes!("../../assets/spotify-rust/bmo.gif");
const RAINBOW_PNG: &[u8] = include_bytes!("../../assets/spotify-rust/rainbow.png");
/// Frames are kept no larger than this, so a 500px GIF costs kilobytes, not megabytes.
const MAX_SIDE: u32 = 64;

struct Frames {
    textures: Vec<TextureHandle>,
    /// When each frame ends, in seconds from the loop's start.
    ends: Vec<f32>,
    aspect: f32,
}

impl Frames {
    fn at(&self, time: f64) -> &TextureHandle {
        let total = *self.ends.last().unwrap_or(&1.0);
        let t = (time % f64::from(total)) as f32;
        let i = self.ends.partition_point(|end| *end <= t).min(self.textures.len() - 1);
        &self.textures[i]
    }
}

/// Decodes `gif` into downscaled textures; `None` if it is not a readable GIF.
fn decode(ctx: &egui::Context, name: &str, gif: &[u8]) -> Option<Frames> {
    let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(gif)).ok()?;
    let mut textures = Vec::new();
    let mut ends = Vec::new();
    let mut elapsed = 0.0;
    let mut aspect = 1.0;
    for (i, frame) in decoder.into_frames().enumerate() {
        let frame = frame.ok()?;
        let (num, den) = frame.delay().numer_denom_ms();
        // Browsers draw delays under 20ms as 100ms; do the same.
        let ms = if den == 0 || num / den.max(1) < 20 { 100.0 } else { num as f32 / den as f32 };
        let mut buffer = frame.into_buffer();
        aspect = buffer.width() as f32 / buffer.height().max(1) as f32;
        if buffer.width().max(buffer.height()) > MAX_SIDE {
            let scale = MAX_SIDE as f32 / buffer.width().max(buffer.height()) as f32;
            let (w, h) = ((buffer.width() as f32 * scale) as u32, (buffer.height() as f32 * scale) as u32);
            buffer = image::imageops::resize(&buffer, w.max(1), h.max(1), image::imageops::FilterType::Triangle);
        }
        let size = [buffer.width() as usize, buffer.height() as usize];
        let image = egui::ColorImage::from_rgba_unmultiplied(size, buffer.as_raw());
        textures.push(ctx.load_texture(format!("{name}-{i}"), image, TextureOptions::NEAREST));
        elapsed += ms / 1000.0;
        ends.push(elapsed);
    }
    (!textures.is_empty()).then_some(Frames { textures, ends, aspect })
}

struct Sprites {
    nyan: Option<Frames>,
    bmo: Option<Frames>,
    rainbow: Option<TextureHandle>,
}

fn sprites(ctx: &egui::Context) -> Arc<Sprites> {
    let id = egui::Id::unique("spotify-rust-sprites");
    if let Some(s) = ctx.data(|d| d.get_temp::<Arc<Sprites>>(id)) {
        return s;
    }
    let rainbow = image::load_from_memory(RAINBOW_PNG).ok().map(|img| {
        let rgba = img.to_rgba8();
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        );
        ctx.load_texture("nyan-rainbow", image, TextureOptions::NEAREST)
    });
    let s = Arc::new(Sprites {
        nyan: decode(ctx, "nyan", NYAN_GIF),
        bmo: decode(ctx, "bmo", BMO_GIF),
        rainbow,
    });
    ctx.data_mut(|d| d.insert_temp(id, s.clone()));
    s
}

/// Paints `kind` riding the progress bar `bar` at `fraction`. Animates only
/// while `playing` and the system allows motion.
pub fn paint(ui: &Ui, kind: ProgressSprite, bar: Rect, fraction: f32, playing: bool) {
    if kind == ProgressSprite::Off {
        return;
    }
    let ctx = ui.ctx();
    let sprites = sprites(ctx);
    let still = crate::motion::reduced(ctx);
    let time = if playing && !still { ui.input(|i| i.time) } else { 0.0 };
    let x = bar.left() + bar.width() * fraction.clamp(0.0, 1.0);
    let cy = bar.center().y;
    let painter = ui.painter();
    let full_uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let frames = match kind {
        ProgressSprite::Nyan => {
            // The rainbow trail over the played part, as the snippet's background.
            if let Some(rainbow) = &sprites.rainbow {
                let trail = Rect::from_min_max(pos2(bar.left(), cy - 5.0), pos2(x, cy + 5.0));
                painter.image(rainbow.id(), trail, full_uv, Color32::WHITE);
            }
            sprites.nyan.as_ref()
        }
        ProgressSprite::Bmo => sprites.bmo.as_ref(),
        ProgressSprite::Off => None,
    };
    let Some(frames) = frames else { return };
    let height = 22.0;
    let size = vec2(height * frames.aspect, height);
    painter.image(frames.at(time).id(), Rect::from_center_size(pos2(x, cy), size), full_uv, Color32::WHITE);
    if playing && !still {
        crate::theme::repaint_after(ctx, std::time::Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_sprites_decode() {
        let ctx = egui::Context::default();
        let nyan = super::decode(&ctx, "nyan", super::NYAN_GIF).expect("nyan decodes");
        let bmo = super::decode(&ctx, "bmo", super::BMO_GIF).expect("bmo decodes");
        assert!(nyan.textures.len() > 1 && bmo.textures.len() > 1, "both are animated");
        assert!(bmo.textures[0].resolution().iter().all(|s| *s as u32 <= super::MAX_SIDE));
        assert!(image::load_from_memory(super::RAINBOW_PNG).is_ok());
    }
}
