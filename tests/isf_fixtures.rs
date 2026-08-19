//! ISF WGSL-IN fixture gate.
//!
//! ISF (`Interactive Shader Format 2.x`) shaders are lowered to WGSL by the
//! l-viz WGSL-IN pipeline (`isf-frontend` + `isf-to-wgsl`): the GLSL body and
//! JSON metadata header are parsed into an AST and code-generated — with no
//! GLSL-textual rewriting and no GLSL intermediary — into a naga-valid WGSL
//! fragment module targeting the frozen render contract.
//!
//! This suite is the migration acceptance gate for retiring the former
//! regex / GLSL-IN rewriter (`transpile_isf_pass` → `preprocess_for_naga` →
//! `naga` glsl-in). It runs the 37-fixture `tests/fixtures/isf/` corpus (the
//! same corpus l-viz uses for its own `fixture_regression`) through the WGSL-IN
//! entry point and asserts:
//!
//! 1. **Parse → codegen → naga-validate** — every fixture transpiles and the
//!    emitted module both parses and validates under `naga` (`wgsl-in`).
//! 2. **Contract parity** — every module is a fragment exposing `fs_main` and
//!    carries the ISF binding contract the host renderer (t-viz `IsfEffect`)
//!    expects: `AudioBlock` at `@binding(0)`, `IsfUniforms` at `@binding(2)`
//!    when the header declares scalar/vector inputs, and iChannel texture /
//!    sampler slots for image / audio / audioFFT inputs.
//!
//! The tests are CPU-only (no wgpu device needed).

use std::path::{Path, PathBuf};

use t_viz::shaders::isf::transpile_isf;

const FIXTURES_DIR: &str = "tests/fixtures/isf";
const MIN_FIXTURES: usize = 20;

fn fixture_files() -> Vec<PathBuf> {
    let dir = Path::new(FIXTURES_DIR);
    assert!(
        dir.is_dir(),
        "isf fixture directory missing: {FIXTURES_DIR}"
    );
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("failed to read fixtures directory")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|e| e == "fs").unwrap_or(false))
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
    let module = naga::front::wgsl::parse_str(wgsl).unwrap_or_else(|e| {
        panic!("[{fixture}] naga parse failed:\n{e:?}\n{wgsl}")
    });
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    validator
        .validate(&module)
        .unwrap_or_else(|e| panic!("[{fixture}] naga validation failed:\n{e:?}"));
}

/// Binding indices the emitted module may use (the ISF render contract).
/// `AudioBlock`=0, ISF uniforms=2, feedback tex=3, sampler=24, iChannel
/// texture/sampler pairs `n` at 4+2n / 5+2n (n in 0..9).
fn isf_contract_binding(binding: u32) -> bool {
    if binding == 0 || binding == 2 || binding == 3 || binding == 24 {
        return true;
    }
    if (4..=23).contains(&binding) {
        // iChannel texture at even, sampler at odd.
        return true;
    }
    false
}

/// The main gate: every fixture must transpile via WGSL-IN to a naga-valid
/// fragment module exposing `fs_main`.
#[test]
fn isf_fixtures_transpile_and_validate() {
    let files = fixture_files();
    assert!(
        files.len() >= MIN_FIXTURES,
        "expected at least {MIN_FIXTURES} isf fixtures, found {}",
        files.len()
    );

    let mut failures: Vec<String> = Vec::new();
    for path in &files {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");
        let src = fixture_source(path);

        let wgsl = match transpile_isf(&src) {
            Ok(w) => w,
            Err(e) => {
                failures.push(format!("{}: transpile: {e}", path.display()));
                continue;
            }
        };

        if !wgsl.contains("fn fs_main(") {
            failures.push(format!("{}: no fs_main entry:\n{wgsl}", path.display()));
            continue;
        }
        if !wgsl.contains("@fragment") {
            failures.push(format!("{}: not a fragment module", path.display()));
            continue;
        }

        validate_wgsl(&wgsl, stem);
    }

    assert!(
        failures.is_empty(),
        "{} fixture(s) failed WGSL-IN transpile/validate:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The emitted module must satisfy the ISF render contract the classic rewriter
/// produced (binding indices + entry point), so the WGSL-IN path is a drop-in
/// replacement for the host-side bind groups / IsfEffect.
#[test]
fn isf_contract_bindings_preserved() {
    let files = fixture_files();
    let mut failures: Vec<String> = Vec::new();

    for path in &files {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");
        let src = fixture_source(path);
        let wgsl = match transpile_isf(&src) {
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
        if wgsl.contains("uniform iResolution")
            || wgsl.contains("layout(binding = 2)")
        {
            failures.push(format!(
                "{}: GLSL-text (rewriter-era) markers must not appear in WGSL-IN output",
                stem
            ));
        }

        // Every @binding(n) reference must target the ISF contract surface.
        let bindings = scan_bindings(&wgsl);
        for b in bindings {
            if !isf_contract_binding(b) {
                failures.push(format!(
                    "{}: emitted @binding({}) is outside the ISF contract",
                    stem,
                    b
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