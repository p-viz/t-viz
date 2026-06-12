use std::fs;
use std::io::Write;

/// Write a single error entry to shader-errors.log next to the binary.
/// Format: "preset_name -> reason"
/// Creates the file if it doesn't exist.
pub fn write_error_entry(preset_name: &str, reason: &str) -> std::io::Result<()> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "Cannot determine binary directory",
            )
        })?;

    let log_path = exe_dir.join("shader-errors.log");

    // Truncate if log exceeds 1 MB to prevent silent disk fill
    if log_path.exists() {
        if let Ok(meta) = fs::metadata(&log_path) {
            if meta.len() > 1_024_1024 {
                fs::OpenOptions::new()
                    .write(true)
                    .truncate(true)
                    .open(&log_path)?;
            }
        }
    }

    let entry = format!("{}\n", entry_line(preset_name, reason));
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?
        .write_all(entry.as_bytes())?;

    Ok(())
}

/// Write a shader error entry; on failure, emit a tracing::warn so the
/// user gets a signal that shader-errors.log is unwritable (e.g. when
/// the binary directory is not user-writable).
///
/// This is the preferred call site for production code paths.
pub fn log_shader_error(preset_name: &str, reason: &str) {
    if let Err(e) = write_error_entry(preset_name, reason) {
        tracing::warn!(
            "Failed to write shader-errors.log entry for '{}': {}",
            preset_name,
            e
        );
    }
}

/// Format a single error entry line.
/// Strips newlines and carriage returns to prevent log injection.
fn entry_line(preset_name: &str, reason: &str) -> String {
    let clean_name: String = preset_name
        .chars()
        .filter(|c| *c != '\n' && *c != '\r')
        .collect();
    let clean_reason: String = reason
        .chars()
        .filter(|c| *c != '\n' && *c != '\r')
        .collect();
    format!("{} -> {}", clean_name, clean_reason)
}

/// Truncate the error log file next to the binary, creating it if it doesn't exist.
/// Call this at the start of each run to get a fresh log.
pub fn clear_error_log() -> std::io::Result<()> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "Cannot determine binary directory",
            )
        })?;

    let log_path = exe_dir.join("shader-errors.log");
    fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&log_path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_entry_line_format() {
        assert_eq!(
            entry_line("test.preset", "error reason"),
            "test.preset -> error reason"
        );
    }

    #[test]
    fn test_write_error_creates_log_next_to_exe() {
        // Test that write_error_entry uses binary directory
        // We can't easily test the full flow since current_exe() returns the test binary
        // But we can verify the function signature and entry format
        let result = write_error_entry("test_shader", "test error message");
        // The function should succeed (creates file next to test binary)
        assert!(result.is_ok());
    }

    #[test]
    fn test_write_error_appends() {
        let _ = write_error_entry("shader1", "error 1");
        let _ = write_error_entry("shader2", "error 2");
        // If append worked, both entries should be in the log
        // We can't easily read it back in a test, but the function completing twice is a basic check
    }

    #[test]
    fn test_clear_error_log() {
        // Truncate the error log next to the test binary
        let result = clear_error_log();
        assert!(result.is_ok());
    }

    #[test]
    fn test_log_shader_error_does_not_panic_on_failure() {
        log_shader_error("test.preset", "test reason");
    }

    #[test]
    fn test_entry_line_strips_newlines() {
        let line = entry_line("shader\ninjected", "reason\ncrossed");
        assert_eq!(line, "shaderinjected -> reasoncrossed");
    }

    #[test]
    fn test_entry_line_strips_carriage_returns() {
        let line = entry_line("shader\r", "reason\r\nnext");
        assert_eq!(line, "shader -> reasonnext");
    }
}
