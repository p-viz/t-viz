fn main() {
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();

    let src = std::path::Path::new(&manifest_dir).join("presets");
    let dest = std::path::Path::new(&out_dir)
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .unwrap()
        .join("presets");

    if !src.exists() {
        println!("cargo:warning=presets/ directory not found, skipping copy");
        return;
    }

    std::fs::create_dir_all(&dest).unwrap();
    copy_dir_all(&src, &dest).unwrap();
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
