use crate::controls::input::KeyboardInput;

/// RAII guard for terminal state (raw mode + alternate screen).
/// Restores the terminal on Drop — runs on normal exit, early return, and panic unwinding.
pub struct TerminalGuard;

impl TerminalGuard {
    /// Set up the terminal for visualization mode.
    /// Calls KeyboardInput::setup() to enable raw mode and alternate screen.
    pub fn new() -> Result<Self, String> {
        KeyboardInput::setup()?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        KeyboardInput::cleanup();
    }
}
