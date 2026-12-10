//! Embeds the icon and version information into the Windows executable.
//!
//! The icon is rendered from the same code the program uses at run time
//! (`src/icon.rs`), so the repository holds no binary image files.

#[path = "src/icon.rs"]
#[allow(dead_code)]
mod icon;

use std::{env, fs, io, path::Path};

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=src/icon.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }

    let out_dir = env::var("OUT_DIR").map_err(io::Error::other)?;
    let ico = Path::new(&out_dir).join("app.ico");
    fs::write(&ico, ico_file(&[16, 24, 32, 48, 64]))?;

    let mut res = winresource::WindowsResource::new();
    res.set_icon(&ico.to_string_lossy())
        .set("ProductName", "O'zbek Keyboard Helper")
        .set("FileDescription", "O'zbek Keyboard Helper")
        .set("LegalCopyright", "MIT License");
    res.compile()
}

/// Encodes square RGBA images as an `.ico` file with 32-bit DIB entries.
fn ico_file(sizes: &[usize]) -> Vec<u8> {
    let images: Vec<(usize, Vec<u8>)> = sizes.iter().map(|&s| (s, dib(s))).collect();

    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]); // reserved, type = icon
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());

    let mut offset = 6 + 16 * images.len();
    for (size, data) in &images {
        out.push(*size as u8); // width (0 would mean 256)
        out.push(*size as u8); // height
        out.extend_from_slice(&[0, 0]); // palette, reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in images {
        out.extend_from_slice(&data);
    }
    out
}

/// One icon image: BITMAPINFOHEADER, bottom-up BGRA pixels, empty AND mask.
fn dib(size: usize) -> Vec<u8> {
    let rgba = icon::rgba(size, true);
    let mask_row = size.div_ceil(32) * 4;

    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes()); // header size
    out.extend_from_slice(&(size as i32).to_le_bytes()); // width
    out.extend_from_slice(&(2 * size as i32).to_le_bytes()); // height: colour + mask
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
    out.extend_from_slice(&[0; 24]); // compression, sizes, resolution, colours

    for row in rgba.chunks_exact(size * 4).rev() {
        for [r, g, b, a] in row.as_chunks::<4>().0 {
            out.extend_from_slice(&[*b, *g, *r, *a]);
        }
    }
    out.extend(std::iter::repeat_n(0u8, mask_row * size));
    out
}
