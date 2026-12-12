//! Marble and Ember (brand v3) terminal styling.
//!
//! Under the default `--color auto`, styling applies only to interactive TTY
//! text output (non-TTY streams, `TERM=dumb`, and `NO_COLOR` stay plain).
//! `--color always` forces ANSI styling on text output; `--color never`,
//! hooks, JSON, and SARIF always receive plain text with zero ANSI escapes.

use std::{
    env,
    ffi::OsStr,
    io::{self, IsTerminal},
};

use clap::ValueEnum;

const EMBER: &str = "\x1b[1;38;2;255;122;26m";
const MARBLE: &str = "\x1b[38;2;233;230;223m";
const MUTED: &str = "\x1b[38;2;139;139;147m";
const RESET: &str = "\x1b[0m";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub(crate) enum ColorChoice {
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Palette {
    enabled: bool,
}

impl Palette {
    pub(crate) const PLAIN: Self = Self { enabled: false };

    pub(crate) fn stdout(choice: ColorChoice) -> Self {
        Self::resolve(
            choice,
            io::stdout().is_terminal(),
            env::var_os("NO_COLOR").as_deref(),
            env::var_os("TERM").as_deref(),
        )
    }

    pub(crate) fn stderr(choice: ColorChoice) -> Self {
        Self::resolve(
            choice,
            io::stderr().is_terminal(),
            env::var_os("NO_COLOR").as_deref(),
            env::var_os("TERM").as_deref(),
        )
    }

    fn resolve(
        choice: ColorChoice,
        is_tty: bool,
        no_color: Option<&OsStr>,
        term: Option<&OsStr>,
    ) -> Self {
        let enabled = match choice {
            ColorChoice::Always => true,
            ColorChoice::Never => false,
            ColorChoice::Auto => is_tty && !non_empty(no_color) && term != Some(OsStr::new("dumb")),
        };
        Self { enabled }
    }

    pub(crate) fn ember(self, text: &str) -> String {
        self.paint(EMBER, text)
    }

    pub(crate) fn marble(self, text: &str) -> String {
        self.paint(MARBLE, text)
    }

    pub(crate) fn muted(self, text: &str) -> String {
        self.paint(MUTED, text)
    }

    pub(crate) fn label(self, label: &str) -> String {
        match label {
            "FAIL" => self.ember(label),
            "PASS" => self.marble(label),
            "WARN" | "UNVERIFIED" => self.muted(label),
            _ => label.to_owned(),
        }
    }

    fn paint(self, code: &str, text: &str) -> String {
        if self.enabled && !text.is_empty() {
            format!("{code}{text}{RESET}")
        } else {
            text.to_owned()
        }
    }
}

fn non_empty(value: Option<&OsStr>) -> bool {
    value.is_some_and(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_requires_tty_without_no_color_or_dumb_term() {
        let on = Palette { enabled: true };
        let off = Palette::PLAIN;
        assert_eq!(
            Palette::resolve(ColorChoice::Auto, true, None, Some(OsStr::new("xterm"))),
            on
        );
        assert_eq!(
            Palette::resolve(
                ColorChoice::Auto,
                true,
                Some(OsStr::new("")),
                Some(OsStr::new("xterm"))
            ),
            on
        );
        assert_eq!(
            Palette::resolve(ColorChoice::Auto, false, None, Some(OsStr::new("xterm"))),
            off
        );
        assert_eq!(
            Palette::resolve(
                ColorChoice::Auto,
                true,
                Some(OsStr::new("1")),
                Some(OsStr::new("xterm"))
            ),
            off
        );
        assert_eq!(
            Palette::resolve(ColorChoice::Auto, true, None, Some(OsStr::new("dumb"))),
            off
        );
        assert_eq!(
            Palette::resolve(
                ColorChoice::Always,
                false,
                Some(OsStr::new("1")),
                Some(OsStr::new("dumb"))
            ),
            on
        );
        assert_eq!(
            Palette::resolve(ColorChoice::Never, true, None, Some(OsStr::new("xterm"))),
            off
        );
    }

    #[test]
    fn palette_styles_marble_and_ember_tokens() {
        let on = Palette { enabled: true };
        assert_eq!(on.label("FAIL"), format!("{EMBER}FAIL{RESET}"));
        assert_eq!(on.label("PASS"), format!("{MARBLE}PASS{RESET}"));
        assert_eq!(on.label("WARN"), format!("{MUTED}WARN{RESET}"));
        assert_eq!(on.label("UNVERIFIED"), format!("{MUTED}UNVERIFIED{RESET}"));
        assert_eq!(on.label("OTHER"), "OTHER");
        assert_eq!(on.ember(""), "");
        assert_eq!(Palette::PLAIN.label("FAIL"), "FAIL");
        assert_eq!(Palette::PLAIN.marble("ok"), "ok");
        assert_eq!(Palette::PLAIN.muted("note"), "note");
    }
}
