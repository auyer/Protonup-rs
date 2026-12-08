use iced::task;
use iced::widget::button;
use iced::{Border, Color, Task};
use std::collections::HashSet;
use std::path::PathBuf;

use libprotonup::apps::{App, AppInstallations};
use libprotonup::files;
use libprotonup::sources::CompatTool;
use libprotonup::tool_variants::ToolVariantDetails;

use crate::download::DownloadPhase;
use crate::download_task;
use crate::message::{
    AppInstallationView, AppMode, GuiMode, InstalledTool, Message, QuickUpdateStatus,
    SelectionStep, ToolDownload,
};

use crate::LOGO_BYTES;

#[derive(Debug)]
pub(crate) struct ProtonupGui {
    pub detected_apps: Vec<AppInstallations>,
    pub scan_complete: bool,

    pub mode: GuiMode,
    pub selection_step: SelectionStep,

    pub available_tools: Vec<CompatTool>,
    pub selected_tool_indices: Vec<usize>,

    pub selected_tool: Option<CompatTool>,
    pub available_versions: Vec<libprotonup::downloads::Release>,
    pub selected_version_indices: Vec<usize>,

    /// Variants discovered from the selected release's assets, in display order.
    /// Empty unless the selected tool offers multiple asset variations.
    pub available_variants: Vec<ToolVariantDetails>,
    /// Index into [`Self::available_variants`] chosen by the user.
    pub selected_variant_index: Option<usize>,
    pub has_variant_tools: bool,
    pub app_installation: Option<AppInstallations>,

    pub already_installed_tools: Vec<ToolDownload>,
    pub force_reinstall_indices: Vec<usize>,

    pub download_started: bool,
    pub tools: Vec<ToolDownload>,
    pub global_phase: DownloadPhase,
    pub global_status: String,
    pub global_progress: f32,
    pub download_complete:
        Option<Result<Vec<(libprotonup::downloads::Release, CompatTool)>, String>>,

    pub download_handle: Option<task::Handle>,

    pub app_mode: AppMode,

    pub custom_path_input: String,
    pub path_error: Option<String>,

    pub app_installations_views: Vec<AppInstallationView>,
    pub manage_status: String,
    pub manage_error: Option<String>,

    pub quick_update_status: QuickUpdateStatus,

    pub show_changelog: Option<(libprotonup::downloads::Release, CompatTool)>,

    pub show_all_versions: Option<InstalledTool>,

    pub logo_handle: iced::widget::image::Handle,

    /// Keyboard/controller focus state.
    pub focus: FocusState,

    /// Whether the keyboard shortcuts help panel is open.
    pub show_keyboard_shortcuts: bool,
    /// Whether the controller shortcuts help panel is open.
    pub show_controller_shortcuts: bool,
    /// Set when gamepad support could not be initialized (headless, no udev, …).
    pub gamepads_unavailable: bool,
    /// App-level scale factor, multiplied with the system one by iced.
    ///
    /// Stays `1.0` unless the window opened larger than its monitor (see
    /// [`crate::input::fit_scale`]).
    pub ui_scale: f32,
    /// Input diagnostics state, `Some` when `PROTONUP_DEBUG_INPUT` is set.
    pub debug_input: Option<DebugInput>,

    /// Whether Steam was running when the current Steam install started.
    /// `None` until the check finishes (or when not installing for Steam).
    pub steam_running: Option<bool>,
    /// Current phase of the blinking Steam restart warning.
    pub steam_warning_blink_on: bool,

    /// The app the user chose to download for, when it is not installed.
    /// Shown in the main pane instead of the tool list.
    pub app_not_detected: Option<App>,
}

/// Why [`ProtonupGui::detect_app_and_fetch_tools`] failed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DetectError {
    /// The app has no native or Flatpak installation.
    NotInstalled(App),
    /// The app is installed, but no compatibility tool supports it.
    NoTools,
}

impl std::fmt::Display for DetectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotInstalled(app) => write!(f, "{app} installation not found"),
            Self::NoTools => write!(f, "No compatible tools found"),
        }
    }
}

/// What the header shows while input diagnostics are on.
#[derive(Debug, Clone, Default)]
pub(crate) struct DebugInput {
    /// Window size, from the open/resize events.
    pub window: String,
    /// Scale factor, from startup and rescale events.
    pub scale: String,
    /// Last cursor position iced received. Buttons compare presses against
    /// this, so it is the key value when a press is `[Ignored]`.
    pub cursor: String,
    /// The last mouse button, wheel or touch event.
    pub last_press: String,
}

impl DebugInput {
    /// Records a diagnostics line: prints it to stderr and keeps the
    /// relevant part for the header.
    pub fn record(&mut self, line: &str) {
        eprintln!("[protonup-rsui input] {line}");

        if line.starts_with("window opened") || line.starts_with("window Resized") {
            self.window = line.to_string();
        } else if line.starts_with("scale factor") || line.starts_with("window Rescaled") {
            self.scale = line.to_string();
        } else if line.starts_with("window") {
            // Focus changes are only logged, never shown in the header.
        } else if let Some(position) = line
            .strip_prefix("Mouse(CursorMoved { position: ")
            .and_then(|rest| rest.split(" })").next())
        {
            self.cursor = position.to_string();
        } else if !line.starts_with("Mouse(CursorMoved") {
            self.last_press = format!("{line} @ cursor {}", self.cursor_or_unknown());
        }
    }

    fn cursor_or_unknown(&self) -> &str {
        if self.cursor.is_empty() {
            "unknown"
        } else {
            &self.cursor
        }
    }

    /// One-line summary for the header.
    pub fn summary(&self) -> String {
        format!(
            "[input debug] {} | {} | cursor {} | {}",
            self.window,
            self.scale,
            self.cursor_or_unknown(),
            self.last_press
        )
    }
}

/// Where keyboard/controller focus currently is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FocusState {
    /// Only draw highlights after the first navigation input.
    pub engaged: bool,
    pub pane: crate::message::Pane,
    pub row: usize,
    pub col: usize,
}

impl Default for FocusState {
    fn default() -> Self {
        Self {
            engaged: false,
            pane: crate::message::Pane::Sidebar,
            row: 0,
            col: 0,
        }
    }
}

impl FocusState {
    /// Turns on focus highlighting at the current cursor position.
    pub fn engage(&mut self) {
        self.engaged = true;
    }

    /// Hides focus highlighting while the mouse or touchscreen is in use.
    ///
    /// The cursor position is kept, so the next navigation input shows the
    /// highlight where it was without moving it.
    pub fn disengage(&mut self) {
        self.engaged = false;
    }

    /// Re-anchors the focus cursor after the visible layout changed.
    ///
    /// Views call this whenever they advance to another step so the highlight
    /// cannot point at an option that no longer exists.
    pub fn focus_pane(&mut self, pane: crate::message::Pane) {
        self.engaged = true;
        self.pane = pane;
        self.row = 0;
        self.col = 0;
    }

    /// Re-anchors focus on the main pane when highlighting is already active.
    ///
    /// This keeps the user in the content pane across step changes without
    /// forcing highlights on for people who never used the keyboard/controller.
    pub fn reanchor_after_view_change(&mut self) {
        if self.engaged {
            self.focus_pane(crate::message::Pane::Main);
        }
    }
}

impl Default for ProtonupGui {
    fn default() -> Self {
        Self {
            detected_apps: Vec::new(),
            scan_complete: false,
            mode: GuiMode::default(),
            selection_step: SelectionStep::default(),
            available_tools: Vec::new(),
            selected_tool_indices: Vec::new(),
            selected_tool: None,
            available_versions: Vec::new(),
            selected_version_indices: Vec::new(),
            available_variants: Vec::new(),
            selected_variant_index: None,
            has_variant_tools: false,
            app_installation: None,
            already_installed_tools: Vec::new(),
            force_reinstall_indices: Vec::new(),
            download_started: false,
            tools: Vec::new(),
            global_phase: DownloadPhase::DetectingApps,
            global_status: String::new(),
            global_progress: 0.0,
            download_complete: None::<Result<Vec<_>, _>>,
            download_handle: None,
            app_mode: AppMode::default(),
            custom_path_input: String::new(),
            path_error: None,
            app_installations_views: Vec::new(),
            manage_status: String::new(),
            manage_error: None,
            quick_update_status: QuickUpdateStatus::default(),
            show_changelog: None,
            show_all_versions: None,
            logo_handle: iced::widget::image::Handle::from_bytes(LOGO_BYTES),
            focus: FocusState::default(),
            show_keyboard_shortcuts: false,
            show_controller_shortcuts: false,
            gamepads_unavailable: false,
            ui_scale: 1.0,
            debug_input: crate::input::debug_input_enabled().then(DebugInput::default),
            steam_running: None,
            steam_warning_blink_on: true,
            app_not_detected: None,
        }
    }
}

pub(crate) fn warning_button_style()
-> impl Fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    |theme, status| {
        let palette = theme.extended_palette();
        let warning_color = Color::from_rgb(0.6, 0.5, 0.2);

        match status {
            button::Status::Hovered => button::Style {
                background: Some(iced::Background::Color(Color::from_rgb(0.85, 0.65, 0.0))),
                text_color: palette.background.base.text,
                border: Border {
                    radius: 4.0.into(),
                    width: 1.0,
                    color: Color::from_rgb(0.75, 0.55, 0.0),
                },
                shadow: Default::default(),
                snap: Default::default(),
            },
            button::Status::Active => button::Style {
                background: Some(iced::Background::Color(warning_color)),
                text_color: palette.background.base.text,
                border: Border {
                    radius: 4.0.into(),
                    width: 1.0,
                    color: Color::from_rgb(0.85, 0.65, 0.0),
                },
                shadow: Default::default(),
                snap: Default::default(),
            },
            button::Status::Pressed => button::Style {
                background: Some(iced::Background::Color(Color::from_rgb(0.75, 0.55, 0.0))),
                text_color: palette.background.base.text,
                border: Border {
                    radius: 4.0.into(),
                    width: 1.0,
                    color: Color::from_rgb(0.65, 0.45, 0.0),
                },
                shadow: Default::default(),
                snap: Default::default(),
            },
            button::Status::Disabled => button::Style {
                background: Some(iced::Background::Color(Color::from_rgba(
                    0.95, 0.75, 0.0, 0.5,
                ))),
                text_color: Color::from_rgba(0.5, 0.5, 0.5, 0.5),
                border: Border {
                    radius: 4.0.into(),
                    width: 1.0,
                    color: Color::from_rgba(0.85, 0.65, 0.0, 0.5),
                },
                shadow: Default::default(),
                snap: Default::default(),
            },
        }
    }
}

impl ProtonupGui {
    /// The window title for the screen currently on display derived from existing state
    pub fn window_title(&self) -> String {
        const PREFIX: &str = "Protonup-rs";

        // The shortcut panels replace the whole window content.
        if self.show_keyboard_shortcuts {
            return format!("{PREFIX} - Keyboard Shortcuts");
        }
        if self.show_controller_shortcuts {
            return format!("{PREFIX} - Controller Shortcuts");
        }

        let section = match &self.app_mode {
            AppMode::None => return PREFIX.to_string(),
            AppMode::QuickUpdate => "Quick Update",
            AppMode::DownloadForSteam => "Download for Steam",
            AppMode::DownloadForLutris => "Download for Lutris",
            AppMode::DownloadForCustom => "Download for Custom Location",
            AppMode::CheckWhatsNew => "Check What's New",
            AppMode::ManageInstallations => "Manage Existing Installations",
        };

        // A finished download is terminal for the selecting flow.
        if let Some(result) = &self.download_complete {
            return match result {
                Ok(_) => format!("{PREFIX} - {section} done!"),
                Err(_) => format!("{PREFIX} - {section} - Error"),
            };
        }

        match &self.app_mode {
            AppMode::QuickUpdate => match self.quick_update_status {
                QuickUpdateStatus::Checking => format!("{PREFIX} - {section} - Checking"),
                QuickUpdateStatus::InProgress => format!("{PREFIX} - {section} - Downloading"),
                _ => format!("{PREFIX} - {section}"),
            },
            AppMode::DownloadForSteam | AppMode::DownloadForLutris | AppMode::DownloadForCustom => {
                if self.download_started && self.selection_step == SelectionStep::Downloading {
                    format!("{PREFIX} - {section} - Downloading")
                } else {
                    format!("{PREFIX} - {section}")
                }
            }
            _ => format!("{PREFIX} - {section}"),
        }
    }

    pub fn reset_to_initial(&mut self) {
        self.mode = GuiMode::Initial;
        self.selection_step = SelectionStep::Initial;
        self.available_tools.clear();
        self.selected_tool_indices.clear();
        self.selected_tool = None;
        self.available_versions.clear();
        self.selected_version_indices.clear();
        self.available_variants.clear();
        self.selected_variant_index = None;
        self.has_variant_tools = false;
        self.show_changelog = None;
        self.app_installation = None;
        self.download_started = false;
        self.tools.clear();
        self.global_phase = DownloadPhase::DetectingApps;
        self.global_status = String::new();
        self.global_progress = 0.0;
        self.download_complete = None;
        self.download_handle = None;

        self.app_installations_views.clear();
        self.manage_status = String::new();
        self.manage_error = None;

        self.quick_update_status = QuickUpdateStatus::Idle;

        self.steam_running = None;
        self.steam_warning_blink_on = true;

        self.app_not_detected = None;

        self.focus = FocusState::default();
    }

    /// Whether the current install flow writes tools into Steam.
    ///
    /// True for "Download for Steam", and for Quick Update when a Steam
    /// installation (native or Flatpak) was detected.
    pub fn installs_for_steam(&self) -> bool {
        match self.app_mode {
            AppMode::DownloadForSteam => true,
            AppMode::QuickUpdate => self
                .detected_apps
                .iter()
                .any(|app| app.as_app() == App::Steam),
            _ => false,
        }
    }

    /// Starts the one-off "is Steam running?" check for a Steam install.
    ///
    /// Returns [`Task::none`] when the current flow does not target Steam.
    pub fn check_steam_running(&mut self) -> Task<Message> {
        self.steam_running = None;
        self.steam_warning_blink_on = true;
        if !self.installs_for_steam() {
            return Task::none();
        }
        Task::perform(
            async { libprotonup::apps::detect_steam_running() },
            Message::SteamRunningChecked,
        )
    }

    /// Whether the Steam restart warning is on screen in its blinking form.
    pub fn steam_warning_blinking(&self) -> bool {
        self.steam_running == Some(true)
            && self.installs_for_steam()
            && crate::views::selection_flow::downloading(self)
    }

    pub fn start_downloads(&mut self, force_reinstall_names: HashSet<String>) -> Task<Message> {
        self.selection_step = SelectionStep::Downloading;
        self.download_started = true;
        self.global_progress = 0.0;
        self.download_complete = None;

        let mut tools_and_versions = Vec::new();

        self.tools.clear();
        for &tool_idx in &self.selected_tool_indices {
            let tool = self.available_tools[tool_idx].clone();
            let versions: Vec<libprotonup::downloads::Release> = self
                .selected_version_indices
                .iter()
                .map(|&v_idx| self.available_versions[v_idx].clone())
                .collect();

            for version in &versions {
                self.tools.push(ToolDownload::new(format!(
                    "{} {}",
                    tool.name, version.tag_name
                )));
            }

            tools_and_versions.push((tool, versions));
        }

        let app_inst = self.app_installation.clone().unwrap();

        // The variant choice is a concrete asset file name, resolved from the
        // variants discovered for this selection.
        let selected_asset = self
            .selected_variant_index
            .and_then(|index| self.available_variants.get(index))
            .map(|details| details.download.file_name.clone());

        let (task, handle) = download_task::download_selected_tools(
            app_inst,
            tools_and_versions,
            force_reinstall_names,
            selected_asset,
        );
        self.download_handle = Some(handle);

        Task::batch([
            task.map(Message::DownloadUpdate),
            self.check_steam_running(),
        ])
    }

    /// Header text summarizing the apps found by the startup scan.
    pub fn detected_apps_summary(&self) -> String {
        if self.detected_apps.is_empty() {
            return "No compatible apps detected".to_string();
        }

        format!(
            "Detected: {}",
            self.detected_apps
                .iter()
                .map(|a| a.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    }

    pub async fn detect_app_and_fetch_tools(
        app: App,
    ) -> Result<(AppInstallations, Vec<CompatTool>), DetectError> {
        let installations = app.detect_installation_method().await;
        if installations.is_empty() {
            return Err(DetectError::NotInstalled(app));
        }

        let app_inst = installations[0].clone();

        let tools = CompatTool::sources_for_app(&app);
        if tools.is_empty() {
            return Err(DetectError::NoTools);
        }

        Ok((app_inst, tools))
    }

    pub async fn scan_all_installed_versions() -> Vec<(AppInstallations, Vec<(PathBuf, String)>)> {
        let mut results = vec![];
        for app in libprotonup::apps::APP_INSTALLATIONS_VARIANTS.iter() {
            let versions = app.list_installed_versions().await.unwrap_or_default();
            let version_tuples: Vec<(PathBuf, String)> = versions
                .into_iter()
                .map(|f| (f.0.0.clone(), f.0.1.clone()))
                .collect();
            results.push((app.clone(), version_tuples));
        }
        results
    }

    pub async fn delete_versions(
        selected: Vec<(usize, usize, PathBuf)>,
    ) -> Result<Vec<String>, String> {
        let mut deleted = vec![];
        for (_app_idx, _ver_idx, path) in selected {
            let expanded_path =
                libprotonup::utils::expand_tilde(&path).unwrap_or_else(|| path.clone());

            if let Err(e) = tokio::fs::remove_dir_all(&expanded_path).await {
                eprintln!("Error deleting {}: {}", expanded_path.display(), e);
            } else if let Some(name) = expanded_path.file_name() {
                deleted.push(name.to_string_lossy().to_string());
            }
        }
        Ok(deleted)
    }

    pub async fn check_already_installed(
        app_installation: AppInstallations,
        tools_and_versions: Vec<(CompatTool, Vec<libprotonup::downloads::Release>)>,
    ) -> Vec<ToolDownload> {
        let mut already_installed = Vec::new();

        for (tool, versions) in &tools_and_versions {
            for version in versions {
                let install_name = tool.installation_name(&version.tag_name);
                let mut install_path =
                    PathBuf::from(app_installation.default_install_dir().as_str());
                install_path.push(&install_name);

                if files::check_if_exists(&install_path).await {
                    already_installed.push(ToolDownload::new(format!(
                        "{} {}",
                        tool.name, version.tag_name
                    )));
                }
            }
        }

        already_installed
    }

    pub(crate) async fn check_quick_update_installed(
        detected_apps: Vec<AppInstallations>,
    ) -> Vec<InstalledTool> {
        use crate::message::cmp_versions;

        let mut results = Vec::new();

        for app_inst in &detected_apps {
            let compat_tool = app_inst.as_app().default_compatibility_tool();
            let tool_name = compat_tool.name.clone();

            let installed_versions = match app_inst.list_installed_versions().await {
                Ok(versions) => versions
                    .into_iter()
                    .map(|folder| folder.0.1)
                    .collect::<Vec<String>>(),
                Err(_) => Vec::new(),
            };

            // Versions belonging to the app's default tool (folder naming convention).
            let tool_versions = installed_versions
                .iter()
                .filter(|name| name.starts_with("GE-Proton") || name.starts_with("Proton-"));

            // Latest installed version of the default tool (natural ordering).
            let latest = tool_versions.max_by(|a, b| cmp_versions(a, b)).cloned();

            // Full installed list for this app (all tools), newest first.
            let mut versions = installed_versions;
            versions.sort_by(|a, b| cmp_versions(b, a));

            results.push(InstalledTool {
                app: app_inst.clone(),
                tool: tool_name,
                latest,
                versions,
            });
        }

        results
    }

    pub fn subscription(&self) -> iced::Subscription<crate::message::Message> {
        let mut subscriptions = vec![];

        if !self.scan_complete {
            subscriptions.push(
                iced::time::every(std::time::Duration::from_millis(100))
                    .map(|_| crate::message::Message::ScanApps),
            );
        }

        if self.download_started
            && self.selection_step == crate::message::SelectionStep::Downloading
            && !matches!(
                self.quick_update_status,
                crate::message::QuickUpdateStatus::Checking
                    | crate::message::QuickUpdateStatus::AllUpToDate(_)
            )
        {
            subscriptions
                .push(iced::window::frames().map(|_| crate::message::Message::TickSpinner));
        }

        if self.steam_warning_blinking() {
            subscriptions.push(
                iced::time::every(crate::views::steam_warning::BLINK_INTERVAL)
                    .map(|_| crate::message::Message::SteamWarningBlink),
            );
        }

        // Keyboard navigation (only sees events no widget consumed).
        subscriptions.push(
            iced::keyboard::listen().filter_map(|event| crate::input::keyboard_to_message(&event)),
        );

        // Checks that the window fits its monitor once it opens.
        subscriptions.push(iced::event::listen_with(
            crate::input::window_opened_message,
        ));

        if self.debug_input.is_some() {
            subscriptions.push(iced::event::listen_with(crate::input::debug_input_message));
        }

        // Mouse/touch presses hide the focus highlight (captured events
        // included, since buttons capture the clicks they handle).
        subscriptions.push(iced::event::listen_with(crate::input::pointer_to_message));

        // Gamepad support runs in a background task so the UI thread never
        // blocks on `Gilrs` initialization or event polling.
        if !self.gamepads_unavailable {
            subscriptions.push(gamepad_subscription());
        }

        iced::Subscription::batch(subscriptions)
    }
}

/// Runs the gamepad backend in a background task, off the UI thread.
pub(crate) fn gamepad_subscription() -> iced::Subscription<Message> {
    iced::Subscription::run(gamepad_stream)
}

fn gamepad_stream() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::sink::SinkExt;

    iced::stream::channel(64, async |mut output| {
        let mut backend = match gilrs::Gilrs::new() {
            Ok(backend) => Some(backend),
            Err(_) => {
                let _ = output.send(Message::GamepadUnavailable).await;
                return;
            }
        };

        // TODO: not needed. All connected controllers should trigger the same action
        // Per-gamepad hold-to-repeat state for the D-pad and the left stick,
        // so a release on one controller never stops a hold on another.
        let mut pads: std::collections::HashMap<gilrs::GamepadId, crate::input::PadState> =
            std::collections::HashMap::new();

        // Locked ~60 Hz cadence.
        let mut tick = tokio::time::interval(std::time::Duration::from_millis(16));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tick.tick().await;

            // Collect inputs while borrowing `backend`, then release the
            // borrow before awaiting. `Gilrs` is `Send` but not `Sync`, so a
            // `&Gilrs` (e.g. the `gamepads()` iterator) held across an await
            // would make this future non-`Send`.
            let pending = {
                let mut pending = Vec::new();

                if let Some(backend) = backend.as_mut() {
                    let now = std::time::Instant::now();

                    // 1. Drain discrete events (button presses/releases, hot-plug).
                    while let Some(gilrs::Event { id, event, .. }) = backend.next_event() {
                        match event {
                            gilrs::EventType::ButtonPressed(button, _) => {
                                if let Some(message) =
                                    pads.entry(id).or_default().button_pressed(button, now)
                                {
                                    pending.push(message);
                                }
                            }
                            gilrs::EventType::ButtonReleased(button, _) => {
                                if let Some(pad) = pads.get_mut(&id) {
                                    pad.button_released(button);
                                }
                            }
                            gilrs::EventType::Disconnected => {
                                pads.remove(&id);
                            }
                            _ => {}
                        }
                    }

                    // 2. Per connected gamepad: due D-pad repeats, and the
                    // left stick (moves on push, repeats while held).
                    for (id, pad) in backend.gamepads() {
                        let (x, y) = (
                            pad.value(gilrs::Axis::LeftStickX),
                            pad.value(gilrs::Axis::LeftStickY),
                        );

                        pending.extend(pads.entry(id).or_default().tick((x, y), now));

                        // The right stick drives continuous scrolling of the
                        // focused pane (edge-free, one pixel step per tick).
                        let (rx, ry) = (
                            pad.value(gilrs::Axis::RightStickX),
                            pad.value(gilrs::Axis::RightStickY),
                        );

                        if let Some(message) = crate::input::right_stick_to_scroll((rx, ry)) {
                            pending.push(message);
                        }
                    }
                }

                pending
            };

            for message in pending {
                let _ = output.send(message).await;
            }
        }
    })
}
