//! Renders assets/icon/codix.svg to:
//!   codix.png   256 px window icon (embedded in the binary) and Linux AppImage icon
//!   codix.ico   Windows executable and installer (16 to 256 px)
//!   codix.icns  macOS app bundle (drawn smaller, on Apple's 824/1024 icon grid)
//!   packaging/windows/wizard-*.bmp  installer images (side panel and header), per DPI

use resvg::{tiny_skia, usvg};
use std::path::Path;

const ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

fn tree(svg: &str) -> usvg::Tree {
    usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default()).expect("valid SVG")
}

fn pixmap(tree: &usvg::Tree, w: u32, h: u32) -> tiny_skia::Pixmap {
    let mut pixmap = tiny_skia::Pixmap::new(w, h).expect("non-zero size");
    let (sx, sy) = (w as f32 / tree.size().width(), h as f32 / tree.size().height());
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(sx, sy),
        &mut pixmap.as_mut(),
    );
    pixmap
}

fn render(tree: &usvg::Tree, size: u32) -> Vec<u8> {
    pixmap(tree, size, size).encode_png().expect("encode PNG")
}

/// An ICO file holding PNG images (supported since Windows Vista).
fn ico(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, data) in images {
        let dim = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in images {
        out.extend_from_slice(data);
    }
    out
}

/// An ICNS file holding PNG images, one per type.
fn icns(entries: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (kind, data) in entries {
        body.extend_from_slice(*kind);
        body.extend_from_slice(&(data.len() as u32 + 8).to_be_bytes());
        body.extend_from_slice(data);
    }
    let mut out = b"icns".to_vec();
    out.extend_from_slice(&(body.len() as u32 + 8).to_be_bytes());
    out.extend(body);
    out
}

/// A 24-bit bottom-up BMP (Inno Setup wizard images), flattened onto `bg`.
fn bmp(p: &tiny_skia::Pixmap, bg: [u8; 3]) -> Vec<u8> {
    let (w, h) = (p.width(), p.height());
    let row = (w * 3).div_ceil(4) * 4;
    let mut out = vec![0u8; 54 + (row * h) as usize];
    out[0..2].copy_from_slice(b"BM");
    let len = out.len() as u32;
    out[2..6].copy_from_slice(&len.to_le_bytes());
    out[10..14].copy_from_slice(&54u32.to_le_bytes());
    out[14..18].copy_from_slice(&40u32.to_le_bytes());
    out[18..22].copy_from_slice(&(w as i32).to_le_bytes());
    out[22..26].copy_from_slice(&(h as i32).to_le_bytes());
    out[26..28].copy_from_slice(&1u16.to_le_bytes());
    out[28..30].copy_from_slice(&24u16.to_le_bytes());
    out[34..38].copy_from_slice(&(row * h).to_le_bytes());
    for y in 0..h {
        for x in 0..w {
            let px = p.pixel(x, h - 1 - y).expect("in bounds");
            // Premultiplied: colour + background × (1 − alpha).
            let a = u32::from(px.alpha());
            let mix = |c: u8, b: u8| (u32::from(c) + u32::from(b) * (255 - a) / 255).min(255) as u8;
            let at = 54 + (y * row + x * 3) as usize;
            out[at] = mix(px.blue(), bg[2]);
            out[at + 1] = mix(px.green(), bg[1]);
            out[at + 2] = mix(px.red(), bg[0]);
        }
    }
    out
}

fn main() {
    let dir = Path::new("assets/icon");
    let svg = std::fs::read_to_string(dir.join("codix.svg")).expect("run from the repository root");
    let icon = tree(&svg);
    std::fs::write(dir.join("codix.png"), render(&icon, 256)).expect("write codix.png");
    let images: Vec<_> = ICO_SIZES.iter().map(|&s| (s, render(&icon, s))).collect();
    std::fs::write(dir.join("codix.ico"), ico(&images)).expect("write codix.ico");

    // macOS: the tile is 824 of 1024 px, centred (Apple's app icon template).
    let scale = 824.0 / 944.0;
    let offset = 512.0 - 512.0 * scale;
    let mac_svg = svg
        .replacen(
            "<rect x=\"40\"",
            &format!("<g transform=\"translate({offset} {offset}) scale({scale})\"><rect x=\"40\""),
            1,
        )
        .replace("</svg>", "</g></svg>");
    let mac = tree(&mac_svg);
    let types: [(&[u8; 4], u32); 10] = [
        (b"icp4", 16),
        (b"icp5", 32),
        (b"icp6", 64),
        (b"ic07", 128),
        (b"ic08", 256),
        (b"ic09", 512),
        (b"ic10", 1024),
        (b"ic11", 32),
        (b"ic12", 64),
        (b"ic13", 256),
    ];
    let entries: Vec<_> = types.iter().map(|(t, s)| (*t, render(&mac, *s))).collect();
    std::fs::write(dir.join("codix.icns"), icns(&entries)).expect("write codix.icns");

    // Installer: a dark side panel with the brackets, and the icon in the header.
    let motif_start = svg.find("<g fill").expect("motif");
    let motif = &svg[motif_start..svg.rfind("</svg>").expect("end")];
    let panel = tree(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="328" height="628" viewBox="0 0 328 628">
  <defs><linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
    <stop offset="0" stop-color="#1e1914"/><stop offset="0.62" stop-color="#322921"/>
    <stop offset="0.8" stop-color="#863b24"/><stop offset="0.92" stop-color="#b24e30"/>
    <stop offset="1" stop-color="#dcafa2"/></linearGradient></defs>
  <rect width="328" height="628" fill="url(#sky)"/>
  <g transform="translate(54 120) scale(0.215)">{motif}</g>
</svg>"##
    ));
    let win = Path::new("packaging/windows");
    std::fs::create_dir_all(win).expect("packaging/windows");
    for (scale, suffix) in [(1.0, "100"), (1.25, "125"), (1.5, "150"), (2.0, "200")] {
        let (w, h) = ((164.0 * scale) as u32, (314.0 * scale) as u32);
        let side = bmp(&pixmap(&panel, w, h), [0x1e, 0x19, 0x14]);
        std::fs::write(win.join(format!("wizard-{suffix}.bmp")), side).expect("write wizard");
        let s = (55.0 * scale) as u32;
        let small = bmp(&pixmap(&icon, s, s), [0xff, 0xff, 0xff]);
        std::fs::write(win.join(format!("wizard-small-{suffix}.bmp")), small).expect("write wizard");
    }
    println!("Wrote codix.png, codix.ico, codix.icns and the installer images");
}
