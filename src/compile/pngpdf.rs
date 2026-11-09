//! Convierte un PNG en un PDF de una página con la misma imagen.
//!
//! Por qué: al generar el PDF final, `xdvipdfmx` descomprime cada PNG y lo vuelve
//! a comprimir en cada compilación (con una foto de 2 MB son ~2,5 s). Un PDF, en
//! cambio, lo copia tal cual. Tinta convierte cada PNG una sola vez (en la copia
//! aislada, nunca en el proyecto) y le dice a LaTeX que cargue los `.png` como PDF.
//!
//! - PNG sin transparencia (gris, color o paleta): los datos comprimidos del PNG se
//!   copian sin tocar (`FlateDecode` con el predictor PNG). Es casi instantáneo.
//! - PNG con canal alfa: se descomprime una vez y se separa en imagen + máscara
//!   (`SMask`), como hace `xdvipdfmx`.
//! - Perfil de color (`iCCP`): se conserva como `ICCBased`.
//! - Casos raros (entrelazado, `tRNS`, PNG mal formado): devuelve `None` y la
//!   compilación usa el camino normal.

use std::io::{Read, Write};

struct Png<'a> {
    w: u32,
    h: u32,
    depth: u8,
    color: u8,
    plte: Option<&'a [u8]>,
    iccp: Option<&'a [u8]>,
    dpi: (f64, f64),
    idat: Vec<u8>,
}

fn parse(d: &[u8]) -> Option<Png<'_>> {
    if d.len() < 33 || &d[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut pos = 8;
    let mut png = Png { w: 0, h: 0, depth: 0, color: 0, plte: None, iccp: None, dpi: (72.0, 72.0), idat: Vec::new() };
    let mut seen_ihdr = false;
    while pos + 12 <= d.len() {
        let len = u32::from_be_bytes(d[pos..pos + 4].try_into().ok()?) as usize;
        let typ = &d[pos + 4..pos + 8];
        let body = d.get(pos + 8..pos + 8 + len)?;
        match typ {
            b"IHDR" => {
                if len != 13 {
                    return None;
                }
                png.w = u32::from_be_bytes(body[0..4].try_into().ok()?);
                png.h = u32::from_be_bytes(body[4..8].try_into().ok()?);
                png.depth = body[8];
                png.color = body[9];
                // compresión 0, filtro 0, sin entrelazado
                if body[10] != 0 || body[11] != 0 || body[12] != 0 {
                    return None;
                }
                seen_ihdr = true;
            }
            b"PLTE" => png.plte = Some(body),
            b"tRNS" => return None,
            b"iCCP" => {
                // nombre\0 método(0) datos-zlib
                let z = body.iter().position(|&b| b == 0)?;
                if body.get(z + 1) != Some(&0) {
                    return None;
                }
                png.iccp = Some(&body[z + 2..]);
            }
            b"pHYs" if len == 9 && body[8] == 1 => {
                let x = u32::from_be_bytes(body[0..4].try_into().ok()?) as f64 * 0.0254;
                let y = u32::from_be_bytes(body[4..8].try_into().ok()?) as f64 * 0.0254;
                if x > 1.0 && y > 1.0 {
                    png.dpi = (x, y);
                }
            }
            b"IDAT" => png.idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        pos += 12 + len;
    }
    let ok_depth = match png.color {
        0 => matches!(png.depth, 1 | 2 | 4 | 8 | 16),
        3 => matches!(png.depth, 1 | 2 | 4 | 8) && png.plte.is_some(),
        2 | 4 | 6 => matches!(png.depth, 8 | 16),
        _ => false,
    };
    (seen_ihdr && ok_depth && png.w > 0 && png.h > 0 && !png.idat.is_empty()).then_some(png)
}

/// Deshace los filtros PNG (no entrelazado). `bpp` = bytes por píxel (mín. 1).
fn unfilter(raw: &[u8], h: usize, stride: usize, bpp: usize) -> Option<Vec<u8>> {
    if raw.len() < h * (stride + 1) {
        return None;
    }
    let mut out = vec![0u8; h * stride];
    for y in 0..h {
        let f = raw[y * (stride + 1)];
        let src = &raw[y * (stride + 1) + 1..(y + 1) * (stride + 1)];
        let (prev, cur) = out.split_at_mut(y * stride);
        let prev = if y > 0 { &prev[(y - 1) * stride..] } else { &[][..] };
        let cur = &mut cur[..stride];
        for x in 0..stride {
            let a = if x >= bpp { cur[x - bpp] as i16 } else { 0 };
            let b = if y > 0 { prev[x] as i16 } else { 0 };
            let c = if x >= bpp && y > 0 { prev[x - bpp] as i16 } else { 0 };
            let pred = match f {
                0 => 0,
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                4 => {
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                }
                _ => return None,
            };
            cur[x] = src[x].wrapping_add(pred as u8);
        }
    }
    Some(out)
}

fn deflate(data: &[u8]) -> Option<Vec<u8>> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    e.write_all(data).ok()?;
    e.finish().ok()
}

/// PDF mínimo con objetos numerados a partir de 1.
fn write_pdf(objs: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.5\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offs = Vec::with_capacity(objs.len());
    for (i, o) in objs.iter().enumerate() {
        offs.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offs {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes(),
    );
    out
}

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut v = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    v.extend_from_slice(data);
    v.extend_from_slice(b"\nendstream");
    v
}

pub fn png_to_pdf(data: &[u8]) -> Option<Vec<u8>> {
    let png = parse(data)?;
    let (w, h, depth) = (png.w as usize, png.h as usize, png.depth as usize);
    let colors = match png.color { 0 | 3 | 4 => 1, _ => 3 };
    let (pw, ph) = (png.w as f64 * 72.0 / png.dpi.0, png.h as f64 * 72.0 / png.dpi.1);

    // Objetos: 1 catálogo, 2 páginas, 3 página, 4 contenido, 5 imagen, [6 máscara], [n perfil ICC]
    let mut objs: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.4} {ph:.4}] /Resources << /XObject << /Im0 5 0 R >> >> /Contents 4 0 R >>").into_bytes(),
    ];
    let content = format!("q {pw:.4} 0 0 {ph:.4} 0 0 cm /Im0 Do Q");
    objs.push(stream("", content.as_bytes()));

    let has_alpha = matches!(png.color, 4 | 6);
    let icc_obj = if has_alpha { 7 } else { 6 };
    let device = if colors == 1 { "/DeviceGray" } else { "/DeviceRGB" };
    let base_cs = if png.iccp.is_some() { format!("{icc_obj} 0 R") } else { device.to_string() };
    let cs = match png.color {
        3 => {
            let plte = png.plte?;
            let n = plte.len() / 3;
            if n == 0 || n > 256 {
                return None;
            }
            let hex: String = plte[..n * 3].iter().map(|b| format!("{b:02x}")).collect();
            format!("[/Indexed {base_cs} {} <{hex}>]", n - 1)
        }
        _ => base_cs,
    };

    if !has_alpha {
        // Sin transparencia: los datos del PNG tal cual.
        let dict = format!(
            "/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace {cs} /BitsPerComponent {depth} \
             /Filter /FlateDecode /DecodeParms << /Predictor 15 /Colors {colors} /BitsPerComponent {depth} /Columns {w} >>"
        );
        objs.push(stream(&dict, &png.idat));
    } else {
        // Con alfa: separar color y transparencia (una sola vez; se guarda en caché).
        let bps = depth / 8; // bytes por muestra (8 o 16 bits)
        let px = (colors + 1) * bps;
        let mut raw = Vec::new();
        flate2::read::ZlibDecoder::new(&png.idat[..]).read_to_end(&mut raw).ok()?;
        let pix = unfilter(&raw, h, w * px, px)?;
        let mut color = Vec::with_capacity(w * h * colors * bps);
        let mut alpha = Vec::with_capacity(w * h * bps);
        for p in pix.chunks_exact(px) {
            color.extend_from_slice(&p[..colors * bps]);
            alpha.extend_from_slice(&p[colors * bps..]);
        }
        let dict = format!(
            "/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace {cs} /BitsPerComponent {depth} \
             /Filter /FlateDecode /SMask 6 0 R"
        );
        objs.push(stream(&dict, &deflate(&color)?));
        let mdict = format!(
            "/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceGray /BitsPerComponent {depth} /Filter /FlateDecode"
        );
        objs.push(stream(&mdict, &deflate(&alpha)?));
    }
    if let Some(icc) = png.iccp {
        // El perfil del PNG ya viene comprimido con zlib: se copia tal cual.
        objs.push(stream(&format!("/N {colors} /Alternate {device} /Filter /FlateDecode"), icc));
    }
    Some(write_pdf(&objs))
}
