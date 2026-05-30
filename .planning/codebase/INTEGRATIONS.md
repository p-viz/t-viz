# External Integrations

**Last updated:** 2026-05-29

## APIs & Services

**No external web APIs or cloud services are used.**

This is a fully offline desktop application. All processing is local:
- Audio decoding (symphonia)
- Audio output (cpal)
- GPU rendering (wgpu)
- Shader transpilation (naga)
- FFT analysis (rustfft/realfft)
- File watching (notify)

## Data Storage

**Databases:**
- **None.** No database of any kind (SQLite, PostgreSQL, etc.)

**File Storage:**
- **Local filesystem only.** Audio files are loaded from local paths or network-mounted drives via absolute/relative paths. Playlists (`.m3u`) reference local file paths. See `playlist.m3u` for example path references.

**Caching:**
- **GPU effect cache** — compiled shader effects are cached in `EffectRegistry.cache` (`src/vis/effect_registry.rs`) for quick preset switching. Memory-only, no disk persistence.
- **No external caching service** (no Redis, Memcached, etc.)

## Operating System Integrations

**Audio Output:**
- **cpal** (`src/audio/player.rs:122-125`) — accesses the system's default audio output device via `cpal::default_host().default_output_device()`
- Uses F32 sample format for the output stream callback
- Falls back to device default config if exact config fails

**GPU Backend:**
- **wgpu 22** (`src/renderer/gpu.rs`) — detects and uses Vulkan 1.1+, DirectX 12, or Metal depending on OS
- Headless rendering (no window/surface), compatible with `Backends::all()`
- Texture format: `Rgba8UnormSrgb`

**Terminal Capabilities:**
- **crossterm** (`src/transport/capabilities.rs`) — detects terminal type from `TERM` / `COLORTERM` environment variables
- Supported terminals: Kitty, WezTerm, Alacritty, Windows Terminal, Xterm
- Auto-detects true color, Unicode, and Braille support

**File System Watching:**
- **notify 8** (`src/shaders/hot_reload.rs:297-361`) — watches preset directories for changes
- Recursive directory watching with 200ms debounce
- Handles Create, Modify, and Remove events
- Retry logic for transient Windows file lock contention (3 retries, 50ms delay)

## Auth Providers

**None.** No authentication or identity providers.

## Webhooks & Events

**Incoming:**
- **None.** No HTTP server, no incoming webhooks.

**Outgoing:**
- **None.** No HTTP calls, no outgoing webhooks.

## Error Logging

- **Local file** `shader-errors.log` — written next to the binary via `write_error_entry()` (`src/shaders/error_log.rs`)
- **Stderr** — tracing output sent to stderr via `tracing_subscriber::fmt().with_writer(std::io::stderr)`
- No remote error tracking (no Sentry, DataDog, etc.)

## Environment Configuration

**No `.env` files required.** The application requires no external configuration beyond:

| Variable | Purpose |
|---|---|
| `RUST_LOG` | Tracing/log level filter (e.g., `info`, `debug`) — optional |
| `TERM` | Terminal type detection (auto) — used if set |
| `COLORTERM` | Color capability detection (auto) — used if set |

**Secrets location:** N/A — no API keys, tokens, or credentials used.

## Shader Preset Ecosystem (Not External APIs, But Integration Adjacent)

The application loads and transpiles shader presets from three external ecosystems:

| Format | Extension | Source | Transpilation Path |
|---|---|---|---|
| **ShaderToy** | `.glsl`, `.json` | shadertoy.com | GLSL → Naga → WGSL |
| **ISF** (Interactive Shader Format) | `.fs`, `.vs` | isf.video | GLSL → Naga → WGSL |
| **MilkDrop** | `.milk` | Winamp MilkDrop | HLSL → custom parser → GLSL → Naga → WGSL |

Preset loading pipeline (`src/shaders/loader.rs`):
1. File read + format detection via extension and content analysis
2. Compatibility check (`check_compatibility()` in `src/shaders/shadertoy.rs`)
3. Transpilation to WGSL via Naga
4. Dynamic effect creation + GPU device initialization
5. Registration in `EffectRegistry`

## CI/CD & Deployment

**Hosting:**
- **None.** Desktop application — users build from source via `cargo run --release` or download binary.

**CI Pipeline:**
- **None detected.** No `.github/` directory, no CI config files.

**Package Distribution:**
- **None.** No Homebrew, Scoop, or other package manager configuration.

---

*Integration audit: 2026-05-29*
