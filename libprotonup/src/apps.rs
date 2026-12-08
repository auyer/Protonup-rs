use arcstr::ArcStr;
use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{fmt, str::FromStr};

use crate::sources::ToolType;
use crate::utils;
use crate::{
    constants,
    files::{self, list_folders_in_path},
    sources::CompatTool,
};

/// App defines all app specific functions
#[derive(Debug, PartialEq, Eq, Clone, Deserialize, Serialize)]
pub enum App {
    Steam,
    Lutris,
    /// Custom app used for user provided path
    Custom(String),
    // TODO:  HeroicGamesLauncher,
}

/// APP_VARIANTS is a shorthand to all app variants
pub static APP_VARIANTS: &[App] = &[App::Steam, App::Lutris];

impl fmt::Display for App {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Self::Steam => write!(f, "Steam"),
            Self::Lutris => write!(f, "Lutris"),
            Self::Custom(_) => write!(f, "Custom"),
        }
    }
}

impl App {
    /// Parses a string into an App variant.
    /// - "steam" (case-insensitive) -> App::Steam
    /// - "lutris" (case-insensitive) -> App::Lutris
    /// - Any other string -> App::Custom(path)
    pub fn from_str_or_path(s: &str) -> App {
        match s.to_lowercase().as_str() {
            "steam" => App::Steam,
            "lutris" => App::Lutris,
            // default is a path. Should not do to_lowercase to the path
            _ => App::Custom(s.to_string()),
        }
    }
}

impl FromStr for App {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::from_str_or_path(s))
    }
}

impl App {
    /// Returns the default compatibility tool for the App
    pub fn default_compatibility_tool(&self) -> CompatTool {
        match self {
            // TODO: this could fail if the default apps change
            Self::Steam => CompatTool::from_str(constants::DEFAULT_STEAM_TOOL).unwrap(),
            Self::Lutris => CompatTool::from_str(constants::DEFAULT_LUTRIS_TOOL).unwrap(),
            Self::Custom(_) => CompatTool::from_str(constants::DEFAULT_STEAM_TOOL).unwrap(),
        }
    }

    /// Returns the variantst of AppInstallations corresponding to the App
    pub fn app_installations(&self) -> Vec<AppInstallations> {
        match self {
            Self::Steam => vec![AppInstallations::Steam, AppInstallations::SteamFlatpak],
            Self::Lutris => vec![AppInstallations::Lutris, AppInstallations::LutrisFlatpak],
            Self::Custom(path) => vec![AppInstallations::Custom(path.clone())],
        }
    }

    /// Checks the versions (Native vs Flatpak) of the App that are installed
    pub async fn detect_installation_method(&self) -> Vec<AppInstallations> {
        match self {
            Self::Steam => {
                detect_installations(&[AppInstallations::Steam, AppInstallations::SteamFlatpak])
                    .await
            }
            Self::Lutris => {
                detect_installations(&[AppInstallations::Lutris, AppInstallations::LutrisFlatpak])
                    .await
            }
            Self::Custom(path) => {
                detect_installations(&[AppInstallations::Custom(path.clone())]).await
            }
        }
    }

    pub fn list_subfolders(&self) -> Option<Vec<&str>> {
        match self {
            App::Steam => None,
            App::Lutris => Some(vec!["runners/wine", "runtime"]),
            App::Custom(_) => None,
        }
    }

    // returns the subfolder from the App base path if the app and tool requires it,
    // or an empty string if not required
    pub fn subfolder_for_tool(&self, compat_tool: &CompatTool) -> &str {
        match self {
            App::Steam => "",
            App::Lutris => match compat_tool.tool_type {
                ToolType::WineBased => "runners/wine",
                ToolType::Runtime => "runtime",
            },
            App::Custom(_) => "",
        }
    }
}

#[derive(Default, Debug, PartialEq, Eq, Clone)]
pub enum AppInstallations {
    #[default]
    Steam,
    SteamFlatpak,
    Lutris,
    LutrisFlatpak,
    Custom(String),
}

impl fmt::Display for AppInstallations {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Steam => write!(f, "Steam \"Native\""),
            Self::SteamFlatpak => write!(f, "Steam Flatpak"),
            Self::Lutris => write!(f, "Lutris \"Native\""),
            Self::LutrisFlatpak => write!(f, "Lutris Flatpak"),
            Self::Custom(path) => write!(f, "Custom: {path}"),
        }
    }
}

impl AppInstallations {
    /// creates a custom AppInstallation for custom user provided install folder
    pub fn new_custom_app_install(install_path: String) -> AppInstallations {
        AppInstallations::Custom(install_path)
    }

    /// combines the path for the app, requirements for the tool
    pub fn installation_dir(&self, compat_tool: &CompatTool) -> Option<PathBuf> {
        let mut path = PathBuf::from(self.default_install_dir().as_str());
        path.push(self.as_app().subfolder_for_tool(compat_tool));
        utils::expand_tilde(path)
    }

    /// Default directory that wine is extracted to
    pub fn default_install_dir(&self) -> ArcStr {
        match self {
            Self::Steam => {
                arcstr::ArcStr::from(format!("{}compatibilitytools.d/", self.app_base_dir()))
            }
            Self::SteamFlatpak => {
                arcstr::ArcStr::from(format!("{}compatibilitytools.d/", self.app_base_dir()))
            }
            Self::Lutris => self.app_base_dir(),
            Self::LutrisFlatpak => self.app_base_dir(),
            Self::Custom(path) => arcstr::ArcStr::from(path),
        }
    }

    /// The app root folder
    pub fn app_base_dir(&self) -> ArcStr {
        match self {
            Self::Steam => arcstr::literal!("~/.steam/steam/"),
            Self::SteamFlatpak => {
                arcstr::literal!("~/.var/app/com.valvesoftware.Steam/data/Steam/")
            }
            Self::Lutris => arcstr::literal!("~/.local/share/lutris/"),
            Self::LutrisFlatpak => arcstr::literal!("~/.var/app/net.lutris.Lutris/data/lutris/"),
            Self::Custom(path) => arcstr::ArcStr::from(path),
        }
    }

    /// Get a list of the currently installed wine versions
    pub async fn list_installed_versions(&self) -> Result<Vec<files::Folder>, anyhow::Error> {
        let base_dir = self.default_install_dir().to_string();
        match self.as_app().list_subfolders() {
            Some(sub_folders) => {
                let mut versions = Vec::new();
                for sub_folder in sub_folders {
                    let path = PathBuf::from(&base_dir).join(sub_folder);
                    let folders = list_folders_in_path(&path).await?;
                    let folders_with_path = folders
                        .into_iter()
                        .map(|folder| files::Folder((path.clone(), folder)))
                        .collect::<Vec<files::Folder>>();
                    versions.extend(folders_with_path);
                }
                Ok(versions)
            }
            None => {
                let path = PathBuf::from(&base_dir);
                let folders = list_folders_in_path(&path).await?;
                Ok(folders
                    .into_iter()
                    .map(|folder| files::Folder((PathBuf::from(&path).clone(), folder)))
                    .collect::<Vec<files::Folder>>())
            }
        }
    }

    /// Returns the base App
    pub fn as_app(&self) -> App {
        match self {
            Self::Steam | Self::SteamFlatpak => App::Steam,
            Self::Lutris | Self::LutrisFlatpak => App::Lutris,
            Self::Custom(path) => App::Custom(path.to_owned()),
        }
    }
}

/// list_installed_apps returns a vector of App variants that are installed
pub async fn list_installed_apps() -> Vec<AppInstallations> {
    detect_installations(APP_INSTALLATIONS_VARIANTS).await
}

/// detect_installations returns a vector of App variants that are detected
async fn detect_installations(app_installations: &[AppInstallations]) -> Vec<AppInstallations> {
    stream::iter(app_installations)
        .filter_map(|app| async move {
            if files::check_if_exists(&PathBuf::from(app.app_base_dir().as_str())).await {
                Some(app.clone())
            } else {
                None
            }
        })
        .map(|app| app.clone())
        .collect()
        .await
}

/// APP_INSTALLATIONS_VARIANTS contains the subset of variants of the App enum that are actual apps
pub static APP_INSTALLATIONS_VARIANTS: &[AppInstallations] = &[
    AppInstallations::Steam,
    AppInstallations::SteamFlatpak,
    AppInstallations::Lutris,
    AppInstallations::LutrisFlatpak,
];

/// Process name (as reported by `/proc/<pid>/comm`) of the Steam client.
const STEAM_PROCESS_NAME: &str = "steam";

/// Returns true if a Steam client process is currently running.
///
/// Scans `/proc/<pid>/comm` for a process named exactly `steam`. This detects
/// both native and Flatpak Steam, since sandboxed processes are visible in the
/// host's `/proc`. Helper processes like `steamwebhelper` are not matched.
/// Any read error is treated as "not running".
pub fn detect_steam_running() -> bool {
    detect_steam_running_in(Path::new("/proc"))
}

/// Same as [`detect_steam_running`], scanning a custom `/proc`-like root.
fn detect_steam_running_in(proc_root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return false;
    };

    entries.flatten().any(|entry| {
        let is_pid = entry
            .file_name()
            .to_str()
            .is_some_and(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()));
        is_pid
            && std::fs::read_to_string(entry.path().join("comm"))
                .is_ok_and(|comm| comm.trim_end() == STEAM_PROCESS_NAME)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_process(root: &Path, pid: &str, comm: &str) {
        let dir = root.join(pid);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("comm"), format!("{comm}\n")).unwrap();
    }

    #[test]
    fn steam_running_detected() {
        let root = tempfile::tempdir().unwrap();
        fake_process(root.path(), "1", "systemd");
        fake_process(root.path(), "4242", "steam");
        assert!(detect_steam_running_in(root.path()));
    }

    #[test]
    fn steam_helpers_are_not_steam() {
        let root = tempfile::tempdir().unwrap();
        fake_process(root.path(), "10", "steamwebhelper");
        fake_process(root.path(), "11", "steam.sh");
        assert!(!detect_steam_running_in(root.path()));
    }

    #[test]
    fn non_pid_entries_and_missing_comm_are_ignored() {
        let root = tempfile::tempdir().unwrap();
        // A non-numeric entry named like a process must not count.
        fake_process(root.path(), "self", "steam");
        // A pid directory without a comm file.
        std::fs::create_dir_all(root.path().join("99")).unwrap();
        std::fs::write(root.path().join("uptime"), "1.0 1.0").unwrap();
        assert!(!detect_steam_running_in(root.path()));
    }

    #[test]
    fn missing_proc_root_is_not_running() {
        let root = tempfile::tempdir().unwrap();
        assert!(!detect_steam_running_in(&root.path().join("missing")));
    }

    #[test]
    fn detect_steam_running_does_not_panic() {
        let _ = detect_steam_running();
    }
}
