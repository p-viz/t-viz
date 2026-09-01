use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers, MediaKeyCode};
use std::time::Duration;

/// Keyboard event types supported by the application.
#[derive(Debug, PartialEq)]
pub enum KeyEvent {
    PlayPause,
    Stop,
    Quit,
    SeekForward,
    SeekBackward,
    NextTrack,
    PreviousTrack,
    VolumeUp,
    VolumeDown,
    ToggleInfo,
    ToggleShuffle,
    ToggleRepeat,
    PresetLock,
    PresetShuffle,
    PresetPrev,
    PresetNext,
}

/// Handles keyboard input via crossterm event polling.
///
/// Provides setup/cleanup for crossterm raw mode and alternate screen,
/// and a poll() method that maps key presses to KeyEvent variants.
pub struct KeyboardInput {
    poll_timeout: Duration,
    pub last_resize: Option<(u16, u16)>,
}

impl KeyboardInput {
    /// Create a new KeyboardInput with non-blocking event polling.
    pub fn new() -> Self {
        Self {
            poll_timeout: Duration::ZERO,
            last_resize: None,
        }
    }

    /// Poll for a keyboard event. Returns None if no event available.
    ///
    /// Uses crossterm's event::poll() with 0ms timeout for non-blocking polling.
    /// Only processes KeyEventKind::Press events (ignores releases/repeats).
    /// Modifier-only presses (Shift, Ctrl, Alt) are ignored.
    pub fn poll(&mut self) -> Option<KeyEvent> {
        self.last_resize = None;
        if event::poll(self.poll_timeout).unwrap_or(false) {
            match event::read() {
                Ok(Event::Key(key_event)) => {
                    if key_event.kind == KeyEventKind::Press {
                        return self.map_key(key_event.code, key_event.modifiers);
                    }
                }
                Ok(Event::Resize(cols, rows)) => {
                    self.last_resize = Some((cols, rows));
                }
                _ => {}
            }
        }
        None
    }

    /// Map a key code to a KeyEvent variant.
    /// When adding mappings with the SHIFT for example,
    /// (KeyCode::Char('s'), KeyModifiers::SHIFT) does not get picked up by the app as PresetShuffle, however, (KeyCode::Char('S'), KeyModifiers::SHIFT) does
    /// (KeyCode::Char('s'), KeyModifiers::NONE) => Some(KeyEvent::ToggleShuffle) continues to work as expceted and applies shuffle to audio
    /// Keyboard mapping now follows the same pattern for both Audio and Presets just using the uppercase output with SHIFT modifier for presets
    /// s for audio shuffle is (KeyCode::Char('s'), KeyModifiers::NONE) ad S for preset shuffle is (KeyCode::Char('S'), KeyModifiers::SHIFT)
    /// In essence quit, info and audio commands will use lowercase characters and preset commands will use uppercase characters
    /// Special character may differ by keyoard layout, this system is UK layout so [ becomes { which is what the mappings follow
    /// Key mappings:
    /// - 'p' / Media Play/Pause → PlayPause
    /// - '-' / Media LowerVolume → VolumeDown
    /// - '=' / '+' / Media RaiseVolume → VolumeUp
    /// - 'r' → ToggleRepeat, 'R' → PresetRepeat
    /// - 's' → ToggleShuffle, 'S' → PresetShuffle
    /// - '[' → SeekBackward, '{' → PresetPrev
    /// - ']' → SeekForward, '}' → PresetNext
    /// - 'n' / Media TrackNext → NextTrack
    /// - 'b' / Media TrackPrevious → PreviousTrack
    /// - 'q' → Quit, 'Ctrl-c' → Quit
    fn map_key(&self, code: KeyCode, modifiers: KeyModifiers) -> Option<KeyEvent> {
        match (code, modifiers) {
            // PlayPause for audio
            (KeyCode::Char('p'), KeyModifiers::NONE) => Some(KeyEvent::PlayPause),
            (KeyCode::Media(MediaKeyCode::PlayPause), _) => Some(KeyEvent::PlayPause),
            (KeyCode::Media(MediaKeyCode::Play), _) => Some(KeyEvent::PlayPause),
            (KeyCode::Media(MediaKeyCode::Pause), _) => Some(KeyEvent::PlayPause),
            (KeyCode::Media(MediaKeyCode::Stop), _) => Some(KeyEvent::Stop),

            // Volume controls (- / _ / LowerVolume -> VolumeDown, = / + / RaiseVolume -> VolumeUp)
            (KeyCode::Char('-'), KeyModifiers::NONE) => Some(KeyEvent::VolumeDown),
            (KeyCode::Char('_'), _) => Some(KeyEvent::VolumeDown),
            (KeyCode::Media(MediaKeyCode::LowerVolume), _) => Some(KeyEvent::VolumeDown),
            (KeyCode::Char('='), KeyModifiers::NONE) => Some(KeyEvent::VolumeUp),
            (KeyCode::Char('+'), _) => Some(KeyEvent::VolumeUp),
            (KeyCode::Media(MediaKeyCode::RaiseVolume), _) => Some(KeyEvent::VolumeUp),

            // Audio shuffle (PRES-03) — remapped from 'z' to 's'
            (KeyCode::Char('s'), KeyModifiers::NONE) => Some(KeyEvent::ToggleShuffle),
            // Quit mapped to q and ctrl-c
            (KeyCode::Char('q'), KeyModifiers::NONE) => Some(KeyEvent::Quit),
            (KeyCode::Char('c'), KeyModifiers::CONTROL) => Some(KeyEvent::Quit),
            // Seek controls (AUDIO-04) keeping Right and Left for now but expect to remove on the future to reduce number of controls
            (KeyCode::Right, KeyModifiers::NONE) => Some(KeyEvent::SeekForward),
            (KeyCode::Left, KeyModifiers::NONE) => Some(KeyEvent::SeekBackward),
            (KeyCode::Char(']'), KeyModifiers::NONE) => Some(KeyEvent::SeekForward),
            (KeyCode::Char('['), KeyModifiers::NONE) => Some(KeyEvent::SeekBackward),
            // Playlist navigation (PLAY-03)
            (KeyCode::Char('n'), KeyModifiers::NONE) => Some(KeyEvent::NextTrack),
            (KeyCode::Media(MediaKeyCode::TrackNext), _) => Some(KeyEvent::NextTrack),
            (KeyCode::Media(MediaKeyCode::FastForward), _) => Some(KeyEvent::NextTrack),
            (KeyCode::Char('b'), KeyModifiers::NONE) => Some(KeyEvent::PreviousTrack),
            (KeyCode::Media(MediaKeyCode::TrackPrevious), _) => Some(KeyEvent::PreviousTrack),
            (KeyCode::Media(MediaKeyCode::Rewind), _) => Some(KeyEvent::PreviousTrack),
            // Info bar toggle (INFO-02) i
            (KeyCode::Char('i'), KeyModifiers::NONE) => Some(KeyEvent::ToggleInfo),
            // Repeat cycle (REPEAT-01)
            (KeyCode::Char('r'), KeyModifiers::NONE) => Some(KeyEvent::ToggleRepeat),
            // Preset lock (PRES-02) R
            // Match regardless of modifier — consistent with other preset controls
            (KeyCode::Char('R'), _) => Some(KeyEvent::PresetLock),
            // Preset shuffle (PRES-03) S
            (KeyCode::Char('S'), _) => Some(KeyEvent::PresetShuffle),
            // Preset prev (PRES-03) {
            // Match regardless of modifier — WSL2 terminals may not report SHIFT
            // when the shifted character itself is delivered (e.g. '{' from Shift+[)
            (KeyCode::Char('{'), _) => Some(KeyEvent::PresetPrev),
            // Preset next (PRES-03) }
            (KeyCode::Char('}'), _) => Some(KeyEvent::PresetNext),
            _ => None,
        }
    }

    /// Setup crossterm: enter raw mode and alternate screen.
    ///
    /// Disables terminal echo and switches to alternate screen buffer
    /// for clean visualization rendering.
    pub fn setup() -> Result<(), String> {
        use crossterm::cursor::Hide;
        use crossterm::execute;
        use crossterm::terminal::{DisableLineWrap, EnterAlternateScreen, enable_raw_mode};

        enable_raw_mode().map_err(|e| e.to_string())?;
        execute!(
            std::io::stdout(),
            EnterAlternateScreen,
            Hide,
            DisableLineWrap
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Cleanup crossterm: restore terminal to original state.
    ///
    /// Leaves alternate screen, disables raw mode, and shows cursor.
    /// Should be called on exit (or via TerminalGuard Drop).
    pub fn cleanup() {
        use crossterm::cursor::Show;
        use crossterm::execute;
        use crossterm::terminal::{EnableLineWrap, LeaveAlternateScreen, disable_raw_mode};

        let _ = execute!(
            std::io::stdout(),
            LeaveAlternateScreen,
            Show,
            EnableLineWrap,
        );
        let _ = disable_raw_mode();
    }
}

impl Default for KeyboardInput {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_event_types_exist() {
        assert!(matches!(KeyEvent::Quit, KeyEvent::Quit));
        assert!(matches!(KeyEvent::PlayPause, KeyEvent::PlayPause));
        assert!(matches!(KeyEvent::Stop, KeyEvent::Stop));
        assert!(matches!(KeyEvent::SeekForward, KeyEvent::SeekForward));
        assert!(matches!(KeyEvent::SeekBackward, KeyEvent::SeekBackward));
        assert!(matches!(KeyEvent::NextTrack, KeyEvent::NextTrack));
        assert!(matches!(KeyEvent::PreviousTrack, KeyEvent::PreviousTrack));
        assert!(matches!(KeyEvent::VolumeUp, KeyEvent::VolumeUp));
        assert!(matches!(KeyEvent::VolumeDown, KeyEvent::VolumeDown));
        assert!(matches!(KeyEvent::ToggleInfo, KeyEvent::ToggleInfo));
        assert!(matches!(KeyEvent::ToggleShuffle, KeyEvent::ToggleShuffle));
        assert!(matches!(KeyEvent::ToggleRepeat, KeyEvent::ToggleRepeat));
        assert!(matches!(KeyEvent::PresetLock, KeyEvent::PresetLock));
        assert!(matches!(KeyEvent::PresetShuffle, KeyEvent::PresetShuffle));
        assert!(matches!(KeyEvent::PresetPrev, KeyEvent::PresetPrev));
        assert!(matches!(KeyEvent::PresetNext, KeyEvent::PresetNext));
    }

    #[test]
    fn test_map_key_play_pause() {
        let input = KeyboardInput::new();
        assert_eq!(
            input.map_key(KeyCode::Char('p'), KeyModifiers::NONE),
            Some(KeyEvent::PlayPause)
        );
        assert_eq!(
            input.map_key(KeyCode::Media(MediaKeyCode::PlayPause), KeyModifiers::NONE),
            Some(KeyEvent::PlayPause)
        );
        assert_eq!(
            input.map_key(KeyCode::Media(MediaKeyCode::Play), KeyModifiers::NONE),
            Some(KeyEvent::PlayPause)
        );
        assert_eq!(
            input.map_key(KeyCode::Media(MediaKeyCode::Pause), KeyModifiers::NONE),
            Some(KeyEvent::PlayPause)
        );
        assert_eq!(
            input.map_key(KeyCode::Media(MediaKeyCode::Stop), KeyModifiers::NONE),
            Some(KeyEvent::Stop)
        );
    }

    #[test]
    fn test_map_key_volume() {
        let input = KeyboardInput::new();
        assert_eq!(
            input.map_key(KeyCode::Char('-'), KeyModifiers::NONE),
            Some(KeyEvent::VolumeDown)
        );
        assert_eq!(
            input.map_key(KeyCode::Char('_'), KeyModifiers::SHIFT),
            Some(KeyEvent::VolumeDown)
        );
        assert_eq!(
            input.map_key(
                KeyCode::Media(MediaKeyCode::LowerVolume),
                KeyModifiers::NONE
            ),
            Some(KeyEvent::VolumeDown)
        );
        assert_eq!(
            input.map_key(KeyCode::Char('='), KeyModifiers::NONE),
            Some(KeyEvent::VolumeUp)
        );
        assert_eq!(
            input.map_key(KeyCode::Char('+'), KeyModifiers::SHIFT),
            Some(KeyEvent::VolumeUp)
        );
        assert_eq!(
            input.map_key(
                KeyCode::Media(MediaKeyCode::RaiseVolume),
                KeyModifiers::NONE
            ),
            Some(KeyEvent::VolumeUp)
        );
    }

    #[test]
    fn test_map_key_track_skip() {
        let input = KeyboardInput::new();
        assert_eq!(
            input.map_key(KeyCode::Char('n'), KeyModifiers::NONE),
            Some(KeyEvent::NextTrack)
        );
        assert_eq!(
            input.map_key(KeyCode::Media(MediaKeyCode::TrackNext), KeyModifiers::NONE),
            Some(KeyEvent::NextTrack)
        );
        assert_eq!(
            input.map_key(KeyCode::Char('b'), KeyModifiers::NONE),
            Some(KeyEvent::PreviousTrack)
        );
        assert_eq!(
            input.map_key(
                KeyCode::Media(MediaKeyCode::TrackPrevious),
                KeyModifiers::NONE
            ),
            Some(KeyEvent::PreviousTrack)
        );
    }

    #[test]
    fn test_map_key_quit() {
        let input = KeyboardInput::new();
        assert_eq!(
            input.map_key(KeyCode::Char('q'), KeyModifiers::NONE),
            Some(KeyEvent::Quit)
        );
    }

    #[test]
    fn test_map_key_unmapped() {
        let input = KeyboardInput::new();
        assert_eq!(input.map_key(KeyCode::Char('z'), KeyModifiers::NONE), None);
    }
}
