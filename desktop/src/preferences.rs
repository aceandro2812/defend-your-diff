use std::{env, fs, io, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReplyMode {
    Record,
    #[default]
    Hybrid,
    Text,
}

impl ReplyMode {
    fn parse(value: &str) -> Self {
        match value.trim() {
            "record" => Self::Record,
            "text" => Self::Text,
            _ => Self::Hybrid,
        }
    }

    fn value(self) -> &'static str {
        match self {
            Self::Record => "record",
            Self::Hybrid => "hybrid",
            Self::Text => "text",
        }
    }

    fn path() -> io::Result<PathBuf> {
        env::var_os("LOCALAPPDATA")
            .map(|root| {
                PathBuf::from(root)
                    .join("DefendYourDiff")
                    .join("reply-mode")
            })
            .ok_or_else(|| io::Error::other("The Windows user settings folder is unavailable."))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(fs::read_to_string)
            .map(|mode| Self::parse(&mode))
            .unwrap_or_default()
    }

    pub fn save(self) -> io::Result<()> {
        let path = Self::path()?;
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| io::Error::other("Invalid settings path."))?,
        )?;
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temporary, self.value())?;
        let result = fs::rename(&temporary, path);
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }

    pub fn starts_recording(self) -> bool {
        self == Self::Record
    }

    pub fn allows_recording(self) -> bool {
        self != Self::Text
    }

    pub fn shows_editor(self, has_transcript: bool, typed_fallback: bool) -> bool {
        self != Self::Record || has_transcript || typed_fallback
    }
}

#[cfg(test)]
mod tests {
    use super::ReplyMode;

    #[test]
    fn reply_modes_round_trip_and_default_to_hybrid() {
        for mode in [ReplyMode::Record, ReplyMode::Hybrid, ReplyMode::Text] {
            assert_eq!(ReplyMode::parse(mode.value()), mode);
        }
        assert_eq!(ReplyMode::parse("invalid"), ReplyMode::Hybrid);
    }

    #[test]
    fn record_starts_automatically_and_defers_editor_until_transcript_or_fallback() {
        assert!(ReplyMode::Record.starts_recording());
        assert!(!ReplyMode::Hybrid.starts_recording());
        assert!(!ReplyMode::Text.starts_recording());
        assert!(!ReplyMode::Record.shows_editor(false, false));
        assert!(ReplyMode::Record.shows_editor(true, false));
        assert!(ReplyMode::Record.shows_editor(false, true));
        assert!(ReplyMode::Hybrid.shows_editor(false, false));
        assert!(ReplyMode::Hybrid.allows_recording());
        assert!(ReplyMode::Text.shows_editor(false, false));
        assert!(!ReplyMode::Text.allows_recording());
    }
}
