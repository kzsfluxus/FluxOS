//! Shared image layer for FluxOS apps: an RGBA8 image type, PNG/JPEG
//! decoding and encoding, EXIF orientation, and the lossless geometry the
//! orientation needs (rotations, flips), plus a fast box downscale for previews.
//! Used by the Fotó and the Dokumentum.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>, // RGBA8, row-major
}

impl Image {
    pub fn new(w: u32, h: u32) -> Self {
        Image { w, h, px: vec![0; (w * h * 4) as usize] }
    }

    pub fn bytes(&self) -> usize {
        self.px.len()
    }
}

// --- Codecs -----------------------------------------------------------------

pub fn decode(data: &[u8]) -> Result<Image, String> {
    if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        decode_png(data)
    } else if data.starts_with(&[0xFF, 0xD8]) {
        decode_jpeg(data)
    } else {
        Err("Ismeretlen képformátum (PNG vagy JPEG kell)".into())
    }
}

fn decode_png(data: &[u8]) -> Result<Image, String> {
    let mut dec = png::Decoder::new(data);
    // Palette/low-bit → 8-bit, 16-bit → 8-bit.
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width, info.height);
    let n = (w * h) as usize;
    let mut img = Image::new(w, h);
    let src = &buf[..info.buffer_size()];
    use png::ColorType::*;
    match info.color_type {
        Rgba => img.px.copy_from_slice(&src[..n * 4]),
        Rgb => expand(&mut img.px, src, 3, |p| [p[0], p[1], p[2], 255]),
        Grayscale => expand(&mut img.px, src, 1, |p| [p[0], p[0], p[0], 255]),
        GrayscaleAlpha => expand(&mut img.px, src, 2, |p| [p[0], p[0], p[0], p[1]]),
        Indexed => return Err("Nem támogatott PNG palettás formátum".into()),
    }
    Ok(img)
}

fn decode_jpeg(data: &[u8]) -> Result<Image, String> {
    let mut dec = jpeg_decoder::Decoder::new(data);
    let pixels = dec.decode().map_err(|e| e.to_string())?;
    let info = dec.info().ok_or("Hiányzó JPEG fejléc")?;
    let mut img = Image::new(info.width as u32, info.height as u32);
    use jpeg_decoder::PixelFormat::*;
    match info.pixel_format {
        RGB24 => expand(&mut img.px, &pixels, 3, |p| [p[0], p[1], p[2], 255]),
        L8 => expand(&mut img.px, &pixels, 1, |p| [p[0], p[0], p[0], 255]),
        L16 => expand(&mut img.px, &pixels, 2, |p| [p[0], p[0], p[0], 255]),
        CMYK32 => expand(&mut img.px, &pixels, 4, |p| {
            // Adobe JPEGs store inverted CMYK.
            let k = p[3] as u32;
            let f = |c: u8| (c as u32 * k / 255) as u8;
            [f(p[0]), f(p[1]), f(p[2]), 255]
        }),
    }
    Ok(img)
}

fn expand(dst: &mut [u8], src: &[u8], stride: usize, f: impl Fn(&[u8]) -> [u8; 4]) {
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(stride)) {
        d.copy_from_slice(&f(s));
    }
}

pub fn encode_png(img: &Image) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.w, img.h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&img.px).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// JPEG at `quality` (1–100). JPEG has no alpha: transparent parts go on white.
pub fn encode_jpeg(img: &Image, quality: u8) -> Result<Vec<u8>, String> {
    if img.w > u16::MAX as u32 || img.h > u16::MAX as u32 {
        return Err("A kép túl nagy JPEG-hez (legfeljebb 65535 px)".into());
    }
    let rgb: Vec<u8> = img
        .px
        .chunks_exact(4)
        .flat_map(|p| {
            let a = p[3] as u32;
            let over_white = |c: u8| ((c as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
            [over_white(p[0]), over_white(p[1]), over_white(p[2])]
        })
        .collect();
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, quality.clamp(1, 100))
        .encode(&rgb, img.w as u16, img.h as u16, jpeg_encoder::ColorType::Rgb)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// Width and height from a PNG or JPEG header, without decoding the pixels.
pub fn dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        let w = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?);
        let h = u32::from_be_bytes(data.get(20..24)?.try_into().ok()?);
        return Some((w, h));
    }
    if !data.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut i = 2;
    while i + 9 < data.len() {
        if data[i] != 0xFF {
            return None;
        }
        let marker = data[i + 1];
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        // SOF0–SOF15 except DHT (C4), JPG (C8) and DAC (CC).
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let h = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
            let w = u16::from_be_bytes([data[i + 7], data[i + 8]]) as u32;
            return Some((w, h));
        }
        i += 2 + len;
    }
    None
}

// --- EXIF orientation -------------------------------------------------------

/// The EXIF orientation of a JPEG (1–8; 1 = as stored, also when there is none).
pub fn exif_orientation(data: &[u8]) -> u16 {
    exif_orientation_inner(data).filter(|o| (1..=8).contains(o)).unwrap_or(1)
}

fn exif_orientation_inner(data: &[u8]) -> Option<u16> {
    if !data.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    // Walk the JPEG segments up to the image data, looking for APP1 "Exif".
    let mut i = 2;
    while i + 4 <= data.len() {
        if data[i] != 0xFF {
            return None;
        }
        let marker = data[i + 1];
        if marker == 0xDA || marker == 0xD9 {
            return None; // start of scan / end: no EXIF before the image
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        let seg = data.get(i + 4..i + 2 + len)?;
        if marker == 0xE1 && seg.starts_with(b"Exif\0\0") {
            return tiff_orientation(&seg[6..]);
        }
        i += 2 + len;
    }
    None
}

fn tiff_orientation(t: &[u8]) -> Option<u16> {
    let le = match t.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16_at = |o: usize| t.get(o..o + 2).map(|b| if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) });
    let u32_at = |o: usize| {
        t.get(o..o + 4).map(|b| if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) })
    };
    if u16_at(2)? != 42 {
        return None;
    }
    let ifd = u32_at(4)? as usize;
    let n = u16_at(ifd)? as usize;
    for k in 0..n {
        let e = ifd + 2 + k * 12;
        if u16_at(e)? == 0x0112 {
            return u16_at(e + 8); // SHORT value, left-aligned in the value field
        }
    }
    None
}

/// Turns stored pixels upright according to the EXIF orientation.
pub fn apply_orientation(img: Image, orientation: u16) -> Image {
    match orientation {
        2 => {
            let mut i = img;
            flip_h(&mut i);
            i
        }
        3 => rotate_180(&img),
        4 => {
            let mut i = img;
            flip_v(&mut i);
            i
        }
        5 => {
            let mut i = rotate_cw(&img);
            flip_h(&mut i);
            i
        }
        6 => rotate_cw(&img),
        7 => {
            let mut i = rotate_ccw(&img);
            flip_h(&mut i);
            i
        }
        8 => rotate_ccw(&img),
        _ => img,
    }
}

// --- Lossless geometry --------------------------------------------------------

pub fn rotate_cw(img: &Image) -> Image {
    let mut out = Image::new(img.h, img.w);
    for y in 0..img.h {
        for x in 0..img.w {
            let s = ((y * img.w + x) * 4) as usize;
            let (nx, ny) = (img.h - 1 - y, x);
            let d = ((ny * out.w + nx) * 4) as usize;
            out.px[d..d + 4].copy_from_slice(&img.px[s..s + 4]);
        }
    }
    out
}

pub fn rotate_ccw(img: &Image) -> Image {
    let mut out = Image::new(img.h, img.w);
    for y in 0..img.h {
        for x in 0..img.w {
            let s = ((y * img.w + x) * 4) as usize;
            let (nx, ny) = (y, img.w - 1 - x);
            let d = ((ny * out.w + nx) * 4) as usize;
            out.px[d..d + 4].copy_from_slice(&img.px[s..s + 4]);
        }
    }
    out
}

pub fn rotate_180(img: &Image) -> Image {
    let mut out = img.clone();
    for (d, s) in out.px.chunks_exact_mut(4).zip(img.px.chunks_exact(4).rev()) {
        d.copy_from_slice(s);
    }
    out
}

pub fn flip_h(img: &mut Image) {
    let w = img.w as usize;
    for row in img.px.chunks_exact_mut(w * 4) {
        for x in 0..w / 2 {
            for k in 0..4 {
                row.swap(x * 4 + k, (w - 1 - x) * 4 + k);
            }
        }
    }
}

pub fn flip_v(img: &mut Image) {
    let row = img.w as usize * 4;
    let h = img.h as usize;
    for y in 0..h / 2 {
        let (top, bottom) = img.px.split_at_mut((h - 1 - y) * row);
        top[y * row..(y + 1) * row].swap_with_slice(&mut bottom[..row]);
    }
}

/// Box-filter downscale so the longer side is at most `max` (for on-screen preview).
pub fn downscale(img: &Image, max: u32) -> Image {
    let long = img.w.max(img.h);
    if long <= max {
        return img.clone();
    }
    let f = long.div_ceil(max); // integer box size
    let (w, h) = (img.w.div_ceil(f), img.h.div_ceil(f));
    let mut out = Image::new(w, h);
    for oy in 0..h {
        for ox in 0..w {
            let mut acc = [0u32; 4];
            let mut n = 0;
            for y in oy * f..((oy + 1) * f).min(img.h) {
                for x in ox * f..((ox + 1) * f).min(img.w) {
                    let s = ((y * img.w + x) * 4) as usize;
                    for k in 0..4 {
                        acc[k] += img.px[s + k] as u32;
                    }
                    n += 1;
                }
            }
            let d = ((oy * w + ox) * 4) as usize;
            for k in 0..4 {
                out.px[d + k] = (acc[k] / n) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codecs_dimensions_and_orientation() {
        let mut img = Image::new(3, 2);
        img.px[0..4].copy_from_slice(&[255, 0, 0, 255]);
        let png = encode_png(&img).unwrap();
        assert_eq!(dimensions(&png), Some((3, 2)));
        assert_eq!(decode(&png).unwrap(), img);
        let jpg = encode_jpeg(&img, 90).unwrap();
        assert_eq!(dimensions(&jpg), Some((3, 2)));
        assert_eq!((decode(&jpg).unwrap().w, decode(&jpg).unwrap().h), (3, 2));
        assert_eq!(exif_orientation(&jpg), 1);
        let up = apply_orientation(img.clone(), 6);
        assert_eq!((up.w, up.h), (2, 3));
        assert_eq!(&up.px[4..8], &[255, 0, 0, 255], "the top-left pixel moves to the top-right");
        assert!(decode(b"GIF89a").is_err());
        assert_eq!(dimensions(b"nope"), None);
        assert_eq!(downscale(&Image::new(400, 100), 100).w, 100);
    }
}
