//! Reads the OS light/dark preference when the editor opens (T-044 D2). Main thread or a
//! helper thread only, never the audio thread.
//!
//! On Linux and the BSDs the setting is the XDG portal's `org.freedesktop.appearance
//! color-scheme`, read with `gdbus` (or `busctl`) as a child process with a deadline. A D-Bus
//! library would leave runtime threads running plugin code after the editor closes, which a
//! host that unloads the plugin library cannot survive. macOS and Windows use `dark-light`,
//! whose paths there are synchronous.

use instruments_params::Theme;

/// The OS preference, or `None` when it cannot be read.
pub(super) fn detect() -> Option<Theme> {
    platform::detect()
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use std::io::Read as _;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use instruments_params::Theme;

    /// How long one query may take before the child is killed.
    const DEADLINE: Duration = Duration::from_secs(1);
    const POLL: Duration = Duration::from_millis(10);

    const QUERIES: [&[&str]; 2] = [
        &[
            "gdbus",
            "call",
            "--session",
            "--timeout",
            "1",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.ReadOne",
            "org.freedesktop.appearance",
            "color-scheme",
        ],
        &[
            "busctl",
            "--user",
            "--timeout=1",
            "call",
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
            "ReadOne",
            "ss",
            "org.freedesktop.appearance",
            "color-scheme",
        ],
    ];

    pub(super) fn detect() -> Option<Theme> {
        QUERIES
            .iter()
            .find_map(|query| run(query).and_then(|out| super::parse_color_scheme(&out)))
    }

    /// Runs `argv` and returns its stdout if it exits successfully within the deadline.
    fn run(argv: &[&str]) -> Option<String> {
        let mut child = Command::new(argv[0])
            .args(&argv[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if start.elapsed() < DEADLINE => std::thread::sleep(POLL),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        };
        if !status.success() {
            return None;
        }
        // The reply is a few bytes and the child has exited, so this read does not block.
        let mut out = String::new();
        child.stdout.take()?.read_to_string(&mut out).ok()?;
        Some(out)
    }
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
mod platform {
    use instruments_params::Theme;

    pub(super) fn detect() -> Option<Theme> {
        match dark_light::detect().ok()? {
            dark_light::Mode::Dark => Some(Theme::Dark),
            dark_light::Mode::Light => Some(Theme::Light),
            dark_light::Mode::Unspecified => None,
        }
    }
}

/// Parses the portal's `color-scheme` reply as printed by `gdbus` (`(<uint32 1>,)`, older
/// portals `(<<uint32 1>>,)`) or `busctl` (`v u 1`): the value is the last number in the text.
/// 1 = prefer dark, 2 = prefer light, 0 = no preference (→ light).
#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
fn parse_color_scheme(reply: &str) -> Option<Theme> {
    let digits = reply
        .split(|c: char| !c.is_ascii_digit())
        .rfind(|part| !part.is_empty())?;
    match digits.parse::<u32>().ok()? {
        1 => Some(Theme::Dark),
        0 | 2 => Some(Theme::Light),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gdbus_and_busctl_replies() {
        assert_eq!(parse_color_scheme("(<uint32 1>,)\n"), Some(Theme::Dark));
        assert_eq!(parse_color_scheme("(<<uint32 1>>,)\n"), Some(Theme::Dark));
        assert_eq!(parse_color_scheme("(<uint32 2>,)\n"), Some(Theme::Light));
        assert_eq!(parse_color_scheme("(<uint32 0>,)\n"), Some(Theme::Light));
        assert_eq!(parse_color_scheme("v u 1\n"), Some(Theme::Dark));
        assert_eq!(parse_color_scheme("v u 2\n"), Some(Theme::Light));
    }

    #[test]
    fn rejects_unknown_or_empty_replies() {
        assert_eq!(parse_color_scheme("(<uint32 7>,)"), None);
        assert_eq!(parse_color_scheme(""), None);
        assert_eq!(parse_color_scheme("Error: no portal"), None);
    }
}
