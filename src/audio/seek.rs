use std::time::Duration;

/// Error types for seek operations.
#[derive(Debug)]
pub enum SeekError {
    /// Target position is beyond the total duration.
    InvalidPosition,
    /// Decoder/format error during seek.
    DecodeError(String),
    /// Format does not support seeking.
    UnsupportedSeek,
}

impl std::fmt::Display for SeekError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SeekError::InvalidPosition => write!(f, "seek position beyond total duration"),
            SeekError::DecodeError(msg) => write!(f, "decode error during seek: {}", msg),
            SeekError::UnsupportedSeek => write!(f, "format does not support seeking"),
        }
    }
}

impl std::error::Error for SeekError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        None
    }
}

/// Target position for audio seeking.
pub struct SeekTarget {
    pub position: Duration,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_seek_target_construction() {
        let target = SeekTarget {
            position: Duration::from_secs(30),
        };
        assert_eq!(target.position, Duration::from_secs(30));
    }

    #[test]
    fn test_seek_target_zero() {
        let target = SeekTarget {
            position: Duration::ZERO,
        };
        assert_eq!(target.position, Duration::ZERO);
    }

    #[test]
    fn test_seek_target_large() {
        let target = SeekTarget {
            position: Duration::from_secs(999_999),
        };
        assert_eq!(target.position, Duration::from_secs(999_999));
    }

    #[test]
    fn test_seek_target_millis() {
        let target = SeekTarget {
            position: Duration::from_millis(1500),
        };
        assert_eq!(target.position, Duration::from_secs_f64(1.5));
    }
}

