use std::time::{Duration, Instant};

use rand::seq::SliceRandom;

use crate::audio::AudioFormat;

/// Application state machine states.
///
/// State transitions:
/// - Loading → Playing: file loaded, play initiated
/// - Playing → Paused: pause requested
/// - Paused → Playing: resume requested
/// - Any → Quitting: quit requested
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AppState {
    Loading,
    Playing,
    Paused,
    Quitting,
}

/// Info bar display modes cycled by i/I key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InfoBarMode {
    Minimal,
    Full,
    Hidden,
}

/// Playback repeat modes.
///
/// Controls how the playlist behaves when a track ends:
/// - `Off` — stop after current track (auto-advance returns None)
/// - `RepeatAll` — loop the entire playlist
/// - `RepeatOne` — replay the current track indefinitely
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RepeatMode {
    Off,
    RepeatAll,
    RepeatOne,
}

/// Preset repeat modes.
///
/// Controls how presets auto-advance:
/// - `Off` — auto-advance disabled (manual switching only)
/// - `Sequential` — cycle through presets in order
/// - `Shuffle` — cycle through presets in random order
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PresetRepeatMode {
    Off,
    Sequential,
    Shuffle,
}

/// Tracks the current engine state and metadata.
///
/// Manages application state, elapsed time tracking, and preset cycling.
/// Time is driven by frame deltas (not wall-clock) to avoid audio-visual drift.
#[derive(Clone)]
pub struct EngineState {
    pub app_state: AppState,
    pub current_file: Option<String>,
    pub current_preset: usize,
    pub total_presets: usize,
    pub elapsed: Duration,
    pub last_frame_time: Instant,
    pub track_duration: Option<Duration>,
    pub info_mode: InfoBarMode,
    pub track_format: Option<AudioFormat>,
    pub track_meta: Option<crate::audio::TrackMeta>,
    pub playlist: Vec<String>,
    pub current_track_index: usize,
    pub last_prev_tap: Option<Instant>,
    pub shuffle: bool,
    pub repeat_mode: RepeatMode,
    pub shuffle_order: Vec<usize>,
    pub info_scroll: u64,
    pub preset_repeat_mode: PresetRepeatMode,
    pub preset_shuffle: bool,
    pub preset_shuffle_order: Vec<usize>,
    pub last_preset_advance: Instant,
    pub preset_interval: Duration,
    pub skipped_presets_count: u32,
    pub skipped_message_frames_remaining: u32,
    pub last_hot_reload_error: Option<String>,
    pub hot_reload_error_frames_remaining: u32,
    /// When true, the effect registry has changed (add/remove) and the
    /// renderer's crossfade state must be cleared and current_preset
    /// re-indexed to stay in bounds. Set by the hot-reload watcher thread;
    /// cleared by the main render loop.
    pub effects_dirty: bool,
    /// When true, the app is running in loopback capture mode.
    pub is_loopback: bool,
    /// When true, the app is running in demo mode (time-based visuals).
    pub is_demo: bool,
    /// Frame counter for demo mode popup message.
    pub demo_message_frames_remaining: u32,
}

impl EngineState {
    /// Create a new EngineState in the Loading state.
    ///
    /// Initializes with 3 visual presets, zero elapsed time, and current frame time.
    pub fn new() -> Self {
        Self {
            app_state: AppState::Loading,
            current_file: None,
            current_preset: 0,
            total_presets: 0,
            elapsed: Duration::ZERO,
            last_frame_time: Instant::now(),
            track_duration: None,
            info_mode: InfoBarMode::Minimal,
            track_format: None,
            track_meta: None,
            playlist: Vec::new(),
            current_track_index: 0,
            last_prev_tap: None,
            shuffle: false,
            repeat_mode: RepeatMode::Off,
            shuffle_order: Vec::new(),
            info_scroll: 0,
            preset_repeat_mode: PresetRepeatMode::Sequential,
            preset_shuffle: false,
            preset_shuffle_order: Vec::new(),
            last_preset_advance: Instant::now(),
            preset_interval: Duration::from_secs(60),
            skipped_presets_count: 0,
            skipped_message_frames_remaining: 0,
            last_hot_reload_error: None,
            hot_reload_error_frames_remaining: 0,
            effects_dirty: false,
            is_loopback: false,
            is_demo: false,
            demo_message_frames_remaining: 0,
        }
    }

    /// Transition to a new application state.
    ///
    /// Updates app_state to the next state. The caller is responsible for
    /// ensuring valid transitions (documented in AppState enum).
    pub fn transition(&mut self, next: AppState) {
        self.app_state = next;
    }

    /// Advance elapsed time by the given delta.
    ///
    /// Accumulates frame delta into elapsed time. Used to drive visuals
    /// from audio position (not wall-clock time, per anti-pattern).
    /// Also updates last_frame_time for timing calculations.
    pub fn advance_time(&mut self, delta: Duration) {
        self.elapsed += delta;
        self.last_frame_time = Instant::now();
        self.info_scroll = self.info_scroll.wrapping_add(1);
    }

    /// Cycle to the next visual preset.
    ///
    /// Increments current_preset modulo total_presets.
    /// CTRL-03: cycles through visual presets.
    pub fn cycle_preset(&mut self) {
        if self.total_presets > 0 {
            self.current_preset = (self.current_preset + 1) % self.total_presets;
        }
        // If total_presets == 0, silently no-op (avoids panic from modulo by zero)
    }

    /// Toggle preset repeat mode: Sequential ↔ Off.
    ///
    /// - Sequential: auto-advance cycles through presets in order
    /// - Off: auto-advance disabled (manual switching only), preset is locked
    ///
    /// Pressing R toggles between these two states. If already in Shuffle
    /// (e.g., from prior state), it resets to Sequential to release back to auto-advance.
    pub fn cycle_preset_repeat(&mut self) {
        self.preset_repeat_mode = match self.preset_repeat_mode {
            PresetRepeatMode::Sequential => PresetRepeatMode::Off,
            PresetRepeatMode::Off => PresetRepeatMode::Sequential,
            PresetRepeatMode::Shuffle => PresetRepeatMode::Sequential,
        };
        tracing::info!("Preset repeat: {:?}", self.preset_repeat_mode);
    }

    /// Toggle preset shuffle on/off.
    ///
    /// When toggling ON: generates a random permutation of preset indices
    /// using Fisher-Yates shuffle via `thread_rng()`.
    /// When toggling OFF: clears the shuffle order.
    /// Independent of preset_repeat_mode (PresetLock).
    pub fn toggle_preset_shuffle(&mut self) {
        if self.preset_shuffle {
            // Turn off shuffle
            self.preset_shuffle = false;
            self.preset_shuffle_order.clear();
        } else {
            // Turn on shuffle — generate random permutation
            self.preset_shuffle = true;
            let count = self.total_presets;
            if count > 1 {
                self.preset_shuffle_order = (0..count).collect();
                self.preset_shuffle_order.shuffle(&mut rand::thread_rng());
            }
        }
        tracing::info!("Preset shuffle: {}", self.preset_shuffle);
    }

    /// Cycle to the next preset using the shuffled order if active.
    ///
    /// When preset_shuffle is active and preset_shuffle_order is populated,
    /// advances through the shuffled order. Falls back to standard cycle_preset()
    /// when shuffle is inactive or order is empty.
    /// Also resets last_preset_advance to prevent immediate re-trigger.
    pub fn cycle_preset_with_shuffle(&mut self) {
        if self.preset_shuffle && !self.preset_shuffle_order.is_empty() {
            let order = &self.preset_shuffle_order;
            let current_pos = order
                .iter()
                .position(|&idx| idx == self.current_preset)
                .unwrap_or(0);
            let next_pos = (current_pos + 1) % order.len();
            self.current_preset = order[next_pos];
        } else {
            self.cycle_preset();
        }
        self.last_preset_advance = Instant::now();
    }

    /// Cycle to the previous preset using the shuffled order if active.
    ///
    /// When preset_shuffle is active and preset_shuffle_order is populated,
    /// goes backwards through the shuffled order. Falls back to sequential
    /// wrapping when shuffle is inactive or order is empty.
    pub fn cycle_preset_prev_with_shuffle(&mut self) {
        if self.preset_shuffle && !self.preset_shuffle_order.is_empty() {
            let order = &self.preset_shuffle_order;
            let current_pos = order
                .iter()
                .position(|&idx| idx == self.current_preset)
                .unwrap_or(0);
            let prev_pos = (current_pos as i32 - 1 + order.len() as i32) as usize % order.len();
            self.current_preset = order[prev_pos];
        } else {
            if self.current_preset > 0 {
                self.current_preset -= 1;
            } else {
                self.current_preset = self.total_presets.saturating_sub(1);
            }
        }
        self.last_preset_advance = Instant::now();
    }

    /// Cycle info bar mode: Minimal → Full → Hidden → Minimal
    pub fn cycle_info_mode(&mut self) {
        self.info_mode = match self.info_mode {
            InfoBarMode::Minimal => InfoBarMode::Full,
            InfoBarMode::Full => InfoBarMode::Hidden,
            InfoBarMode::Hidden => InfoBarMode::Minimal,
        };
        tracing::info!("Info bar mode: {:?}", self.info_mode);
    }

    /// Check if the application is in a visualizing state.
    ///
    /// Returns true if in Playing or Paused state, or in demo mode.
    /// Used to determine if FFT data should be rendered.
    pub fn is_visualizing(&self) -> bool {
        matches!(self.app_state, AppState::Playing | AppState::Paused) || self.is_demo
    }

    pub fn set_playlist(&mut self, files: Vec<String>) {
        self.playlist = files;
        self.current_track_index = 0;
    }

    pub fn has_playlist(&self) -> bool {
        !self.playlist.is_empty()
    }

    /// Get the actual playlist index, resolving through shuffle order if active.
    ///
    /// When shuffle is active and shuffle_order is populated, maps the logical
    /// `current_track_index` to the shuffled playlist position.
    fn actual_track_index(&self) -> usize {
        if self.shuffle
            && !self.shuffle_order.is_empty()
            && self.current_track_index < self.shuffle_order.len()
        {
            self.shuffle_order[self.current_track_index]
        } else {
            self.current_track_index
        }
    }

    /// Toggle shuffle mode on/off.
    ///
    /// When toggling ON: generates a random permutation of playlist indices
    /// using Fisher-Yates shuffle via `thread_rng()`. Does NOT modify
    /// `current_track_index` — the mapping is handled by `actual_track_index()`.
    /// When toggling OFF: clears the shuffle order, restoring sequential playback.
    pub fn toggle_shuffle(&mut self) {
        if self.shuffle {
            // Turn off shuffle
            self.shuffle = false;
            self.shuffle_order.clear();
        } else {
            // Turn on shuffle — generate random permutation
            self.shuffle = true;
            let len = self.playlist.len();
            self.shuffle_order = (0..len).collect();
            if len > 0 {
                self.shuffle_order.shuffle(&mut rand::thread_rng());
            }
        }
    }

    /// Cycle repeat mode: Off → RepeatAll → RepeatOne → Off
    pub fn cycle_repeat(&mut self) {
        self.repeat_mode = match self.repeat_mode {
            RepeatMode::Off => RepeatMode::RepeatAll,
            RepeatMode::RepeatAll => RepeatMode::RepeatOne,
            RepeatMode::RepeatOne => RepeatMode::Off,
        };
    }

    /// Advance to the next track, respecting shuffle and repeat modes.
    ///
    /// - `RepeatOne`: returns the current track without advancing index
    /// - `RepeatOff` at end of playlist: returns `None` (stops auto-advance)
    /// - `RepeatAll`: wraps around to the first track
    /// - Shuffle: uses `actual_track_index()` to resolve shuffled playlist position
    pub fn next_track(&mut self) -> Option<String> {
        if self.playlist.is_empty() {
            return None;
        }

        self.last_prev_tap = None;

        // RepeatOne: replay current track without advancing
        if self.repeat_mode == RepeatMode::RepeatOne {
            self.elapsed = Duration::ZERO;
            return Some(self.playlist[self.actual_track_index()].clone());
        }

        // Check if at end of playlist
        let is_last = self.current_track_index >= self.playlist.len() - 1;

        if is_last && self.repeat_mode == RepeatMode::Off {
            // Stop at end — don't advance, signal stop
            return None;
        }

        // Advance (wraps for RepeatAll via modulo)
        self.current_track_index = (self.current_track_index + 1) % self.playlist.len();
        self.elapsed = Duration::ZERO;
        Some(self.playlist[self.actual_track_index()].clone())
    }

    /// Selects the current or previous playlist track; a quick double-tap moves backward one track.
    ///
    /// If the playlist is empty, no selection is made.
    ///
    /// # Returns
    ///
    /// `Some(track)` with the selected track filename, or `None` if the playlist is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// # use std::time::Duration;
    /// use t_viz::engine::EngineState;
    /// let mut state = EngineState::new();
    /// state.set_playlist(vec![ "a.mp3".into(), "b.mp3".into(), "c.mp3".into() ]);
    ///
    /// // Single tap: returns current track (index 0) and does not change index.
    /// let t1 = state.previous_track().unwrap();
    /// assert_eq!(t1, "a.mp3");
    /// assert_eq!(state.current_track_index, 0);
    ///
    /// // Quick second tap (double-tap) within 500ms moves backward only if index > 0.
    /// // At index 0, double-tap leaves index unchanged.
    /// let t2 = state.previous_track().unwrap();
    /// assert_eq!(t2, "a.mp3");
    /// assert_eq!(state.current_track_index, 0);
    ///
    /// // Move to index 1 and simulate double-tap behavior by calling twice quickly.
    /// state.current_track_index = 1;
    /// state.last_prev_tap = None; // Reset to treat as fresh tap
    /// let first = state.previous_track().unwrap(); // fresh tap: returns current
    /// assert_eq!(first, "b.mp3");
    /// let second = state.previous_track().unwrap(); // quick second tap: moves to 0
    /// assert_eq!(second, "a.mp3");
    /// assert_eq!(state.current_track_index, 0);
    /// ```
    pub fn previous_track(&mut self) -> Option<String> {
        if self.playlist.is_empty() {
            return None;
        }

        let now = Instant::now();
        let is_double_tap = self
            .last_prev_tap
            .map(|t| now.duration_since(t).as_millis() < 500)
            .unwrap_or(false);

        self.last_prev_tap = Some(now);

        if is_double_tap {
            if self.current_track_index > 0 {
                self.current_track_index -= 1;
            }
        }
        self.elapsed = Duration::ZERO;
        Some(self.playlist[self.current_track_index].clone())
    }
}

impl Default for EngineState {
    /// Constructs a default EngineState configured for the application's initial loading state.
    ///
    /// The returned instance uses the standard startup defaults for presets, playlist, timing, shuffle, and repeat behavior.
    ///
    /// # Examples
    ///
    /// ```
    /// use t_viz::engine::{EngineState, AppState};
    /// let state = EngineState::default();
    /// assert_eq!(state.app_state, AppState::Loading);
    /// ```
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_previous_track_navigation() {
        let mut state = EngineState::new();
        state.set_playlist(vec![
            "track1.mp3".to_string(),
            "track2.mp3".to_string(),
            "track3.mp3".to_string(),
        ]);

        // Start at track 0 (track1)
        assert_eq!(state.current_track_index, 0);

        // Single tap at index 0 returns current track
        let res = state.previous_track();
        assert_eq!(res, Some("track1.mp3".to_string()));
        assert_eq!(state.current_track_index, 0);

        // Double tap (simulate within 500ms by using the last_prev_tap we just set)
        // Since we are at index 0, it should stay at index 0 (no wrap-around)
        let res2 = state.previous_track();
        assert_eq!(res2, Some("track1.mp3".to_string()));
        assert_eq!(state.current_track_index, 0);

        // Move to index 1 (track2)
        state.current_track_index = 1;
        // Set last_prev_tap to None to simulate first tap
        state.last_prev_tap = None;

        // Single tap at index 1 returns track2
        let res3 = state.previous_track();
        assert_eq!(res3, Some("track2.mp3".to_string()));
        assert_eq!(state.current_track_index, 1);

        // Double tap at index 1 goes to index 0 (track1)
        let res4 = state.previous_track();
        assert_eq!(res4, Some("track1.mp3".to_string()));
        assert_eq!(state.current_track_index, 0);
    }
}
