//! Article pictures: PNG, JPEG, WebP and GIF (first frame) to RGBA8, shrunk
//! for the screen. Anything else (SVG, AVIF…) is not shown.

use std::io::Cursor;

/// The longest side kept (enough for the article column on a large screen).
pub const MAX_SIDE: usize = 1400;

pub struct Picture {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

fn png(data: &[u8]) -> Option<Picture> {
    let mut dec = png::Decoder::new(data);
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let src = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => src.to_vec(),
        png::ColorType::Rgb => src.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::Grayscale => src.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => src.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some(Picture { w: info.width as usize, h: info.height as usize, rgba })
}

fn jpeg(data: &[u8]) -> Option<Picture> {
    let mut dec = jpeg_decoder::Decoder::new(data);
    let px = dec.decode().ok()?;
    let info = dec.info()?;
    let rgba = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => px.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        jpeg_decoder::PixelFormat::L8 => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        jpeg_decoder::PixelFormat::L16 => px.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], 255]).collect(),
        jpeg_decoder::PixelFormat::CMYK32 => px
            .chunks_exact(4)
            .flat_map(|p| {
                let k = p[3] as u32;
                let f = |c: u8| (c as u32 * k / 255) as u8;
                [f(p[0]), f(p[1]), f(p[2]), 255]
            })
            .collect(),
    };
    Some(Picture { w: info.width as usize, h: info.height as usize, rgba })
}

fn webp(data: &[u8]) -> Option<Picture> {
    let mut dec = image_webp::WebPDecoder::new(Cursor::new(data)).ok()?;
    let (w, h) = dec.dimensions();
    let (w, h) = (w as usize, h as usize);
    if w * h > 40_000_000 {
        return None;
    }
    let mut buf = vec![0; dec.output_buffer_size()?];
    dec.read_image(&mut buf).ok()?;
    let rgba = if dec.has_alpha() { buf } else { buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect() };
    Some(Picture { w, h, rgba })
}

fn gif(data: &[u8]) -> Option<Picture> {
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut dec = opts.read_info(Cursor::new(data)).ok()?;
    let (w, h) = (dec.width() as usize, dec.height() as usize);
    if w * h > 40_000_000 {
        return None;
    }
    let frame = dec.read_next_frame().ok()??;
    // The first frame on the canvas (it may be smaller and offset).
    let mut rgba = vec![0u8; w * h * 4];
    let (fw, fh, fx, fy) = (frame.width as usize, frame.height as usize, frame.left as usize, frame.top as usize);
    for y in 0..fh.min(h.saturating_sub(fy)) {
        for x in 0..fw.min(w.saturating_sub(fx)) {
            let s = (y * fw + x) * 4;
            let d = ((y + fy) * w + x + fx) * 4;
            rgba[d..d + 4].copy_from_slice(&frame.buffer[s..s + 4]);
        }
    }
    Some(Picture { w, h, rgba })
}

/// Decodes a picture by its first bytes.
pub fn decode(data: &[u8]) -> Option<Picture> {
    let p = if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        png(data)
    } else if data.starts_with(&[0xFF, 0xD8]) {
        jpeg(data)
    } else if data.len() > 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        webp(data)
    } else if data.starts_with(b"GIF8") {
        gif(data)
    } else {
        None
    }?;
    (p.w > 0 && p.h > 0 && p.rgba.len() == p.w * p.h * 4).then(|| shrink(p, MAX_SIDE))
}

/// Shrinks a picture (box filter) so its longer side is at most `max`.
pub fn shrink(p: Picture, max: usize) -> Picture {
    let Picture { w, h, rgba } = p;
    let f = w.max(h).div_ceil(max).max(1);
    if f == 1 {
        return Picture { w, h, rgba };
    }
    let (nw, nh) = ((w / f).max(1), (h / f).max(1));
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for dy in 0..f {
                for dx in 0..f {
                    let (sx, sy) = (x * f + dx, y * f + dy);
                    if sx >= w || sy >= h {
                        continue;
                    }
                    let i = (sy * w + sx) * 4;
                    for c in 0..4 {
                        acc[c] += rgba[i + c] as u32;
                    }
                    n += 1;
                }
            }
            let o = (y * nw + x) * 4;
            for c in 0..4 {
                out[o + c] = (acc[c] / n.max(1)) as u8;
            }
        }
    }
    Picture { w: nw, h: nh, rgba: out }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&vec![200u8; (w * h * 3) as usize]).unwrap();
        out
    }

    #[test]
    fn formats_and_shrinking() {
        let p = decode(&png_bytes(3000, 1000)).unwrap();
        assert!(p.w <= MAX_SIDE && p.h * 3 <= p.w + 3 && p.rgba[3] == 255);
        // A small GIF and a small lossless WebP, made by the crates' own encoders.
        let mut gif_bytes = Vec::new();
        {
            let mut enc = gif::Encoder::new(&mut gif_bytes, 2, 2, &[255, 0, 0, 0, 0, 255]).unwrap();
            let frame = gif::Frame { width: 2, height: 2, buffer: std::borrow::Cow::Borrowed(&[0, 1, 1, 0]), ..gif::Frame::default() };
            enc.write_frame(&frame).unwrap();
        }
        let g = decode(&gif_bytes).unwrap();
        assert_eq!((g.w, g.h, &g.rgba[..4], &g.rgba[4..8]), (2, 2, &[255u8, 0, 0, 255][..], &[0u8, 0, 255, 255][..]));
        let mut webp_bytes = Vec::new();
        image_webp::WebPEncoder::new(&mut webp_bytes).encode(&[10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120], 2, 2, image_webp::ColorType::Rgb8).unwrap();
        let w = decode(&webp_bytes).unwrap();
        assert_eq!((w.w, w.h, &w.rgba[..4]), (2, 2, &[10u8, 20, 30, 255][..]));
        assert!(decode(b"<svg/>").is_none() && decode(&png_bytes(4, 4)[..20]).is_none());
    }
}
