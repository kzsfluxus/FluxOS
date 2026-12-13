//! PNG/JPEG decoding for book pictures and covers (to RGBA8), as in Files.

use fluxos_egui::t;

pub fn decode(data: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    if data.starts_with(&[0x89, b'P', b'N', b'G']) {
        let mut dec = png::Decoder::new(data);
        dec.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = dec.read_info().map_err(|e| e.to_string())?;
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
        let (w, h) = (info.width as usize, info.height as usize);
        let src = &buf[..info.buffer_size()];
        let rgba = match info.color_type {
            png::ColorType::Rgba => src.to_vec(),
            png::ColorType::Rgb => src.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
            png::ColorType::Grayscale => src.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            png::ColorType::GrayscaleAlpha => src.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
            png::ColorType::Indexed => return Err(t("palettás PNG").into()),
        };
        Ok((w, h, rgba))
    } else if data.starts_with(&[0xFF, 0xD8]) {
        let mut dec = jpeg_decoder::Decoder::new(data);
        let px = dec.decode().map_err(|e| e.to_string())?;
        let info = dec.info().ok_or(t("hiányzó JPEG fejléc"))?;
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
        Ok((info.width as usize, info.height as usize, rgba))
    } else {
        Err(t("ismeretlen képformátum").into())
    }
}

/// Shrinks a picture (box filter) so its longer side is at most `max`.
pub fn shrink(w: usize, h: usize, rgba: Vec<u8>, max: usize) -> (usize, usize, Vec<u8>) {
    let f = w.max(h).div_ceil(max).max(1);
    if f == 1 {
        return (w, h, rgba);
    }
    let (nw, nh) = (w / f, h / f);
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            let mut acc = [0u32; 4];
            for dy in 0..f {
                for dx in 0..f {
                    let i = ((y * f + dy) * w + x * f + dx) * 4;
                    for c in 0..4 {
                        acc[c] += rgba[i + c] as u32;
                    }
                }
            }
            let o = (y * nw + x) * 4;
            for c in 0..4 {
                out[o + c] = (acc[c] / (f * f) as u32) as u8;
            }
        }
    }
    (nw, nh, out)
}

/// PNG bytes of an RGBA picture (for the cover thumbnails kept in the app's data).
pub fn encode_png(w: usize, h: usize, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    if let Ok(mut wr) = e.write_header() {
        let _ = wr.write_image_data(rgba);
    }
    out
}
