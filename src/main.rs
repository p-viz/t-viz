use clap::Parser;
use tracing_subscriber::EnvFilter;
use t_viz::config::Cli;

/// Convert seconds since the Unix epoch (1970-01-01 00:00:00 UTC) to a UTC
/// (year, month, day) triple. Uses Howard Hinnant's `days_from_civil` algorithm
/// in reverse so we don't pull in `chrono`/`time` for one calendar conversion.
///
/// The input is signed so negative values (pre-1970) round-trip correctly; the
/// output month is in 1..=12 and day is in 1..=31.
#[allow(dead_code)]
fn unix_epoch_to_utc_date(secs: i64) -> (i64, u32, u32) {
    const SECS_PER_DAY: i64 = 86_400;
    let days = secs.div_euclid(SECS_PER_DAY);
    // Howard Hinnant's algorithm: civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

/// Application entry point that initializes logging, parses CLI options, configures terminal/keyboard, prepares audio/FFT/GPU subsystems, loads presets (including external shader compatibility checks and optional hot-reload), and runs the main event loop for audio playback and terminal visualization.
///
/// The function performs program setup (logging, CLI, terminal guard, engine and renderer initialization), loads audio or falls back to demo mode, prepares FFT and EQ state, registers built-in and external presets (recording skipped/incompatible presets), optionally starts a hot-reload watcher, and then enters a panic-wrapped main loop that handles input, playback control, FFT processing, GPU rendering, terminal output, preset auto-advance, and track auto-advance. On panic the payload is printed to stderr.
///
/// # Examples
///
/// ```no_run
/// // Start the application (examples are marked no_run to avoid running the full app in tests)
/// main();
/// ```
fn main() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();

    // Check for deprecated --shader-dir/--shader flags
    let args: Vec<String> = std::env::args().collect();
    let has_deprecated = args.iter().any(|a| {
        let lower = a.to_lowercase();
        lower == "--shader-dir" || lower == "--shader"
            || lower.starts_with("--shader-dir=") || lower.starts_with("--shader=")
    });
    if has_deprecated {
        tracing::warn!("[warning] --shader-dir/--shader is deprecated, use --preset instead");
    }

    match t_viz::engine::VisualizerApp::new(cli) {
        Ok(mut app) => {
            app.run();
        }
        Err(e) => {
            tracing::error!("Initialization failed: {}", e);
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::unix_epoch_to_utc_date;

    #[test]
    fn test_unix_epoch_to_utc_date_epoch() {
        // 1970-01-01 00:00:00 UTC is exactly the epoch
        assert_eq!(unix_epoch_to_utc_date(0), (1970, 1, 1));
    }

    #[test]
    fn test_unix_epoch_to_utc_date_known_dates() {
        // Some well-known epoch seconds mapped to UTC calendar dates
        // 2000-01-01 00:00:00 UTC = 946684800
        assert_eq!(unix_epoch_to_utc_date(946_684_800), (2000, 1, 1));
        // 2024-02-29 12:34:56 UTC = 1709205296 (leap year, leap day)
        assert_eq!(unix_epoch_to_utc_date(1_709_205_296), (2024, 2, 29));
        // 2026-06-02 18:30:00 UTC = 1780434600
        assert_eq!(unix_epoch_to_utc_date(1_780_434_600), (2026, 6, 2));
    }

    #[test]
    fn test_unix_epoch_to_utc_date_rollover_boundaries() {
        // 2024-02-28 23:59:59 UTC = 1709164799
        assert_eq!(unix_epoch_to_utc_date(1_709_164_799), (2024, 2, 28));
        // 2024-02-29 00:00:00 UTC (leap day) = 1709164800
        assert_eq!(unix_epoch_to_utc_date(1_709_164_800), (2024, 2, 29));
        // 2024-02-29 23:59:59 UTC = 1709251199
        assert_eq!(unix_epoch_to_utc_date(1_709_251_199), (2024, 2, 29));
        // 2024-03-01 00:00:00 UTC = 1709251200
        assert_eq!(unix_epoch_to_utc_date(1_709_251_200), (2024, 3, 1));
        // 2024-12-31 23:59:59 UTC = 1735689599
        assert_eq!(unix_epoch_to_utc_date(1_735_689_599), (2024, 12, 31));
        // 2025-01-01 00:00:00 UTC = 1735689600
        assert_eq!(unix_epoch_to_utc_date(1_735_689_600), (2025, 1, 1));
    }
}
