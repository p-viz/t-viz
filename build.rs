fn main() {
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR must be set by Cargo");
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set by Cargo");

    let src = std::path::Path::new(&manifest_dir).join("presets");
    let dest = std::path::Path::new(&out_dir)
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(|p| p.join("presets"))
        .unwrap_or_else(|| {
            // Fallback: construct from manifest_dir (resilient to Cargo directory structure changes)
            std::path::Path::new(&manifest_dir).parent()
                .map(|p| p.join("presets"))
                .unwrap_or_else(|| std::path::Path::new("presets").to_path_buf())
        });

    if !src.exists() {
        println!("cargo:warning=presets/ directory not found, skipping copy");
        return;
    }

    std::fs::create_dir_all(&dest).unwrap_or_else(|e| {
        panic!("Failed to create presets output directory {}: {}", dest.display(), e);
    });
    copy_dir_all(&src, &dest).unwrap_or_else(|e| {
        panic!("Failed to copy presets from {} to {}: {}", src.display(), dest.display(), e);
    });
    println!("cargo:rerun-if-changed=presets/");
}

fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let dest_path = dst.join(entry.file_name());

        if path.is_dir() {
            std::fs::create_dir_all(&dest_path)?;
            copy_dir_all(&path, &dest_path)?;
        } else {
            if let Some(ext) = path.extension() {
                if let Some(ext_str) = ext.to_str() {
                    match ext_str {
                        "wgsl" | "glsl" | "fs" | "milk" | "json" => {
                            std::fs::copy(&path, &dest_path)?;
                            println!("cargo:warning=copied preset: {}", path.file_name().unwrap().to_str().unwrap());
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    Ok(())
}
