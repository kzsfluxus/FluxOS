//! Software rasterizer for egui's tessellated meshes.
//!
//! egui already anti-aliases with feathered edges, so plain coverage sampling
//! at pixel centers is enough. A top-left fill rule keeps shared triangle edges
//! from being blended twice. Colors are premultiplied, like egui's.

use egui::epaint::{ClippedPrimitive, Primitive, TextureId};
use egui::{Color32, TexturesDelta};
use std::collections::HashMap;

struct Texture {
    w: usize,
    h: usize,
    px: Vec<Color32>,
}

#[derive(Default)]
pub struct Raster {
    pub width: usize,
    pub height: usize,
    /// RGBA8 in memory order (`0xAABBGGRR` on little-endian), as the host expects.
    pub pixels: Vec<u32>,
    textures: HashMap<TextureId, Texture>,
    pub triangles: usize,
}

impl Raster {
    pub fn resize(&mut self, w: usize, h: usize) {
        if w != self.width || h != self.height {
            self.width = w.max(1);
            self.height = h.max(1);
            self.pixels = vec![0xFF00_0000; self.width * self.height];
        }
    }

    pub fn set_textures(&mut self, delta: &TexturesDelta) {
        // Each texture may get several deltas per frame; apply them in order.
        for (id, deltas) in &delta.set {
            for d in deltas {
                self.apply_delta(*id, d);
            }
        }
    }

    fn apply_delta(&mut self, id: TextureId, d: &egui::epaint::ImageDelta) {
        {
            let egui::ImageData::Color(img) = &d.image;
            let (w, h) = (img.width(), img.height());
            match d.pos {
                None => {
                    self.textures.insert(id, Texture { w, h, px: img.pixels().to_vec() });
                }
                Some([x0, y0]) => {
                    if let Some(t) = self.textures.get_mut(&id) {
                        for y in 0..h {
                            let dst = (y0 + y) * t.w + x0;
                            t.px[dst..dst + w].copy_from_slice(&img.pixels()[y * w..(y + 1) * w]);
                        }
                    }
                }
            }
        }
    }

    pub fn free_textures(&mut self, delta: &TexturesDelta) {
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    pub fn clear(&mut self, c: Color32) {
        self.pixels.fill(u32::from_le_bytes(c.to_array()));
    }

    pub fn draw(&mut self, prims: &[ClippedPrimitive], ppp: f32) {
        self.triangles = 0;
        for p in prims {
            let Primitive::Mesh(mesh) = &p.primitive else { continue };
            let clip = [
                ((p.clip_rect.min.x * ppp).round().max(0.0) as i32),
                ((p.clip_rect.min.y * ppp).round().max(0.0) as i32),
                ((p.clip_rect.max.x * ppp).round().min(self.width as f32) as i32),
                ((p.clip_rect.max.y * ppp).round().min(self.height as f32) as i32),
            ];
            if clip[0] >= clip[2] || clip[1] >= clip[3] {
                continue;
            }
            let Some(tex) = self.textures.get(&mesh.texture_id) else { continue };
            for tri in mesh.indices.chunks_exact(3) {
                let v = [
                    &mesh.vertices[tri[0] as usize],
                    &mesh.vertices[tri[1] as usize],
                    &mesh.vertices[tri[2] as usize],
                ];
                self.triangles += 1;
                draw_triangle(&mut self.pixels, self.width, clip, tex, v, ppp);
            }
        }
    }
}

#[inline]
fn sample(tex: &Texture, u: f32, v: f32) -> [u32; 4] {
    let x = ((u * tex.w as f32) as usize).min(tex.w - 1);
    let y = ((v * tex.h as f32) as usize).min(tex.h - 1);
    let c = tex.px[y * tex.w + x];
    [c.r() as u32, c.g() as u32, c.b() as u32, c.a() as u32]
}

/// x / 255, rounded, exact for 0..=65535 (no division instruction).
#[inline(always)]
fn div255(x: u32) -> u32 {
    let x = x + 128;
    (x + (x >> 8)) >> 8
}

#[inline(always)]
fn pack(c: [u32; 4]) -> u32 {
    c[0].min(255) | c[1].min(255) << 8 | c[2].min(255) << 16 | c[3].min(255) << 24
}

/// Multiplies all four channels of a packed pixel by `s / 255`, two channels per multiply.
#[inline(always)]
fn scale(p: u32, s: u32) -> u32 {
    let mut rb = (p & 0x00FF_00FF) * s + 0x0080_0080;
    rb = ((rb + ((rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF;
    let mut ga = ((p >> 8) & 0x00FF_00FF) * s + 0x0080_0080;
    ga = (ga + ((ga >> 8) & 0x00FF_00FF)) & 0xFF00_FF00;
    rb | ga
}

/// Premultiplied "source over": out = src + dst * (1 - src.a).
/// Valid premultiplied input (channel <= alpha) cannot overflow.
#[inline(always)]
fn blend(dst: &mut u32, src: u32) {
    let a = src >> 24;
    if a == 255 {
        *dst = src;
    } else if src != 0 {
        *dst = src.wrapping_add(scale(*dst, 255 - a));
    }
}

fn draw_triangle(
    fb: &mut [u32],
    stride: usize,
    clip: [i32; 4],
    tex: &Texture,
    v: [&egui::epaint::Vertex; 3],
    ppp: f32,
) {
    let mut p = [
        (v[0].pos.x * ppp, v[0].pos.y * ppp),
        (v[1].pos.x * ppp, v[1].pos.y * ppp),
        (v[2].pos.x * ppp, v[2].pos.y * ppp),
    ];
    let mut order = [0usize, 1, 2];
    let mut area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
    if area.abs() < 1e-6 {
        return;
    }
    if area < 0.0 {
        p.swap(1, 2);
        order.swap(1, 2);
        area = -area;
    }

    let min_x = (p[0].0.min(p[1].0).min(p[2].0).floor() as i32).max(clip[0]);
    let max_x = (p[0].0.max(p[1].0).max(p[2].0).ceil() as i32).min(clip[2]);
    let min_y = (p[0].1.min(p[1].1).min(p[2].1).floor() as i32).max(clip[1]);
    let max_y = (p[0].1.max(p[1].1).max(p[2].1).ceil() as i32).min(clip[3]);
    if min_x >= max_x || min_y >= max_y {
        return;
    }

    // Edge i is opposite vertex i: from p[(i+1)%3] to p[(i+2)%3].
    // w_i(x, y) = a_i * x + b_i * y + c_i, positive inside (clockwise in y-down space).
    let mut a = [0.0f32; 3];
    let mut b = [0.0f32; 3];
    let mut c = [0.0f32; 3];
    let mut top_left = [false; 3];
    for i in 0..3 {
        let (s, e) = (p[(i + 1) % 3], p[(i + 2) % 3]);
        a[i] = s.1 - e.1;
        b[i] = e.0 - s.0;
        c[i] = s.0 * e.1 - s.1 * e.0;
        // Top-left rule: pixels exactly on a top or left edge belong to this triangle.
        top_left[i] = (a[i] == 0.0 && b[i] < 0.0) || a[i] > 0.0;
    }

    let vx = [v[order[0]], v[order[1]], v[order[2]]];
    let col = |k: usize| {
        let c = vx[k].color;
        [c.r() as f32, c.g() as f32, c.b() as f32, c.a() as f32]
    };
    let (c0, c1, c2) = (col(0), col(1), col(2));
    let uniform = vx[0].color == vx[1].color && vx[1].color == vx[2].color && vx[0].uv == vx[1].uv && vx[1].uv == vx[2].uv;

    // Fast path: one color and one texel for the whole triangle (most UI rectangles).
    let solid = if uniform {
        let t = sample(tex, vx[0].uv.x, vx[0].uv.y);
        let vc = vx[0].color;
        Some(pack([
            div255(t[0] * vc.r() as u32),
            div255(t[1] * vc.g() as u32),
            div255(t[2] * vc.b() as u32),
            div255(t[3] * vc.a() as u32),
        ]))
    } else {
        None
    };
    let inv_area = 1.0 / area;
    let same_color = vx[0].color == vx[1].color && vx[1].color == vx[2].color;
    let tint = (same_color && solid.is_none()).then(|| {
        let c = vx[0].color;
        [c.r() as u32, c.g() as u32, c.b() as u32, c.a() as u32]
    });
    let tint_packed = tint.map(pack);
    // Same texel everywhere but colors vary (shadows, fades): interpolate color only.
    let same_uv = vx[0].uv == vx[1].uv && vx[1].uv == vx[2].uv;
    let gradient_texel = (same_uv && !same_color).then(|| sample(tex, vx[0].uv.x, vx[0].uv.y));
    let dcol: [f32; 4] = std::array::from_fn(|k| (c0[k] * a[0] + c1[k] * a[1] + c2[k] * a[2]) * inv_area);
    // d(uv)/dx along a row.
    let du = (vx[0].uv.x * a[0] + vx[1].uv.x * a[1] + vx[2].uv.x * a[2]) * inv_area;
    let dv = (vx[0].uv.y * a[0] + vx[1].uv.y * a[1] + vx[2].uv.y * a[2]) * inv_area;
    let solid_word = solid.filter(|s| s >> 24 == 255);

    for y in min_y..max_y {
        let py = y as f32 + 0.5;
        // Edge i at row y: w_i(x) = a_i * (x + 0.5) + k_i.
        let k = [b[0] * py + c[0], b[1] * py + c[1], b[2] * py + c[2]];
        let inside = |i: usize, x: i32| {
            let w = a[i] * (x as f32 + 0.5) + k[i];
            w > 0.0 || (w == 0.0 && top_left[i])
        };
        // Analytic span, then exact checks at its ends (float bounds can be off by one).
        let mut lo = min_x as f32;
        let mut hi = max_x as f32;
        let mut empty = false;
        for i in 0..3 {
            if a[i] > 0.0 {
                lo = lo.max(-k[i] / a[i] - 0.5);
            } else if a[i] < 0.0 {
                hi = hi.min(-k[i] / a[i] - 0.5 + 1.0);
            } else if !(k[i] > 0.0 || (k[i] == 0.0 && top_left[i])) {
                empty = true;
            }
        }
        if empty || lo >= hi {
            continue;
        }
        let mut x0 = (lo.floor() as i32 - 1).max(min_x);
        let mut x1 = (hi.ceil() as i32 + 1).min(max_x);
        let all = |x: i32| inside(0, x) && inside(1, x) && inside(2, x);
        while x0 < x1 && !all(x0) {
            x0 += 1;
        }
        while x1 > x0 && !all(x1 - 1) {
            x1 -= 1;
        }
        if x0 >= x1 {
            continue;
        }
        let row = y as usize * stride;
        let span = &mut fb[row + x0 as usize..row + x1 as usize];

        if let Some(word) = solid_word {
            span.fill(word);
        } else if let Some(s) = solid {
            for d in span.iter_mut() {
                blend(d, s);
            }
        } else if let Some(vc) = tint {
            // One color, varying texture coordinates (text glyphs): step u/v linearly.
            let px = x0 as f32 + 0.5;
            let l = [(a[0] * px + k[0]) * inv_area, (a[1] * px + k[1]) * inv_area, (a[2] * px + k[2]) * inv_area];
            let mut u = vx[0].uv.x * l[0] + vx[1].uv.x * l[1] + vx[2].uv.x * l[2];
            let mut v = vx[0].uv.y * l[0] + vx[1].uv.y * l[1] + vx[2].uv.y * l[2];
            for d in span.iter_mut() {
                let t = sample(tex, u, v);
                u += du;
                v += dv;
                if t[3] == 0 && t[0] == 0 {
                    continue;
                }
                let src = if t[0] == t[3] && t[1] == t[3] && t[2] == t[3] {
                    // White premultiplied texel (font atlas): color × coverage.
                    scale(tint_packed.unwrap_or(0), t[3])
                } else {
                    pack([div255(t[0] * vc[0]), div255(t[1] * vc[1]), div255(t[2] * vc[2]), div255(t[3] * vc[3])])
                };
                blend(d, src);
            }
        } else if let Some(t) = gradient_texel {
            let px = x0 as f32 + 0.5;
            let l = [(a[0] * px + k[0]) * inv_area, (a[1] * px + k[1]) * inv_area, (a[2] * px + k[2]) * inv_area];
            let mut col: [f32; 4] = std::array::from_fn(|k| c0[k] * l[0] + c1[k] * l[1] + c2[k] * l[2]);
            let white = t == [255, 255, 255, 255];
            for d in span.iter_mut() {
                let c: [u32; 4] = std::array::from_fn(|k| (col[k] + 0.5).max(0.0) as u32);
                let src = if white { pack(c) } else { pack(std::array::from_fn(|k| div255(t[k] * c[k].min(255)))) };
                blend(d, src);
                for k in 0..4 {
                    col[k] += dcol[k];
                }
            }
        } else {
            let px = x0 as f32 + 0.5;
            let mut w = [a[0] * px + k[0], a[1] * px + k[1], a[2] * px + k[2]];
            for d in span.iter_mut() {
                let (l0, l1, l2) = (w[0] * inv_area, w[1] * inv_area, w[2] * inv_area);
                let u = vx[0].uv.x * l0 + vx[1].uv.x * l1 + vx[2].uv.x * l2;
                let vv = vx[0].uv.y * l0 + vx[1].uv.y * l1 + vx[2].uv.y * l2;
                let t = sample(tex, u, vv);
                let mut s = [0u32; 4];
                for k in 0..4 {
                    let vc = c0[k] * l0 + c1[k] * l1 + c2[k] * l2;
                    s[k] = (t[k] as f32 * vc * (1.0 / 255.0) + 0.5) as u32;
                }
                blend(d, pack(s));
                w[0] += a[0];
                w[1] += a[1];
                w[2] += a[2];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::epaint::{Mesh, Vertex};
    use egui::{pos2, Rect};

    fn white_tex(r: &mut Raster) {
        r.textures.insert(TextureId::default(), Texture { w: 1, h: 1, px: vec![Color32::WHITE] });
    }

    fn quad(color: Color32, x0: f32, y0: f32, x1: f32, y1: f32) -> ClippedPrimitive {
        let mut m = Mesh::default();
        m.add_colored_rect(Rect::from_min_max(pos2(x0, y0), pos2(x1, y1)), color);
        ClippedPrimitive { clip_rect: Rect::EVERYTHING, primitive: Primitive::Mesh(m) }
    }

    #[test]
    fn packed_math_matches_reference() {
        for x in 0..=255u32 {
            for k in [0u32, 1, 77, 128, 254, 255] {
                assert_eq!(div255(x * k), ((x * k) as f32 / 255.0).round() as u32);
                let p = x | (255 - x) << 8 | (x / 2) << 16 | k << 24;
                let got = scale(p, k).to_le_bytes();
                let want = p.to_le_bytes().map(|c| ((c as u32 * k) as f32 / 255.0).round() as u8);
                assert_eq!(got, want, "x={x} k={k}");
            }
        }
        // Half-transparent white over black, then over white.
        let src = pack([128, 128, 128, 128]);
        let mut d = 0xFF00_0000;
        blend(&mut d, src);
        assert_eq!(d.to_le_bytes(), [128, 128, 128, 255]);
        let mut d = 0xFFFF_FFFF;
        blend(&mut d, src);
        assert_eq!(d.to_le_bytes(), [255, 255, 255, 255]);
    }

    #[test]
    fn rect_covers_exact_pixels() {
        let mut r = Raster::default();
        r.resize(10, 10);
        white_tex(&mut r);
        r.clear(Color32::BLACK);
        r.draw(&[quad(Color32::RED, 2.0, 3.0, 6.0, 5.0)], 1.0);
        let red = r.pixels.iter().filter(|&&p| p == 0xFF00_00FF).count();
        assert_eq!(red, 4 * 2);
        assert_eq!(r.pixels[3 * 10 + 2], 0xFF00_00FF);
        assert_eq!(r.pixels[5 * 10 + 2], 0xFF00_0000);
    }

    #[test]
    fn shared_edge_not_blended_twice() {
        // Half-transparent quad: the diagonal shared by its two triangles must
        // look the same as the rest.
        let mut r = Raster::default();
        r.resize(8, 8);
        white_tex(&mut r);
        r.clear(Color32::BLACK);
        let c = Color32::from_rgba_premultiplied(100, 0, 0, 128);
        r.draw(&[quad(c, 0.0, 0.0, 8.0, 8.0)], 1.0);
        let first = r.pixels[0];
        assert!(r.pixels.iter().all(|&p| p == first), "seam on shared edge");
    }

    #[test]
    fn scales_with_ppp() {
        let mut r = Raster::default();
        r.resize(20, 20);
        white_tex(&mut r);
        r.clear(Color32::BLACK);
        r.draw(&[quad(Color32::GREEN, 1.0, 1.0, 3.0, 3.0)], 2.0);
        let g = r.pixels.iter().filter(|&&p| p == 0xFF00_FF00).count();
        assert_eq!(g, 16);
    }

    #[test]
    fn clip_rect_respected() {
        let mut r = Raster::default();
        r.resize(10, 10);
        white_tex(&mut r);
        r.clear(Color32::BLACK);
        let mut p = quad(Color32::RED, 0.0, 0.0, 10.0, 10.0);
        p.clip_rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(5.0, 10.0));
        r.draw(&[p], 1.0);
        let red = r.pixels.iter().filter(|&&p| p == 0xFF00_00FF).count();
        assert_eq!(red, 50);
        let _ = Vertex::default();
    }
}
