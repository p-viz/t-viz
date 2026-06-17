# Zip Preset Loading Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use compose:subagent (recommended) or compose:execute to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `.zip` archive support for ShaderToy (`.json` inside zip) and ISF (`.fs` inside zip) preset loading, and remove `.glsl`/`.frag` support from ShaderToy format detection.

**Architecture:** A new `zip_loader` module provides zip extraction helpers. `read_shader_source()` and `discover_recursive_with_check()` are updated to detect `.zip` files and extract the relevant shader content before processing through the existing transpilation pipeline. `.glsl`/`.frag` extension support is removed from detection and discovery.

**Tech Stack:** Rust, `zip` crate (new dependency), existing wgpu/naga shader pipeline.

---

### Task 1: Add `zip` crate dependency

**Files:**
- Modify: `Cargo.toml`

- [ ] **Step 1: Add zip dependency**

Add to `[dependencies]` in `Cargo.toml`:
```toml
zip = "2"
```

- [ ] **Step 2: Verify dependency resolves**

Run: `cargo check 2>&1 | tail -5`
Expected: No errors (may have unrelated warnings).

---

### Task 2: Create `src/shaders/zip_loader.rs`

**Files:**
- Create: `src/shaders/zip_loader.rs`
- Modify: `src/shaders/mod.rs` (add `pub mod zip_loader;`)

This module provides helpers to extract shader content from `.zip` archives.

- [ ] **Step 1: Create `src/shaders/zip_loader.rs`**

```rust
use std::fs;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

/// Extract the first file matching `ext` from a zip archive.
/// Returns `(entry_name, content_string)`.
pub fn read_zip_entry(zip_path: &Path, ext: &str) -> Result<(String, String), String> {
    let file = fs::File::open(zip_path)
        .map_err(|e| format!("Failed to open {}: {}", zip_path.display(), e))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("Failed to read zip {}: {}", zip_path.display(), e))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed to read zip entry: {}", e))?;
        let name = entry.name().to_string();
        if name.ends_with(ext) && !entry.is_dir() {
            let mut content = String::new();
            entry
                .read_to_string(&mut content)
                .map_err(|e| format!("Failed to read {} from {}: {}", name, zip_path.display(), e))?;
            return Ok((name, content));
        }
    }
    Err(format!(
        "No '{}' file found in {}",
        ext,
        zip_path.display()
    ))
}

/// Read a shader source from a zip file.
/// Detects format from the extracted file's extension and content.
pub fn read_shader_from_zip(zip_path: &Path) -> Result<(String, String, super::ShaderFormat), String> {
    let ext = zip_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");

    if ext != "zip" {
        return Err(format!("Not a zip file: {}", zip_path.display()));
    }

    // Try ShaderToy (.json) first, then ISF (.fs)
    if let Ok((name, content)) = read_zip_entry(zip_path, ".json") {
        if content.contains("\"renderpass\"")
            && content.contains("\"code\"")
            && content.contains("mainImage")
        {
            return Ok((name, content, super::ShaderFormat::GlslShaderToy));
        }
        return Ok((name, content, super::ShaderFormat::Unknown));
    }

    if let Ok((name, content)) = read_zip_entry(zip_path, ".fs") {
        return Ok((name, content, super::ShaderFormat::GlslGeneric));
    }

    Err(format!(
        "No recognizable shader file (.json/.fs) in {}",
        zip_path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_zip_entry_not_a_zip() {
        let result = read_zip_entry(Path::new("nonexistent.zip"), ".json");
        assert!(result.is_err());
    }

    #[test]
    fn test_read_shader_from_zip_non_zip_ext() {
        let result = read_shader_from_zip(Path::new("test.glsl"));
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Not a zip file"));
    }
}
```

- [ ] **Step 2: Register module in `src/shaders/mod.rs`**

Add after line 18 (`pub mod warp_mesh;`):
```rust
pub mod zip_loader;
```

- [ ] **Step 3: Verify compilation**

Run: `cargo check 2>&1 | tail -5`
Expected: No errors.

---

### Task 3: Update `read_shader_source()` for zip support

**Files:**
- Modify: `src/shaders/loader.rs` (in `read_shader_source()`)

When a `.zip` path is passed, extract the shader content and process it through the existing logic.

- [ ] **Step 1: Add zip handling at the top of `read_shader_source()`**

Replace the current start of the function (lines 33-47) with:

```rust
pub fn read_shader_source(path: &Path) -> Result<ShaderSource, String> {
    let extension = path.extension().and_then(|e| e.to_str());

    // Handle .zip files: extract shader content and delegate
    if extension == Some("zip") {
        return read_shader_source_from_zip(path);
    }

    let mut name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    let raw_content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;

    let mut isf_metadata = None;
    let mut shadertoy_metadata = None;
    let mut final_source;
    let format;
```

- [ ] **Step 2: Add `read_shader_source_from_zip()` function**

Add before the existing `read_shader_source()` function (around line 33):

```rust
fn read_shader_source_from_zip(zip_path: &Path) -> Result<ShaderSource, String> {
    let (entry_name, content, format) =
        super::zip_loader::read_shader_from_zip(zip_path)?;

    let mut name = zip_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    let mut isf_metadata = None;
    let mut shadertoy_metadata = None;

    if format == ShaderFormat::GlslShaderToy {
        let json_data: super::shadertoy::ShaderToyJson = serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse ShaderToy JSON in {}: {}", zip_path.display(), e))?;

        if let Some(json_name) = json_data.info.as_ref().and_then(|i| i.name.as_ref())
            && !json_name.is_empty()
        {
            name = json_name.clone();
        }

        let image_pass = json_data
            .renderpass
            .iter()
            .find(|p| p.type_ == "image")
            .ok_or_else(|| {
                format!(
                    "No 'image' pass found in ShaderToy JSON: {}",
                    zip_path.display()
                )
            })?;

        let common_pass = json_data.renderpass.iter().find(|p| p.type_ == "common");
        let common_code = common_pass.map(|p| p.code.as_str()).unwrap_or("");

        let final_source = if common_code.is_empty() {
            image_pass.code.clone()
        } else {
            format!("{}\n{}", common_code, image_pass.code)
        };

        let mut audio_channel = 0;
        let mut found_audio = false;
        for input in &image_pass.inputs {
            if input.type_ == "music" || input.type_ == "musicstream" || input.type_ == "mic" {
                audio_channel = input.channel;
                found_audio = true;
                break;
            }
        }
        if !found_audio {
            for input in &image_pass.inputs {
                if input.type_ == "buffer" {
                    audio_channel = input.channel;
                    break;
                }
            }
        }

        shadertoy_metadata = Some(super::ShaderToyMetadata {
            audio_channel,
            passes: json_data.renderpass,
        });

        let hash = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            content.hash(&mut hasher);
            final_source.hash(&mut hasher);
            if let Ok(json_str) = serde_json::to_string(&shadertoy_metadata) {
                json_str.hash(&mut hasher);
            }
            hasher.finish()
        };

        return Ok(ShaderSource {
            path: zip_path.to_path_buf(),
            name,
            source: final_source,
            format: ShaderFormat::GlslShaderToy,
            isf_metadata: None,
            shadertoy_metadata,
            hash,
            cached_wgsl: None,
            cached_warp_wgsl: None,
            cached_comp_wgsl: None,
            cached_per_pixel_wgsl: None,
        });
    }

    // ISF / generic GLSL from .fs inside zip
    isf_metadata = match super::isf::extract_isf_block(&content) {
        Some(json_str) => match super::isf::deserialize_isf(&json_str) {
            Ok(metadata) => Some(metadata),
            Err(e) => {
                return Err(format!(
                    "ISF metadata deserialization error in {}: {}",
                    zip_path.display(),
                    e
                ));
            }
        },
        None => None,
    };

    let detected_format = if isf_metadata.is_some() {
        ShaderFormat::GlslGeneric
    } else {
        format
    };

    let hash = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        content.hash(&mut hasher);
        if let Some(ref isf_meta) = isf_metadata
            && let Ok(json_str) = serde_json::to_string(isf_meta)
        {
            json_str.hash(&mut hasher);
        }
        hasher.finish()
    };

    Ok(ShaderSource {
        path: zip_path.to_path_buf(),
        name,
        source: content,
        format: detected_format,
        isf_metadata,
        shadertoy_metadata: None,
        hash,
        cached_wgsl: None,
        cached_warp_wgsl: None,
        cached_comp_wgsl: None,
        cached_per_pixel_wgsl: None,
    })
}
```

- [ ] **Step 3: Make `ShaderToyJson` struct public in shadertoy.rs**

In `src/shaders/shadertoy.rs`, the `ShaderToyJson` struct is used in `read_shader_source` (loader.rs). Check if it's already public. If not, add a `pub` re-export or make the struct fields accessible. The struct is defined locally in `read_shader_source` (line 50-61), so for the zip path we need to either:
- Define a shared `ShaderToyJson` struct, OR
- Duplicate the deserialization in `read_shader_source_from_zip()`

The simplest approach: the `ShaderToyPass` struct is already public. Use `serde_json::Value` to parse and extract fields, or duplicate the minimal struct in `zip_loader.rs`. Actually, the cleanest is to reuse the existing inline struct definition. Let's keep it self-contained in `read_shader_source_from_zip()` by duplicating the small `ShaderToyJson` struct (it's only 4 lines). This avoids changing the existing public API.

Run: `cargo check 2>&1 | tail -5`
Expected: No errors.

---

### Task 4: Update `discover_recursive_with_check()` for zip support

**Files:**
- Modify: `src/shaders/loader.rs` (in `discover_recursive_with_check()`)

- [ ] **Step 1: Add `"zip"` to the extension match**

Change line 572 from:
```rust
"wgsl" | "glsl" | "frag" | "fs" | "milk" | "json" => {
```
to:
```rust
"wgsl" | "fs" | "milk" | "json" | "zip" => {
```

This removes `"glsl"` and `"frag"` and adds `"zip"`.

- [ ] **Step 2: Handle zip content inside the discovery loop**

Replace the body of the match arm (lines 573-588) with:

```rust
if ext == "zip" {
    match super::zip_loader::read_shader_from_zip(&path) {
        Ok((entry_name, content, format)) => {
            let is_isf = super::isf::extract_isf_block(&content).is_some();
            let diag = match format {
                ShaderFormat::GlslShaderToy | ShaderFormat::GlslGeneric => {
                    super::transpile::check_compatibility(&content, is_isf).err()
                }
                _ => None,
            };
            let format = if diag.is_some() {
                ShaderFormat::Incompatible
            } else {
                format
            };
            results.push((path, format, diag));
        }
        Err(_) => {}
    }
} else if let Ok(content) = fs::read_to_string(&path) {
    let format = detect_format(&path, &content);
    let is_isf = super::isf::extract_isf_block(&content).is_some();
    let diag = match format {
        ShaderFormat::GlslShaderToy | ShaderFormat::GlslGeneric => {
            super::transpile::check_compatibility(&content, is_isf).err()
        }
        _ => None,
    };
    let format = if diag.is_some() {
        ShaderFormat::Incompatible
    } else {
        format
    };
    results.push((path, format, diag));
}
```

- [ ] **Step 3: Verify compilation**

Run: `cargo check 2>&1 | tail -5`
Expected: No errors.

---

### Task 5: Update `is_preset_file()` in hot_reload.rs

**Files:**
- Modify: `src/shaders/hot_reload.rs` (in `is_preset_file()`)

- [ ] **Step 1: Add `"zip"` and remove `"glsl" | "frag"` from the extension match**

Change lines 435-438 from:
```rust
matches!(
    e.to_lowercase().as_str(),
    "wgsl" | "glsl" | "frag" | "fs" | "milk" | "json"
)
```
to:
```rust
matches!(
    e.to_lowercase().as_str(),
    "wgsl" | "fs" | "milk" | "json" | "zip"
)
```

- [ ] **Step 2: Verify compilation**

Run: `cargo check 2>&1 | tail -5`
Expected: No errors.

---

### Task 6: Update `try_extract_json_name()` for zip files

**Files:**
- Modify: `src/shaders/loader.rs` (in `try_extract_json_name()`)

- [ ] **Step 1: Add zip handling to `try_extract_json_name()`**

Replace the function (lines 527-538) with:

```rust
pub fn try_extract_json_name(path: &Path) -> Option<String> {
    let extension = path.extension().and_then(|e| e.to_str())?;

    if extension == "json" {
        let content = fs::read_to_string(path).ok()?;
        let value: serde_json::Value = serde_json::from_str(&content).ok()?;
        let name = value.get("info")?.get("name")?.as_str()?.to_string();
        if name.is_empty() { None } else { Some(name) }
    } else if extension == "zip" {
        let (_entry_name, content) = super::zip_loader::read_zip_entry(path, ".json").ok()?;
        let value: serde_json::Value = serde_json::from_str(&content).ok()?;
        let name = value.get("info")?.get("name")?.as_str()?.to_string();
        if name.is_empty() { None } else { Some(name) }
    } else {
        None
    }
}
```

- [ ] **Step 2: Verify compilation**

Run: `cargo check 2>&1 | tail -5`
Expected: No errors.

---

### Task 7: Update single-file loading in `engine/app.rs`

**Files:**
- Modify: `src/engine/app.rs` (lines 267-312)

The single-file path currently calls `fs::read_to_string()` which won't work for `.zip`. We need to handle `.zip` files specially.

- [ ] **Step 1: Add zip handling to the single-file loading path**

Replace lines 267-312 with:

```rust
if preset_path.is_file() {
    let extension = preset_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");

    if extension == "zip" {
        match crate::shaders::zip_loader::read_shader_from_zip(&preset_path) {
            Ok((entry_name, content, format)) => {
                let is_isf = crate::shaders::isf::extract_isf_block(&content).is_some();
                let diag = match format {
                    ShaderFormat::GlslShaderToy | ShaderFormat::GlslGeneric => {
                        crate::shaders::check_compatibility(&content, is_isf).err()
                    }
                    _ => None,
                };
                let format = if diag.is_some() {
                    ShaderFormat::Incompatible
                } else {
                    format
                };

                let mut name = preset_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("unknown")
                    .to_string();
                if let Some(json_name) =
                    crate::shaders::loader::try_extract_json_name(&preset_path)
                {
                    name = json_name;
                }

                if format == ShaderFormat::Incompatible {
                    if let Some(d) = diag {
                        tracing::warn!(
                            "Skipping {}: {}",
                            preset_path.display(),
                            d.human_readable()
                        );
                        skipped_presets.push((name, d.human_readable()));
                    } else {
                        tracing::warn!("Skipping {}: incompatible shader", preset_path.display());
                        skipped_presets.push((name, "incompatible shader".to_string()));
                    }
                } else if let Some(r) = gpu_renderer
                    .effects
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_mut()
                {
                    r.register_external(name, preset_path.clone(), format, diag);
                }
            }
            Err(e) => {
                tracing::warn!("Failed to read zip preset {}: {}", preset_path.display(), e);
            }
        }
    } else if let Ok(content) = std::fs::read_to_string(&preset_path) {
        let format = crate::shaders::loader::detect_format(&preset_path, &content);
        let is_isf = crate::shaders::isf::extract_isf_block(&content).is_some();
        let diag = match format {
            ShaderFormat::GlslShaderToy | ShaderFormat::GlslGeneric => {
                crate::shaders::check_compatibility(&content, is_isf).err()
            }
            _ => None,
        };
        let format = if diag.is_some() {
            ShaderFormat::Incompatible
        } else {
            format
        };

        let mut name = preset_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();
        if let Some(json_name) =
            crate::shaders::loader::try_extract_json_name(&preset_path)
        {
            name = json_name;
        }

        if format == ShaderFormat::Incompatible {
            if let Some(d) = diag {
                tracing::warn!(
                    "Skipping {}: {}",
                    preset_path.display(),
                    d.human_readable()
                );
                skipped_presets.push((name, d.human_readable()));
            } else {
                tracing::warn!("Skipping {}: incompatible shader", preset_path.display());
                skipped_presets.push((name, "incompatible shader".to_string()));
            }
        } else if let Some(r) = gpu_renderer
            .effects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
        {
            r.register_external(name, preset_path.clone(), format, diag);
        }
    } else {
        tracing::warn!("Failed to read preset file {}", preset_path.display());
    }
} else if preset_path.is_dir() {
```

- [ ] **Step 2: Verify compilation**

Run: `cargo check 2>&1 | tail -5`
Expected: No errors.

---

### Task 8: Update ShaderToy integration test

**Files:**
- Modify: `src/shaders/shadertoy.rs` (test `test_shadertoy_presets_compilation`)

The existing test looks at `presets/st/testing` which doesn't exist. The actual directory is `presets/shadertoy/testing` with only `.zip` files. Update the test to discover and compile `.zip` presets.

- [ ] **Step 1: Find and update the Shadertoy test**

Find the test (around line 672 in `shadertoy.rs`) and update it to scan `presets/shadertoy/testing` for `.zip` files, extract JSON content, and transpile each preset.

- [ ] **Step 2: Find and update the ISF test**

Find the ISF test (around line 643 in the ISF file) and update it to scan `presets/isf/testing` for `.zip` files, extract `.fs` content, and transpile each preset.

---

### Task 9: Run full verification

- [ ] **Step 1: Typecheck**

Run: `cargo check 2>&1 | tail -20`
Expected: No errors.

- [ ] **Step 2: Run tests**

Run: `cargo test 2>&1 | tail -30`
Expected: All tests pass (or only GPU-dependent tests skip on headless).

---

### Task 10: Commit

```bash
git add src/shaders/zip_loader.rs src/shaders/mod.rs src/shaders/loader.rs src/shaders/hot_reload.rs src/engine/app.rs Cargo.toml Cargo.lock
git commit -m "feat: add .zip preset loading for ShaderToy and ISF, remove .glsl support"
```
