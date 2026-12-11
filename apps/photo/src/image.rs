//! Filters and geometry (crop, resize) for the Fotó. The image type, the
//! codecs, EXIF orientation and rotations live in the shared `fluxos-media`
//! crate and are re-exported here.

pub use fluxos_media::{apply_orientation, decode, dimensions, downscale, encode_jpeg, encode_png, exif_orientation, flip_h, flip_v, rotate_180, rotate_ccw, rotate_cw, Image};

// --- Filters ----------------------------------------------------------------

fn map_rgb(img: &mut Image, f: impl Fn(u8) -> u8) {
    let lut: Vec<u8> = (0..=255u8).map(&f).collect();
    for p in img.px.chunks_exact_mut(4) {
        p[0] = lut[p[0] as usize];
        p[1] = lut[p[1] as usize];
        p[2] = lut[p[2] as usize];
    }
}

pub fn grayscale(img: &mut Image) {
    for p in img.px.chunks_exact_mut(4) {
        // Rec. 601 luma, integer math.
        let y = ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114 + 500) / 1000) as u8;
        p[0] = y;
        p[1] = y;
        p[2] = y;
    }
}

pub fn brightness(img: &mut Image, delta: i32) {
    map_rgb(img, |v| (v as i32 + delta).clamp(0, 255) as u8);
}

pub fn contrast(img: &mut Image, factor: f32) {
    map_rgb(img, |v| ((v as f32 - 128.0) * factor + 128.0).round().clamp(0.0, 255.0) as u8);
}

pub fn invert(img: &mut Image) {
    map_rgb(img, |v| 255 - v);
}

/// Brightness (−100…100, added to each channel ×1.28) and contrast
/// (−100…100, as a factor around mid-grey) in one pass, into a new image.
pub fn adjusted(img: &Image, brightness: i32, contrast: i32) -> Image {
    let b = brightness as f32 * 1.28;
    let c = ((contrast as f32 + 100.0) / 100.0).powi(2);
    let lut: Vec<u8> = (0..=255u8).map(|v| (((v as f32 + b) - 128.0) * c + 128.0).round().clamp(0.0, 255.0) as u8).collect();
    let mut out = img.clone();
    for p in out.px.chunks_exact_mut(4) {
        p[0] = lut[p[0] as usize];
        p[1] = lut[p[1] as usize];
        p[2] = lut[p[2] as usize];
    }
    out
}

/// The part of the image inside the rectangle (clamped to the image).
pub fn crop(img: &Image, x: u32, y: u32, w: u32, h: u32) -> Image {
    let x = x.min(img.w.saturating_sub(1));
    let y = y.min(img.h.saturating_sub(1));
    let w = w.clamp(1, img.w - x);
    let h = h.clamp(1, img.h - y);
    let mut out = Image::new(w, h);
    let row = (w * 4) as usize;
    for r in 0..h {
        let s = (((y + r) * img.w + x) * 4) as usize;
        let d = (r * w * 4) as usize;
        out.px[d..d + row].copy_from_slice(&img.px[s..s + row]);
    }
    out
}

/// Resampling weights for one axis: for each output index, (first source index, weights).
/// Shrinking averages the covered source area; enlarging interpolates linearly.
fn axis_weights(src: u32, dst: u32) -> Vec<(usize, Vec<f32>)> {
    let scale = src as f32 / dst as f32;
    (0..dst)
        .map(|o| {
            if scale > 1.0 {
                let (a, b) = (o as f32 * scale, (o as f32 + 1.0) * scale);
                let first = a.floor() as usize;
                let last = (b.ceil() as usize).min(src as usize);
                let w: Vec<f32> = (first..last).map(|i| ((i as f32 + 1.0).min(b) - (i as f32).max(a)) / scale).collect();
                (first, w)
            } else {
                let c = ((o as f32 + 0.5) * scale - 0.5).clamp(0.0, (src - 1) as f32);
                let first = c.floor() as usize;
                let t = c - first as f32;
                if first + 1 < src as usize {
                    (first, vec![1.0 - t, t])
                } else {
                    (first, vec![1.0])
                }
            }
        })
        .collect()
}

/// Resizes to exactly `w` × `h` (separable; colours weighted by alpha).
pub fn resize(img: &Image, w: u32, h: u32) -> Image {
    let (w, h) = (w.max(1), h.max(1));
    if (w, h) == (img.w, img.h) {
        return img.clone();
    }
    // Horizontal pass into tmp (w × img.h, premultiplied floats), then vertical.
    // Rows are premultiplied one at a time to keep memory near the output size.
    let hw = axis_weights(img.w, w);
    let mut tmp = vec![[0f32; 4]; (w * img.h) as usize];
    let mut row = vec![[0f32; 4]; img.w as usize];
    for y in 0..img.h as usize {
        let src = &img.px[y * img.w as usize * 4..(y + 1) * img.w as usize * 4];
        for (r, p) in row.iter_mut().zip(src.chunks_exact(4)) {
            let a = p[3] as f32 / 255.0;
            *r = [p[0] as f32 * a, p[1] as f32 * a, p[2] as f32 * a, p[3] as f32];
        }
        for (ox, (first, ws)) in hw.iter().enumerate() {
            let mut acc = [0f32; 4];
            for (k, wt) in ws.iter().enumerate() {
                let p = row[first + k];
                for (a, v) in acc.iter_mut().zip(p) {
                    *a += v * wt;
                }
            }
            tmp[y * w as usize + ox] = acc;
        }
    }
    let vw = axis_weights(img.h, h);
    let mut out = Image::new(w, h);
    for (oy, (first, ws)) in vw.iter().enumerate() {
        for x in 0..w as usize {
            let mut acc = [0f32; 4];
            for (k, wt) in ws.iter().enumerate() {
                let p = tmp[(first + k) * w as usize + x];
                for (a, v) in acc.iter_mut().zip(p) {
                    *a += v * wt;
                }
            }
            let d = (oy * w as usize + x) * 4;
            let alpha = acc[3].clamp(0.0, 255.0);
            let un = if alpha > 0.0 { 255.0 / alpha } else { 0.0 };
            for (o, a) in out.px[d..d + 3].iter_mut().zip(acc) {
                *o = (a * un).round().clamp(0.0, 255.0) as u8;
            }
            out.px[d + 3] = alpha.round() as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Image {
        // 2x1: red, blue
        Image { w: 2, h: 1, px: vec![255, 0, 0, 255, 0, 0, 255, 255] }
    }

    #[test]
    fn png_roundtrip() {
        let img = sample();
        let bytes = encode_png(&img).unwrap();
        assert_eq!(decode(&bytes).unwrap(), img);
    }

    #[test]
    fn rejects_unknown() {
        assert!(decode(b"GIF89a").is_err());
    }

    #[test]
    fn filters() {
        let mut g = sample();
        grayscale(&mut g);
        assert_eq!(&g.px[0..3], &[76, 76, 76]);
        let mut i = sample();
        invert(&mut i);
        assert_eq!(&i.px[0..4], &[0, 255, 255, 255]); // alpha untouched
        let mut b = sample();
        brightness(&mut b, 50);
        assert_eq!(&b.px[0..3], &[255, 50, 50]);
        let mut c = sample();
        contrast(&mut c, 0.0);
        assert_eq!(&c.px[0..3], &[128, 128, 128]);
    }

    #[test]
    fn geometry() {
        let r = rotate_cw(&sample()); // 1x2: red on top, blue below
        assert_eq!((r.w, r.h), (1, 2));
        assert_eq!(&r.px[0..3], &[255, 0, 0]);
        assert_eq!(&r.px[4..7], &[0, 0, 255]);
        let mut f = sample();
        flip_h(&mut f);
        assert_eq!(&f.px[0..3], &[0, 0, 255]);
        // Four rotations = identity.
        let mut x = Image { w: 3, h: 2, px: (0..24).collect() };
        let orig = x.clone();
        for _ in 0..4 {
            x = rotate_cw(&x);
        }
        assert_eq!(x, orig);
    }

    /// 3×2 with a distinct value per pixel in the red channel.
    fn numbered() -> Image {
        let mut i = Image::new(3, 2);
        for k in 0..6 {
            i.px[k * 4] = k as u8;
            i.px[k * 4 + 3] = 255;
        }
        i
    }

    fn reds(i: &Image) -> Vec<u8> {
        i.px.chunks_exact(4).map(|p| p[0]).collect()
    }

    #[test]
    fn more_geometry() {
        // 0 1 2      rotate_ccw: 2 5     rotate_180: 5 4 3     flip_v: 3 4 5
        // 3 4 5                  1 4                 2 1 0             0 1 2
        //                        0 3
        assert_eq!(reds(&rotate_ccw(&numbered())), vec![2, 5, 1, 4, 0, 3]);
        assert_eq!(reds(&rotate_180(&numbered())), vec![5, 4, 3, 2, 1, 0]);
        let mut v = numbered();
        flip_v(&mut v);
        assert_eq!(reds(&v), vec![3, 4, 5, 0, 1, 2]);
        assert_eq!(rotate_ccw(&rotate_cw(&numbered())), numbered());
        let c = crop(&numbered(), 1, 0, 2, 2);
        assert_eq!((c.w, c.h, reds(&c)), (2, 2, vec![1, 2, 4, 5]));
        let clamped = crop(&numbered(), 2, 1, 10, 10);
        assert_eq!((clamped.w, clamped.h, reds(&clamped)), (1, 1, vec![5]));
    }

    #[test]
    fn orientations_turn_upright() {
        // Stored pixels for each orientation, made from the upright image the
        // way a camera would store it; applying the tag must give upright back.
        let up = numbered();
        let stored = |o: u16| -> Image {
            let mut i = up.clone();
            match o {
                2 => flip_h(&mut i),
                3 => i = rotate_180(&i),
                4 => flip_v(&mut i),
                5 => { flip_h(&mut i); i = rotate_ccw(&i) }
                6 => i = rotate_ccw(&i),
                7 => { flip_h(&mut i); i = rotate_cw(&i) }
                8 => i = rotate_cw(&i),
                _ => {}
            }
            i
        };
        for o in 1..=8 {
            assert_eq!(apply_orientation(stored(o), o), up, "orientation {o}");
        }
    }

    /// A minimal JPEG prefix: SOI + APP1 Exif with one IFD0 entry.
    fn exif_jpeg(orientation: u16, little: bool) -> Vec<u8> {
        let mut t = Vec::new();
        let w16 = |t: &mut Vec<u8>, v: u16| t.extend(if little { v.to_le_bytes() } else { v.to_be_bytes() });
        let w32 = |t: &mut Vec<u8>, v: u32| t.extend(if little { v.to_le_bytes() } else { v.to_be_bytes() });
        t.extend(if little { b"II" } else { b"MM" });
        w16(&mut t, 42);
        w32(&mut t, 8);
        w16(&mut t, 1); // one entry
        w16(&mut t, 0x0112);
        w16(&mut t, 3); // SHORT
        w32(&mut t, 1);
        w16(&mut t, orientation);
        w16(&mut t, 0);
        w32(&mut t, 0); // no next IFD
        let mut seg = b"Exif\0\0".to_vec();
        seg.extend(t);
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0]; // an APP0 first
        j.extend([0xFF, 0xE1]);
        j.extend(((seg.len() + 2) as u16).to_be_bytes());
        j.extend(seg);
        j.extend([0xFF, 0xDA, 0, 2]);
        j
    }

    #[test]
    fn reads_exif_orientation() {
        assert_eq!(exif_orientation(&exif_jpeg(6, true)), 6);
        assert_eq!(exif_orientation(&exif_jpeg(8, false)), 8);
        assert_eq!(exif_orientation(&exif_jpeg(42, true)), 1, "invalid value → as stored");
        assert_eq!(exif_orientation(&[0xFF, 0xD8, 0xFF, 0xDA, 0, 2]), 1, "no EXIF");
        assert_eq!(exif_orientation(&exif_jpeg(6, true)[..20]), 1, "truncated");
        assert_eq!(exif_orientation(b"\x89PNG"), 1);
    }

    #[test]
    fn adjust_and_jpeg() {
        let g = Image { w: 1, h: 1, px: vec![100, 128, 200, 255] };
        assert_eq!(adjusted(&g, 0, 0), g, "neutral sliders change nothing");
        assert_eq!(&adjusted(&g, 100, 0).px[0..3], &[228, 255, 255]);
        assert_eq!(&adjusted(&g, 0, -100).px[0..3], &[128, 128, 128]);
        // Flat grey survives JPEG almost exactly; transparent turns white.
        let mut img = Image::new(16, 16);
        for p in img.px.chunks_exact_mut(4) {
            p.copy_from_slice(&[90, 90, 90, 255]);
        }
        img.px[3] = 0;
        let back = decode(&encode_jpeg(&img, 90).unwrap()).unwrap();
        assert_eq!((back.w, back.h), (16, 16));
        assert!(back.px[0] > 200, "transparent pixel on white: {}", back.px[0]);
        let mid = ((8 * 16 + 8) * 4) as usize;
        assert!((back.px[mid] as i32 - 90).abs() <= 3, "grey kept: {}", back.px[mid]);
    }

    #[test]
    fn resize_shrinks_by_area_and_enlarges_smoothly() {
        // 4×1: black, black, white, white → 2×1 averages pairs exactly.
        let mut img = Image::new(4, 1);
        for (k, p) in img.px.chunks_exact_mut(4).enumerate() {
            let v = if k < 2 { 0 } else { 255 };
            p.copy_from_slice(&[v, v, v, 255]);
        }
        assert_eq!(reds(&resize(&img, 2, 1)), vec![0, 255]);
        // 3 → 2 covers 1.5 pixels each: the middle one is split evenly.
        let three = Image { w: 3, h: 1, px: vec![0, 0, 0, 255, 120, 0, 0, 255, 240, 0, 0, 255] };
        assert_eq!(reds(&resize(&three, 2, 1)), vec![40, 200]);
        // Enlarging keeps the ends and interpolates between them.
        let two = Image { w: 2, h: 1, px: vec![0, 0, 0, 255, 200, 0, 0, 255] };
        let big = resize(&two, 4, 1);
        assert_eq!(reds(&big), vec![0, 50, 150, 200]);
        assert_eq!((resize(&numbered(), 7, 5).w, resize(&numbered(), 7, 5).h), (7, 5));
        // A transparent pixel does not darken its neighbour.
        let edge = Image { w: 2, h: 1, px: vec![255, 255, 255, 255, 0, 0, 0, 0] };
        let one = resize(&edge, 1, 1);
        assert_eq!((one.px[0], one.px[3]), (255, 128));
    }

    #[test]
    fn downscale_box() {
        let img = Image { w: 4, h: 2, px: [[0u8, 0, 0, 255], [200, 200, 200, 255]].repeat(4).concat() };
        let d = downscale(&img, 2);
        assert_eq!((d.w, d.h), (2, 1));
        assert_eq!(d.px[0], 100);
    }
}
