//! Warns that Steam may need a restart after compatibility tools were
//! installed into it while it is running.

use std::io::IsTerminal;

use libprotonup::apps::{self, App, AppInstallations};
use libprotonup::constants::STEAM_RESTART_WARNING;

const BOLD_RED: &str = "\x1b[1;31m";
const RESET: &str = "\x1b[0m";

/// The warning line, wrapped in bold red ANSI codes when `color` is true.
pub(crate) fn format_warning(color: bool) -> String {
    if color {
        format!("{BOLD_RED}{STEAM_RESTART_WARNING}{RESET}")
    } else {
        STEAM_RESTART_WARNING.to_string()
    }
}

/// Whether ANSI color should be used on stderr.
///
/// Disabled when stderr is not a terminal or `NO_COLOR` is set
/// (see <https://no-color.org>).
fn color_enabled() -> bool {
    std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
}

/// Whether any of the install targets is a Steam installation.
pub(crate) fn targets_steam(targets: &[AppInstallations]) -> bool {
    targets.iter().any(|target| target.as_app() == App::Steam)
}

/// Prints the restart warning to stderr if tools were installed into Steam
/// and Steam is currently running.
pub(crate) fn warn_if_steam_running(targets: &[AppInstallations]) {
    if targets_steam(targets) && apps::detect_steam_running() {
        eprintln!("{}", format_warning(color_enabled()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_warning_is_the_shared_text() {
        assert_eq!(format_warning(false), STEAM_RESTART_WARNING);
    }

    #[test]
    fn colored_warning_is_bold_red() {
        assert_eq!(
            format_warning(true),
            format!("\x1b[1;31m{STEAM_RESTART_WARNING}\x1b[0m")
        );
    }

    #[test]
    fn targets_steam_matches_native_and_flatpak_only() {
        assert!(targets_steam(&[AppInstallations::Steam]));
        assert!(targets_steam(&[AppInstallations::SteamFlatpak]));
        assert!(targets_steam(&[
            AppInstallations::Lutris,
            AppInstallations::SteamFlatpak
        ]));
        assert!(!targets_steam(&[
            AppInstallations::Lutris,
            AppInstallations::LutrisFlatpak
        ]));
        assert!(!targets_steam(&[AppInstallations::Custom(
            "/home/user/.steam/steam/compatibilitytools.d".into()
        )]));
        assert!(!targets_steam(&[]));
    }
}
