//! One-time offline downscaler for the embedded Shadertoy asset pack.
//!
//! t-viz renders to a terminal-sized target, so oversized source textures
//! waste binary size when embedded via `include_bytes!`. This mirrors the
//! MilkDrop texture pack treatment: every image under
//! `assets/shadertoy/{textures,cubemaps}` is resized in place so its longest
//! side is at most [`MAX_SIDE`] pixels. Volume `.bin` files are left alone.
//!
//! Usage (from the t-viz crate root):
//!
//! ```text
//! cargo run --example downscale_shadertoy_assets
//! ```
//!
//! The step is idempotent — images already within the limit are untouched —
//! so re-run it whenever new built-in Shadertoy textures are added to the
//! pack before rebuilding.

use image::GenericImageView;
use std::path::{Path, PathBuf};

const MAX_SIDE: u32 = 256;
const JPEG_QUALITY: u8 = 85;

fn main() {
    let roots = [
        Path::new("assets/shadertoy/textures"),
        Path::new("assets/shadertoy/cubemaps"),
    ];
    let mut files: Vec<PathBuf> = Vec::new();
    for root in roots {
        collect_images(root, &mut files);
    }
    files.sort();

    if files.is_empty() {
        eprintln!("no images found under assets/shadertoy — run from the t-viz crate root");
        std::process::exit(1);
    }

    let mut resized = 0usize;
    let mut kept = 0usize;
    let mut before_total = 0u64;
    let mut after_total = 0u64;

    for path in &files {
        let before_len = std::fs::metadata(path).map(|m| m.len()).unwrap_or_default();
        let img = match image::open(path) {
            Ok(img) => img,
            Err(e) => {
                eprintln!("skip {}: {e}", path.display());
                continue;
            }
        };
        let (w, h) = img.dimensions();
        let longest = w.max(h);
        if longest <= MAX_SIDE {
            kept += 1;
            after_total += before_len;
            before_total += before_len;
            continue;
        }
        let scale = MAX_SIDE as f32 / longest as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        let small = img.resize_exact(nw, nh, image::imageops::FilterType::Lanczos3);

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let out = if matches!(ext.as_str(), "jpg" | "jpeg") {
            let mut buf = Vec::new();
            let rgb = image::DynamicImage::ImageRgb8(small.to_rgb8());
            let mut cursor = std::io::Cursor::new(&mut buf);
            let mut encoder =
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, JPEG_QUALITY);
            encoder
                .encode_image(&rgb)
                .unwrap_or_else(|e| panic!("encode {}: {e}", path.display()));
            drop(encoder);
            drop(cursor);
            buf
        } else {
            let mut buf = Vec::new();
            small
                .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
                .unwrap_or_else(|e| panic!("encode {}: {e}", path.display()));
            buf
        };

        std::fs::write(path, &out).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
        resized += 1;
        before_total += before_len;
        after_total += out.len() as u64;
        println!(
            "{}: {}x{} -> {}x{} ({} -> {} bytes)",
            path.display(),
            w,
            h,
            nw,
            nh,
            human(before_len),
            human(out.len() as u64)
        );
    }

    println!(
        "\nresized {resized}, kept {kept}; pack size {} -> {}",
        human(before_total),
        human(after_total)
    );
}

fn human(n: u64) -> String {
    if n >= 1_048_576 {
        format!("{:.1} MiB", n as f64 / 1_048_576.0)
    } else {
        format!("{:.1} KiB", n as f64 / 1024.0)
    }
}

fn collect_images(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_images(&path, out);
        } else if path.is_file()
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png"))
        {
            out.push(path);
        }
    }
}
