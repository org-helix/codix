//! Renders assets/icon/codix.svg to codix.png (256 px) and codix.ico (16 to 256 px).

use resvg::{tiny_skia, usvg};
use std::path::Path;

const ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

fn render(tree: &usvg::Tree, size: u32) -> Vec<u8> {
    let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("non-zero size");
    let scale = size as f32 / tree.size().width();
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    pixmap.encode_png().expect("encode PNG")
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

fn main() {
    let dir = Path::new("assets/icon");
    let svg = std::fs::read(dir.join("codix.svg")).expect("run from the repository root");
    let tree = usvg::Tree::from_data(&svg, &usvg::Options::default()).expect("valid SVG");
    std::fs::write(dir.join("codix.png"), render(&tree, 256)).expect("write codix.png");
    let images: Vec<_> = ICO_SIZES.iter().map(|&s| (s, render(&tree, s))).collect();
    std::fs::write(dir.join("codix.ico"), ico(&images)).expect("write codix.ico");
    println!("Wrote assets/icon/codix.png and assets/icon/codix.ico");
}
