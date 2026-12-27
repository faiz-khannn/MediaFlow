//! Draws the app icon (white play mark on a blue-violet tile) and embeds it in the program.
use std::{env, fs, path::PathBuf};

fn image(n: u32) -> Vec<u8> {
    let mut b = Vec::new();
    // Bitmap header: height is doubled because icons carry a mask after the pixels.
    for v in [40, n, n * 2] { b.extend(v.to_le_bytes()); }
    b.extend([1, 0, 32, 0]);
    b.extend([0; 24]);
    for y in (0..n).rev() {
        for x in 0..n {
            let (u, v) = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
            let (dx, dy) = (((u - 0.5).abs() - 0.28).max(0.0), ((v - 0.5).abs() - 0.28).max(0.0));
            let play = u > 0.36 && (v - 0.5).abs() < (0.74 - u) * 0.62;
            b.extend(if dx * dx + dy * dy > 0.22 * 0.22 { [0, 0, 0, 0] }
                else if play { [255, 255, 255, 255] }
                else { [242, 101, 88, 255] }); // blue, green, red, alpha
        }
    }
    b.extend(vec![0; (((n + 31) / 32) * 4 * n) as usize]);
    b
}

fn icon() -> Vec<u8> {
    let sizes = [16u32, 24, 32, 48, 64, 256];
    let images: Vec<Vec<u8>> = sizes.iter().map(|&n| image(n)).collect();
    let mut out = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (n, data) in sizes.iter().zip(&images) {
        out.extend([*n as u8, *n as u8, 0, 0, 1, 0, 32, 0]); // 256 is written as 0
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += data.len() as u32;
    }
    out.extend(images.concat());
    out
}

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    // The installer script reads this same file.
    let file = root.join("../installer/mediaflow.ico");
    fs::write(&file, icon()).expect("cannot write the icon");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new().set_icon(file.to_str().unwrap()).compile().expect("cannot embed the icon");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
