//! Encodes egui output into the ABI's "FXM1" mesh frame buffer
//! (see ARCHITECTURE.md, "Mesh mód"). The host draws it with WebGL2.

use egui::epaint::{ClippedPrimitive, ImageDelta, Primitive, TextureId};
use egui::{Color32, TextureFilter, TexturesDelta};

pub const MAGIC: u32 = 0x314D_5846; // "FXM1"
const TEX_SET: u32 = 1;
const TEX_FREE: u32 = 2;
const FLAG_PATCH: u32 = 1;
const FLAG_LINEAR: u32 = 2;

/// Stable u32 id for the wire format.
pub fn texture_id(id: TextureId) -> u32 {
    match id {
        TextureId::Managed(n) => (n as u32) << 1,
        TextureId::User(n) => (n as u32) << 1 | 1,
    }
}

#[derive(Default)]
pub struct Encoder {
    pub buf: Vec<u8>,
    /// egui frees textures *after* the frame that still uses them, so frees are
    /// sent at the start of the next frame.
    pending_free: Vec<TextureId>,
}

impl Encoder {
    pub fn encode(&mut self, textures: &TexturesDelta, prims: &[ClippedPrimitive], clear: Color32) {
        let b = &mut self.buf;
        b.clear();
        let n_tex = self.pending_free.len() + textures.set.values().map(|d| d.len()).sum::<usize>();
        let meshes: Vec<(&ClippedPrimitive, &egui::Mesh)> = prims
            .iter()
            .filter_map(|p| match &p.primitive {
                Primitive::Mesh(m) if !m.indices.is_empty() => Some((p, m)),
                _ => None,
            })
            .collect();
        let n_vertices: usize = meshes.iter().map(|(_, m)| m.vertices.len()).sum();
        let n_indices: usize = meshes.iter().map(|(_, m)| m.indices.len()).sum();

        put(b, MAGIC);
        put(b, n_tex as u32);
        put(b, meshes.len() as u32);
        put(b, n_vertices as u32);
        put(b, n_indices as u32);
        put(b, u32::from_le_bytes(clear.to_array()));

        for id in self.pending_free.drain(..) {
            put(b, TEX_FREE);
            put(b, texture_id(id));
        }
        for (id, deltas) in &textures.set {
            for d in deltas {
                put_texture(b, *id, d);
            }
        }
        self.pending_free.extend(textures.free.iter().copied());

        let mut first_index = 0u32;
        for (p, m) in &meshes {
            let c = p.clip_rect;
            for v in [c.min.x, c.min.y, c.max.x, c.max.y] {
                put(b, v.to_bits());
            }
            put(b, texture_id(m.texture_id));
            put(b, first_index);
            put(b, m.indices.len() as u32);
            first_index += m.indices.len() as u32;
        }
        for (_, m) in &meshes {
            for v in &m.vertices {
                for f in [v.pos.x, v.pos.y, v.uv.x, v.uv.y] {
                    put(b, f.to_bits());
                }
                b.extend_from_slice(&v.color.to_array());
            }
        }
        let mut base = 0u32;
        for (_, m) in &meshes {
            for &i in &m.indices {
                put(b, base + i);
            }
            base += m.vertices.len() as u32;
        }
    }
}

#[inline]
fn put(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn put_texture(b: &mut Vec<u8>, id: TextureId, d: &ImageDelta) {
    let egui::ImageData::Color(img) = &d.image;
    let (w, h) = (img.width() as u32, img.height() as u32);
    let (x, y, patch) = match d.pos {
        Some([x, y]) => (x as u32, y as u32, FLAG_PATCH),
        None => (0, 0, 0),
    };
    let linear = if d.options.magnification == TextureFilter::Linear { FLAG_LINEAR } else { 0 };
    for v in [TEX_SET, texture_id(id), x, y, w, h, patch | linear] {
        put(b, v);
    }
    b.reserve(img.pixels().len() * 4);
    for p in img.pixels() {
        b.extend_from_slice(&p.to_array()); // premultiplied RGBA
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::epaint::{ImageDelta, Mesh};
    use egui::{pos2, ColorImage, Rect, TextureOptions};

    fn word(b: &[u8], i: usize) -> u32 {
        u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap())
    }

    fn quad_prim(tex: TextureId, x: f32) -> ClippedPrimitive {
        let mut m = Mesh::default();
        m.add_colored_rect(Rect::from_min_max(pos2(x, 0.0), pos2(x + 10.0, 10.0)), Color32::RED);
        m.texture_id = tex;
        ClippedPrimitive { clip_rect: Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 50.0)), primitive: Primitive::Mesh(m) }
    }

    #[test]
    fn layout_matches_spec() {
        let mut td = TexturesDelta::default();
        let img = ColorImage::new([2, 1], vec![Color32::WHITE, Color32::from_rgba_premultiplied(1, 2, 3, 4)]);
        td.set.insert(TextureId::Managed(0), std::iter::once(ImageDelta::full(img, TextureOptions::LINEAR)).collect());
        let prims = [quad_prim(TextureId::Managed(0), 0.0), quad_prim(TextureId::User(3), 20.0)];
        let mut e = Encoder::default();
        e.encode(&td, &prims, Color32::from_rgb(10, 20, 30));
        let b = &e.buf;

        assert_eq!(word(b, 0), MAGIC);
        assert_eq!((word(b, 1), word(b, 2), word(b, 3), word(b, 4)), (1, 2, 8, 12));
        assert_eq!(b[20..24], [10, 20, 30, 255]);
        // SET id 0, full, linear, 2×1
        assert_eq!((word(b, 6), word(b, 7), word(b, 8), word(b, 9), word(b, 10), word(b, 11), word(b, 12)), (1, 0, 0, 0, 2, 1, 2));
        assert_eq!(b[13 * 4 + 4..13 * 4 + 8], [1, 2, 3, 4]);
        let draws = 15 * 4; // after header (6) + tex cmd (7 + 2 pixels)
        assert_eq!(f32::from_bits(word(b, draws / 4 + 2)), 100.0);
        assert_eq!(word(b, draws / 4 + 4), 0); // tex id Managed(0)
        assert_eq!(word(b, draws / 4 + 7 + 4), 7); // User(3) → 3<<1|1
        assert_eq!((word(b, draws / 4 + 7 + 5), word(b, draws / 4 + 7 + 6)), (6, 6));
        let verts = draws + 2 * 28;
        assert_eq!(b[verts + 16..verts + 20], Color32::RED.to_array());
        let idx = verts + 8 * 20;
        // Second mesh's indices are rebased onto the shared vertex list.
        assert_eq!(word(b, idx / 4 + 6), 4);
        assert_eq!(b.len(), idx + 12 * 4);
        td.clear();
    }

    #[test]
    fn frees_are_deferred_one_frame() {
        let mut td = TexturesDelta::default();
        td.free.insert(TextureId::Managed(5));
        let mut e = Encoder::default();
        e.encode(&td, &[], Color32::BLACK);
        assert_eq!(word(&e.buf, 1), 0, "not freed while the frame may still use it");
        td.clear();
        e.encode(&TexturesDelta::default(), &[], Color32::BLACK);
        assert_eq!((word(&e.buf, 1), word(&e.buf, 6), word(&e.buf, 7)), (1, 2, 10));
    }

    #[test]
    fn patch_flag() {
        let mut td = TexturesDelta::default();
        let img = ColorImage::new([1, 1], vec![Color32::BLACK]);
        td.set.insert(TextureId::Managed(0), std::iter::once(ImageDelta::partial([3, 4], img, TextureOptions::NEAREST)).collect());
        let mut e = Encoder::default();
        e.encode(&td, &[], Color32::BLACK);
        assert_eq!((word(&e.buf, 8), word(&e.buf, 9), word(&e.buf, 12)), (3, 4, 1));
        td.clear();
    }
}
