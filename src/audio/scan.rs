use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use crate::audio::AudioFormat;
use crate::engine::state::EngineState;
use crate::engine::Engine;

pub const DEFAULT_MUSIC_FOLDER: &str = "music";

/// Scan a directory for supported audio files.
/// Returns files sorted alphabetically, case-insensitive.
pub fn scan_audio_files(dir: &Path, recursive: bool) -> Vec<String> {
    const SUPPORTED: &[&str] = &["mp3", "flac", "wav", "ogg", "m4a", "mp4"];
    let mut files = Vec::new();

    let entries: Vec<_> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).collect(),
        Err(e) => {
            eprintln!("Error reading directory {}: {}", dir.display(), e);
            return files;
        }
    };

    for entry in &entries {
        let path = entry.path();
        if path.is_dir() && recursive {
            let sub_files = scan_audio_files(&path, true);
            files.extend(sub_files);
        } else if path.is_file() {
            let ext = path.extension()
                .and_then(OsStr::to_str)
                .map(|s| s.to_lowercase())
                .unwrap_or_default();
            if SUPPORTED.contains(&ext.as_str()) {
                files.push(path.to_string_lossy().to_string());
            }
        }
    }

    files.sort_by_key(|a| a.to_lowercase());
    files
}

/// Check for a default `music/` folder and attempt to load audio from it.
/// Returns `true` if a playlist was successfully loaded, `false` otherwise.
pub fn load_default_music(state: &mut EngineState, engine: &mut Engine) -> bool {
    let music_path = std::path::PathBuf::from(DEFAULT_MUSIC_FOLDER);
    if !music_path.is_dir() {
        return false;
    }
    let files = scan_audio_files(&music_path, true);
    if files.is_empty() {
        tracing::info!("Default music folder '{}' found but contains no supported audio files", DEFAULT_MUSIC_FOLDER);
        return false;
    }
    state.set_playlist(files);
    let first = state.playlist[0].clone();
    state.current_file = Some(first.clone());
    match engine.load(&first) {
        Ok(format) => {
            state.track_duration = duration_from_format(&format);
            state.track_format = Some(format);
            state.track_meta = engine.get_track_meta();
            state.transition(crate::engine::state::AppState::Playing);
            if let Err(e) = engine.play() {
                tracing::error!("Failed to start playback: {}", e);
            }
            tracing::info!("Loaded {} file(s) from default music folder", state.playlist.len());
            true
        }
        Err(e) => {
            tracing::error!("Failed to load first track from default music folder: {}", e);
            false
        }
    }
}

/// Parse a .m3u playlist file, returning a list of absolute file paths.
///
/// - One path per line
/// - Lines starting with `#` are skipped (comments, EXTINF, etc.)
/// - Blank lines are skipped
/// - Relative paths are resolved against the .m3u file's parent directory
/// - URL entries (http://, https://) are skipped with a warning
pub fn parse_m3u(path: &Path) -> Vec<String> {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error reading playlist {}: {}", path.display(), e);
            return Vec::new();
        }
    };

    let parent = path.parent().unwrap_or(Path::new("."));
    const SUPPORTED: &[&str] = &["mp3", "flac", "wav", "ogg", "m4a", "mp4"];
    let mut files = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            tracing::warn!("Skipping URL entry in playlist: {}", trimmed);
            continue;
        }

        let resolved = if Path::new(trimmed).is_absolute() {
            Path::new(trimmed).to_path_buf()
        } else {
            parent.join(trimmed)
        };

        let ext = resolved.extension()
            .and_then(OsStr::to_str)
            .map(|s| s.to_lowercase())
            .unwrap_or_default();
        if !SUPPORTED.contains(&ext.as_str()) {
            tracing::warn!("Skipping unsupported file type in playlist: {} (ext: {})", resolved.display(), ext);
            continue;
        }

        if resolved.exists() {
            files.push(resolved.to_string_lossy().to_string());
        } else {
            tracing::warn!("File not found in playlist: {}", resolved.display());
        }
    }

    files
}

pub fn duration_from_format(format: &AudioFormat) -> Option<Duration> {
    if format.sample_rate > 0 {
        Some(Duration::from_secs_f64(
            format.total_samples as f64 / format.sample_rate as f64,
        ))
    } else {
        None
    }
}
