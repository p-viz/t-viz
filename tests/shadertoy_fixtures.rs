//! Shadertoy WGSL-IN fixture gate.
//!
//! Shadertoy shaders (JSON and GLSL) are lowered to WGSL by the l-viz pipeline
//! (`shadertoy-frontend` + `glsl-to-wgsl`): multipass JSON / GLSL passes, Common
//! headers, and `sampler2D` channel signatures are lowered into naga-valid WGSL
//! fragment modules targeting the frozen render contract.
//!
//! This suite runs the curated `tests/fixtures/shadertoy/` corpus through the
//! Shadertoy transpilation entry point and asserts:
//!
//! 1. **Parse -> Codegen -> Naga-validate** - every fixture transpiles and the
//!    emitted module(s) parse and validate under `naga` (`wgsl-in`).
//! 2. **Contract parity** - every module is a fragment exposing `fs_main` and
//!    carries the render contract: `AudioBlock` at `@binding(0)`, and iChannel
//!    texture / sampler slots for texture / buffer / audio inputs.
//! 3. **Loader routing** - `t-viz` `read_shader_source` correctly detects
//!    `ShaderFormat::GlslShaderToy` and extracts pass metadata.
//!
//! The tests are CPU-only (no wgpu device needed).

use std::path::{Path, PathBuf};

use t_viz::shaders::ShaderFormat;
use t_viz::shaders::loader::read_shader_source;
use t_viz::shaders::shadertoy::transpile_preset;

const FIXTURES_DIR: &str = "tests/fixtures/shadertoy";
const MIN_FIXTURES: usize = 15;

fn fixture_files() -> Vec<PathBuf> {
    let dir = Path::new(FIXTURES_DIR);
    assert!(
        dir.is_dir(),
        "shadertoy fixture directory missing: {FIXTURES_DIR}"
    );
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("failed to read fixtures directory")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .map(|e| e == "json" || e == "glsl")
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    files
}

fn fixture_source(path: &PathBuf) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

/// Parse a fragment WGSL module with naga and run full validation.
fn validate_wgsl(wgsl: &str, fixture: &str) {
    let module = naga::front::wgsl::parse_str(wgsl)
        .unwrap_or_else(|e| panic!("[{fixture}] naga parse failed:\n{e:?}\n{wgsl}"));
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    validator
        .validate(&module)
        .unwrap_or_else(|e| panic!("[{fixture}] naga validation failed:\n{e:?}"));
}

/// Binding indices the emitted module may use (the Shadertoy render contract).
/// `AudioBlock`=0, feedback tex=3, sampler=24, iChannel
/// texture/sampler pairs `n` at 4+2n / 5+2n (n in 0..9).
fn shadertoy_contract_binding(binding: u32) -> bool {
    if binding == 0 || binding == 3 || binding == 24 {
        return true;
    }
    if (4..=23).contains(&binding) {
        // iChannel texture at even (4, 6, 8...), sampler at odd (5, 7, 9...).
        return true;
    }
    false
}

/// Collect the numeric indices of every `@binding(n)` occurrence in `wgsl`.
fn scan_bindings(wgsl: &str) -> Vec<u32> {
    let chars: Vec<char> = wgsl.chars().collect();
    let mut out: Vec<u32> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let keyword = "@binding(";
        if i + keyword.len() <= chars.len()
            && chars[i..i + keyword.len()].iter().collect::<String>() == keyword
        {
            let mut j = i + keyword.len();
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + keyword.len() {
                let digits: String = chars[i + keyword.len()..j].iter().collect();
                out.push(digits.parse::<u32>().unwrap());
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// The main gate: every fixture must transpile to a naga-valid fragment module exposing `fs_main`.
#[test]
fn shadertoy_fixtures_transpile_and_validate() {
    let files = fixture_files();
    assert!(
        files.len() >= MIN_FIXTURES,
        "expected at least {MIN_FIXTURES} shadertoy fixtures, found {}",
        files.len()
    );

    let mut failures: Vec<String> = Vec::new();
    for path in &files {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");
        let src = fixture_source(path);

        let outcome = match l_viz::transpile_shadertoy(&src) {
            Ok(o) => o,
            Err(e) => {
                failures.push(format!("{}: transpile: {e}", path.display()));
                continue;
            }
        };

        if !outcome.validated {
            failures.push(format!(
                "{}: naga validation failed: {:?}",
                path.display(),
                outcome.error
            ));
            continue;
        }

        if !outcome.wgsl.contains("fn fs_main(") {
            failures.push(format!(
                "{}: no fs_main entry:\n{}",
                path.display(),
                outcome.wgsl
            ));
            continue;
        }
        if !outcome.wgsl.contains("@fragment") {
            failures.push(format!("{}: not a fragment module", path.display()));
            continue;
        }

        validate_wgsl(&outcome.wgsl, stem);

        // Validate each pass for multipass fixtures
        for (pass_name, pass_wgsl) in &outcome.passes {
            validate_wgsl(pass_wgsl, &format!("{stem}::{pass_name}"));
        }
    }

    assert!(
        failures.is_empty(),
        "{} fixture(s) failed Shadertoy transpile/validate:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The emitted module must satisfy the Shadertoy render contract.
#[test]
fn shadertoy_contract_bindings_preserved() {
    let files = fixture_files();
    let mut failures: Vec<String> = Vec::new();

    for path in &files {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");
        let src = fixture_source(path);
        let wgsl = match transpile_preset(&src) {
            Ok(w) => w,
            Err(e) => {
                failures.push(format!("{}: transpile: {e}", path.display()));
                continue;
            }
        };

        if !wgsl.contains("fn fs_main(") {
            failures.push(format!("{}: fs_main entry missing", stem));
        }
        if !wgsl.contains("struct AudioBlock") {
            failures.push(format!("{}: AudioBlock (binding 0) missing", stem));
        }
        if !wgsl.contains("@group(0) @binding(0)") {
            failures.push(format!("{}: binding(0) uniform missing", stem));
        }
        if wgsl.contains("layout(binding = ") || wgsl.contains("uniform vec3 iResolution") {
            failures.push(format!(
                "{}: GLSL-text rewriter artifacts found in WGSL output",
                stem
            ));
        }

        // Every @binding(n) reference must target the contract surface.
        let bindings = scan_bindings(&wgsl);
        for b in bindings {
            if !shadertoy_contract_binding(b) {
                failures.push(format!(
                    "{}: emitted @binding({}) is outside the Shadertoy contract",
                    stem, b
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "{} fixture(s) failed contract-parity:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Verifies t-viz shader loader routes Shadertoy fixtures correctly.
#[test]
fn shadertoy_t_viz_loader_routing() {
    let files = fixture_files();
    for path in &files {
        let shader_source = read_shader_source(path)
            .unwrap_or_else(|e| panic!("failed to load {}: {e}", path.display()));

        assert_eq!(
            shader_source.format,
            ShaderFormat::GlslShaderToy,
            "{}: expected ShaderFormat::GlslShaderToy, got {:?}",
            path.display(),
            shader_source.format
        );
        assert!(
            shader_source.shadertoy_metadata.is_some(),
            "{}: expected shadertoy_metadata to be populated",
            path.display()
        );
    }
}
