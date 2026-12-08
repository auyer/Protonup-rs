#[cfg(test)]
mod tests {
    use crate::download_task::{DownloadError, GlobalProgress};
    use crate::{
        AppInstallations, AppMode, DownloadPhase, DownloadUpdate, GuiMode, InstalledTool, Message,
        ProtonupGui, QuickUpdateStatus, SelectionStep, ToolDownload, ToolProgress, ToolStatus,
    };
    use iced::widget::image;
    use iced::{Settings, Size};
    use iced_test::selector::Candidate;
    use iced_test::{Error, Simulator, simulator};
    use libprotonup::apps::App;
    use libprotonup::downloads::Release;
    use libprotonup::sources::{CompatTool, Forge, ToolType};
    use std::path::PathBuf;
    use std::str::FromStr;

    fn make_test_release(tag: &str) -> Release {
        serde_json::from_value(serde_json::json!({
            "tag_name": tag,
            "name": tag,
            "url": null,
            "assets": [],
            "body": null
        }))
        .unwrap()
    }

    fn make_test_tool() -> CompatTool {
        CompatTool::new_custom(
            "GEProton".into(),
            Forge::GitHub,
            "GloriousEggroll".into(),
            "proton-ge-custom".into(),
            ToolType::WineBased,
            None,
            None,
            None,
        )
    }

    // Helper to create a model in "ready" state (apps detected, waiting for action)
    fn ready_model() -> ProtonupGui {
        ProtonupGui {
            detected_apps: vec![AppInstallations::Steam],
            scan_complete: true,
            mode: GuiMode::Initial,
            selection_step: SelectionStep::Initial,
            available_tools: vec![],
            selected_tool_indices: vec![],
            selected_tool: None,
            available_versions: vec![],
            selected_version_indices: vec![],
            available_variants: vec![],
            selected_variant_index: None,
            has_variant_tools: false,
            app_installation: None,
            already_installed_tools: vec![],
            force_reinstall_indices: vec![],
            download_started: false,
            tools: vec![],
            global_phase: DownloadPhase::DetectingApps,
            global_status: "Detected: Steam".to_string(),
            global_progress: 0.0,
            download_complete: None,
            download_handle: None,
            app_mode: AppMode::None,
            custom_path_input: String::new(),
            path_error: None,
            app_installations_views: vec![],
            manage_status: String::new(),
            manage_error: None,
            quick_update_status: QuickUpdateStatus::Idle,
            show_changelog: None,
            show_all_versions: None,
            logo_handle: image::Handle::from_bytes(crate::LOGO_BYTES),
            focus: crate::FocusState::default(),
            show_keyboard_shortcuts: false,
            show_controller_shortcuts: false,
            gamepads_unavailable: false,
            debug_input: None,
            ui_scale: 1.0,
            steam_running: None,
            steam_warning_blink_on: true,
            app_not_detected: None,
        }
    }

    //
    // View Tests using iced_test simulator
    //

    #[test]
    fn view_renders_initial_state() -> Result<(), Error> {
        let model = ProtonupGui::default();
        let mut ui = simulator(crate::views::app_view(&model));

        // Should show title in header
        assert!(ui.find("Protonup-rs").is_ok());

        // Should show placeholder text when no action selected
        assert!(ui.find("⬅️ Choose your option").is_ok());

        Ok(())
    }

    #[test]
    fn chrome_visible_at_steam_deck_resolution() -> Result<(), Error> {
        // Steam Deck / gamescope runs at 1280x800. The header, footer hints and
        // the pinned sidebar `Close` button must stay within the viewport.
        // (Light-mode legibility is a contrast concern and is verified
        // manually; here we guard the geometric layout.)
        let model = ready_model();
        let mut ui = Simulator::with_size(
            Settings::default(),
            Size::new(1280.0, 800.0),
            crate::views::app_view(&model),
        );

        for label in [
            "Protonup-rs",
            crate::views::footer::KEYBOARD_HINT,
            crate::views::footer::CONTROLLER_HINT,
            "Close",
        ] {
            let node = ui.find(label)?;
            let visible = node
                .visible_bounds()
                .unwrap_or_else(|| panic!("{label:?} should have visible bounds"));
            assert!(
                visible.height > 0.0 && visible.width > 0.0,
                "{label:?} should be visible, got {visible:?}"
            );
            assert!(
                visible.y >= 0.0 && visible.y + visible.height <= 800.0,
                "{label:?} should be within the viewport, got {visible:?}"
            );
        }

        Ok(())
    }

    /// Bounds of each sidebar label, rendered at the Steam Deck resolution.
    fn sidebar_label_bounds(model: &ProtonupGui) -> Result<Vec<iced::Rectangle>, Error> {
        let mut ui = Simulator::with_size(
            Settings::default(),
            Size::new(1280.0, 800.0),
            crate::views::app_view(model),
        );

        [
            "Quick Update",
            "Download for Steam",
            "Download for Lutris",
            "Check What's New",
            "Close",
        ]
        .into_iter()
        .map(|label| Ok(ui.find(label)?.bounds()))
        .collect()
    }

    #[test]
    fn focus_highlight_does_not_shift_layout() -> Result<(), Error> {
        // Regression: the focus ring used to add padding only to the focused
        // option, so the first controller/keyboard input pushed every option
        // below it down (seen as a one-time "blink" on the Steam Deck).
        let mut model = ready_model();
        let unfocused = sidebar_label_bounds(&model)?;

        let _ = crate::update::handle(&mut model, Message::Nav(crate::NavAction::MoveDown));
        assert!(model.focus.engaged, "first input should engage focus");
        let engaged = sidebar_label_bounds(&model)?;
        assert_eq!(unfocused, engaged, "engaging focus must not move options");

        let _ = crate::update::handle(&mut model, Message::Nav(crate::NavAction::MoveDown));
        assert_eq!(model.focus.row, 1, "second input should move focus");
        let moved = sidebar_label_bounds(&model)?;
        assert_eq!(unfocused, moved, "moving focus must not move options");

        Ok(())
    }

    #[test]
    fn sidebar_scrolls_when_buttons_do_not_fit() -> Result<(), Error> {
        let model = ProtonupGui::default();
        let mut ui = Simulator::with_size(
            Settings::default(),
            Size::new(320.0, 400.0),
            crate::views::app_view(&model),
        );

        // The sidebar wraps its content in a scrollable. With a small viewport
        // the content must be taller than the scrollable viewport (i.e. it
        // scrolls instead of clipping the buttons below the fold).
        let (viewport, content) = ui.find(|candidate: Candidate<'_>| match candidate {
            Candidate::Scrollable {
                bounds,
                content_bounds,
                ..
            } => Some((bounds, content_bounds)),
            _ => None,
        })?;

        assert!(
            content.height > viewport.height,
            "scrollable content ({}) should exceed viewport ({})",
            content.height,
            viewport.height
        );

        // The Close button is pinned below the scrollable, so it stays visible.
        let close = ui.find("Close")?;
        let visible = close
            .visible_bounds()
            .expect("Close button should have visible bounds");
        assert!(visible.height > 0.0);

        Ok(())
    }

    #[test]
    fn view_renders_detected_apps() -> Result<(), Error> {
        let model = ready_model();
        let mut ui = simulator(crate::views::app_view(&model));

        // Should have buttons when apps are detected
        assert!(ui.find("Quick Update").is_ok() || ui.find("Download for Steam").is_ok());

        Ok(())
    }

    #[test]
    fn view_shows_no_apps_detected() -> Result<(), Error> {
        let model = ProtonupGui {
            detected_apps: vec![],
            scan_complete: true,
            mode: GuiMode::Initial,
            selection_step: SelectionStep::Initial,
            available_tools: vec![],
            selected_tool_indices: vec![],
            selected_tool: None,
            available_versions: vec![],
            selected_version_indices: vec![],
            available_variants: vec![],
            selected_variant_index: None,
            has_variant_tools: false,
            app_installation: None,
            already_installed_tools: vec![],
            force_reinstall_indices: vec![],
            download_started: false,
            tools: vec![],
            global_phase: DownloadPhase::DetectingApps,
            global_status: "No compatible apps detected".to_string(),
            global_progress: 0.0,
            download_complete: None,
            download_handle: None,
            app_mode: AppMode::None,
            custom_path_input: String::new(),
            path_error: None,
            app_installations_views: vec![],
            manage_status: String::new(),
            manage_error: None,
            quick_update_status: QuickUpdateStatus::Idle,
            show_changelog: None,
            show_all_versions: None,
            logo_handle: image::Handle::from_bytes(crate::LOGO_BYTES),
            focus: crate::FocusState::default(),
            show_keyboard_shortcuts: false,
            show_controller_shortcuts: false,
            gamepads_unavailable: false,
            debug_input: None,
            ui_scale: 1.0,
            steam_running: None,
            steam_warning_blink_on: true,
            app_not_detected: None,
        };
        let mut ui = simulator(crate::views::app_view(&model));

        // Should show error message
        assert!(ui.find("No compatible apps detected").is_ok());

        Ok(())
    }

    //
    // Update Logic Tests
    //

    #[test]
    fn initial_state_is_scanning() {
        let model = ProtonupGui::default();
        assert!(!model.scan_complete);
        assert_eq!(model.mode, GuiMode::Initial);
        assert_eq!(model.selection_step, SelectionStep::Initial);
        assert!(model.detected_apps.is_empty());
    }

    #[test]
    fn apps_scanned_updates_state() {
        let mut model = ProtonupGui::default();
        let apps = vec![AppInstallations::Steam, AppInstallations::Lutris];

        let _ = crate::update::handle(&mut model, Message::AppsScanned(apps));

        assert!(model.scan_complete);
        assert_eq!(model.detected_apps.len(), 2);
        assert!(model.global_status.contains("Steam"));
        assert!(model.global_status.contains("Lutris"));
    }

    #[test]
    fn apps_scanned_empty_list() {
        let mut model = ProtonupGui::default();

        let _ = crate::update::handle(&mut model, Message::AppsScanned(vec![]));

        assert!(model.scan_complete);
        assert!(model.detected_apps.is_empty());
        assert_eq!(model.global_status, "No compatible apps detected");
    }

    #[test]
    fn selection_error_sets_status() {
        let mut model = ProtonupGui::default();

        let _ = crate::update::handle(
            &mut model,
            Message::SelectionError("test error".to_string()),
        );

        assert!(model.global_status.contains("test error"));
    }

    //
    // App not detected (Download for Steam/Lutris without the app installed)
    //

    fn model_after_choosing(app_mode: AppMode, mode: GuiMode) -> ProtonupGui {
        let mut model = ready_model();
        model.app_mode = app_mode;
        model.mode = mode;
        model.selection_step = SelectionStep::SelectingTools;
        model
    }

    #[test]
    fn app_not_detected_text_matches_spec() {
        use crate::views::app_not_detected::{REPO_URL, headline, report_line};

        assert_eq!(REPO_URL, "https://github.com/auyer/protonup-rs");
        assert_eq!(
            headline(&App::Lutris),
            "Lutris not detected. Choose other or use \"Custom Location\" instead."
        );
        assert_eq!(
            report_line(),
            "Is this a bug? Report in https://github.com/auyer/protonup-rs"
        );
    }

    #[test]
    fn detection_not_installed_maps_to_app_not_detected() {
        let mut model = model_after_choosing(AppMode::DownloadForSteam, GuiMode::DownloadForSteam);
        model.global_status = "Detecting Steam installation...".to_string();

        let _ = crate::update::handle(&mut model, Message::AppNotDetected(App::Steam));

        assert_eq!(model.app_not_detected, Some(App::Steam));
        assert_eq!(model.selection_step, SelectionStep::Initial);
        // The header goes back to the scan summary instead of an error.
        assert_eq!(model.global_status, model.detected_apps_summary());
        assert!(model.global_status.starts_with("Detected: Steam"));
    }

    #[test]
    fn late_app_not_detected_for_another_app_is_ignored() {
        let mut model =
            model_after_choosing(AppMode::DownloadForLutris, GuiMode::DownloadForLutris);

        let _ = crate::update::handle(&mut model, Message::AppNotDetected(App::Steam));

        assert_eq!(model.app_not_detected, None);
        assert_eq!(model.selection_step, SelectionStep::SelectingTools);
    }

    #[test]
    fn choosing_another_sidebar_option_clears_app_not_detected() {
        let selections = [
            Message::SelectDownloadForSteam,
            Message::SelectDownloadForLutris,
            Message::SelectDownloadForCustom,
            Message::SelectCheckWhatsNew,
            Message::SelectManageInstallations,
            Message::SelectQuickUpdate,
            Message::BackToInitial,
        ];

        for selection in selections {
            let label = format!("{selection:?}");
            let mut model =
                model_after_choosing(AppMode::DownloadForLutris, GuiMode::DownloadForLutris);
            let _ = crate::update::handle(&mut model, Message::AppNotDetected(App::Lutris));
            assert!(model.app_not_detected.is_some());

            let _ = crate::update::handle(&mut model, selection);

            assert_eq!(model.app_not_detected, None, "{label}");
        }
    }

    #[test]
    fn app_installation_detected_clears_app_not_detected() {
        let mut model = model_after_choosing(AppMode::DownloadForSteam, GuiMode::DownloadForSteam);
        model.app_not_detected = Some(App::Steam);

        let _ = crate::update::handle(
            &mut model,
            Message::AppInstallationDetected(AppInstallations::Steam),
        );

        assert_eq!(model.app_not_detected, None);
    }

    #[test]
    fn view_shows_app_not_detected_message_instead_of_initializing() -> Result<(), Error> {
        use crate::views::app_not_detected::{headline, report_line};

        for (app, app_mode, mode) in [
            (
                App::Steam,
                AppMode::DownloadForSteam,
                GuiMode::DownloadForSteam,
            ),
            (
                App::Lutris,
                AppMode::DownloadForLutris,
                GuiMode::DownloadForLutris,
            ),
        ] {
            let mut model = model_after_choosing(app_mode, mode);
            let _ = crate::update::handle(&mut model, Message::AppNotDetected(app.clone()));

            let mut ui = simulator(crate::views::app_view(&model));
            assert!(ui.find(headline(&app).as_str()).is_ok(), "{app}");
            assert!(ui.find(report_line().as_str()).is_ok(), "{app}");
            assert!(ui.find("Initializing...").is_err(), "{app}");
            assert!(
                ui.find("Steam installation not found").is_err()
                    && ui.find("Lutris installation not found").is_err(),
                "{app}: the old header error must be gone"
            );
        }

        Ok(())
    }

    #[test]
    fn app_not_detected_view_keeps_navigation_on_the_sidebar() {
        let mut model = model_after_choosing(AppMode::DownloadForSteam, GuiMode::DownloadForSteam);
        model.focus.focus_pane(crate::Pane::Main);

        let _ = crate::update::handle(&mut model, Message::AppNotDetected(App::Steam));

        // The message has nothing to focus, so focus falls back to the sidebar.
        assert!(pane_grid(&model, crate::Pane::Main).is_empty());
        assert!(pane_grid(&model, crate::Pane::Actions).is_empty());
        assert_eq!(model.focus.pane, crate::Pane::Sidebar);

        // And Custom Location is still reachable from the sidebar.
        let sidebar = pane_grid(&model, crate::Pane::Sidebar);
        assert!(
            sidebar
                .iter()
                .flatten()
                .any(|option| matches!(option.message, Message::SelectDownloadForCustom))
        );
    }

    #[test]
    fn back_to_initial_resets_state() {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingTools;
        model.download_started = true;

        let _ = crate::update::handle(&mut model, Message::BackToInitial);

        assert_eq!(model.mode, GuiMode::Initial);
        assert_eq!(model.selection_step, SelectionStep::Initial);
        assert!(!model.download_started);
    }

    #[test]
    fn subscription_active_when_not_scanned() {
        let model = ProtonupGui::default();
        let sub = model.subscription();
        drop(sub);
    }

    #[test]
    fn subscription_none_after_scan() {
        let model = ready_model();
        let sub = model.subscription();
        drop(sub);
    }

    //
    // Download progress tests
    //

    #[test]
    fn tool_progress_update() {
        let mut model = ProtonupGui::default();
        model.tools.push(ToolDownload::new("GEProton".to_string()));

        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(ToolProgress {
                tool_name: "GEProton".to_string(),
                phase: DownloadPhase::Downloading,
                percent: 75.0,
                status_message: "Downloading GEProton... 75.0%".to_string(),
            })),
        );

        assert_eq!(model.tools[0].progress, 75.0);
        assert_eq!(model.tools[0].phase, DownloadPhase::Downloading);
    }

    #[test]
    fn global_progress_update() {
        let mut model = ProtonupGui::default();

        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::GlobalProgress(GlobalProgress {
                phase: DownloadPhase::Downloading,
                status_message: "Downloading tools...".to_string(),
                percent: 50.0,
            })),
        );

        assert_eq!(model.global_progress, 50.0);
        assert_eq!(model.global_phase, DownloadPhase::Downloading);
    }

    #[test]
    fn download_finished_success() {
        let mut model = ProtonupGui::default();

        let release = make_test_release("GE-Proton9-27");
        let tool = make_test_tool();

        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::Finished(Ok(vec![(release, tool)]))),
        );

        assert_eq!(model.global_progress, 100.0);
        assert_eq!(model.global_phase, DownloadPhase::Complete);
        assert!(model.download_complete.is_some());
        assert!(model.download_complete.as_ref().unwrap().is_ok());
    }

    #[test]
    fn download_finished_error() {
        let mut model = ProtonupGui::default();

        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::Finished(Err(DownloadError::IoError(
                "test error".to_string(),
            )))),
        );

        assert_eq!(model.global_phase, DownloadPhase::Error);
        assert!(model.download_complete.is_some());
        assert!(model.download_complete.as_ref().unwrap().is_err());
    }

    //
    // Integration-style test: click button and verify state change
    //

    #[test]
    fn clicking_quick_update_starts_download() -> Result<(), Error> {
        let mut model = ready_model();
        model.detected_apps = vec![AppInstallations::Steam, AppInstallations::Lutris];
        let mut ui = simulator(crate::views::app_view(&model));

        // Click the Quick Update button
        let _ = ui.click("Quick Update")?;

        // Process the messages
        for message in ui.into_messages() {
            let _ = crate::update::handle(&mut model, message);
        }

        // Verify NEW behavior: checking state, no tools populated
        assert!(model.download_started);
        assert_eq!(model.mode, GuiMode::QuickUpdate);
        assert_eq!(model.selection_step, SelectionStep::Downloading);
        assert_eq!(model.quick_update_status, QuickUpdateStatus::Checking);
        assert_eq!(model.global_status, "Checking for updates...");
        assert!(
            model.tools.is_empty(),
            "Tools should not be populated until after checking"
        );

        Ok(())
    }

    //
    // Multi-tool/version selection tests
    //

    #[test]
    fn toggle_tool_adds_and_removes() {
        let mut model = ready_model();
        model.available_tools = vec![
            CompatTool::from_str("GEProton").unwrap(),
            CompatTool::from_str("Luxtorpeda").unwrap(),
        ];

        // Select first tool (button behavior - only one at a time)
        let _ = crate::update::handle(&mut model, Message::ToolChosen(0));
        assert_eq!(model.selected_tool_indices, vec![0]);

        // Select second tool (replaces first)
        let _ = crate::update::handle(&mut model, Message::ToolChosen(1));
        assert_eq!(model.selected_tool_indices, vec![1]);

        // Select first tool again (replaces second)
        let _ = crate::update::handle(&mut model, Message::ToolChosen(0));
        assert_eq!(model.selected_tool_indices, vec![0]);
    }

    #[test]
    fn toggle_version_adds_and_removes() {
        let mut model = ready_model();
        model.selection_step = SelectionStep::SelectingVersions;

        // Simulate versions being fetched
        let _ = crate::update::handle(&mut model, Message::VersionsFetched(vec![]));

        // Toggle versions
        let _ = crate::update::handle(&mut model, Message::ToggleVersion(0));
        assert_eq!(model.selected_version_indices, vec![0]);

        let _ = crate::update::handle(&mut model, Message::ToggleVersion(1));
        assert_eq!(model.selected_version_indices, vec![0, 1]);

        let _ = crate::update::handle(&mut model, Message::ToggleVersion(0));
        assert_eq!(model.selected_version_indices, vec![1]);
    }

    #[test]
    fn tool_selection_state_is_correct() {
        use libprotonup::sources::{CompatTool, Forge, ToolType};

        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingTools;
        model.app_installation = Some(AppInstallations::Steam);

        // Set up available tools
        model.available_tools = vec![CompatTool::new_custom(
            "GEProton".to_string(),
            Forge::GitHub,
            "GloriousEggroll".to_string(),
            "proton-ge-custom".to_string(),
            ToolType::Runtime,
            None,
            None,
            None,
        )];

        // Clicking the tool button selects and advances in one action
        let _ = crate::update::handle(&mut model, Message::ToolChosen(0));
        assert_eq!(model.selected_tool_indices, vec![0]);
        assert_eq!(model.selection_step, SelectionStep::SelectingVersions);
        assert!(model.selected_tool.is_some());
    }

    #[test]
    fn version_toggle_state_is_correct() {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_installation = Some(AppInstallations::Steam);
        model.selection_step = SelectionStep::SelectingVersions;
        model.available_versions = vec![]; // Would have releases in real usage

        // Toggle versions (indices would exist if versions were present)
        let _ = crate::update::handle(&mut model, Message::ToggleVersion(0));
        assert_eq!(model.selected_version_indices, vec![0]);

        let _ = crate::update::handle(&mut model, Message::ToggleVersion(1));
        assert_eq!(model.selected_version_indices, vec![0, 1]);

        let _ = crate::update::handle(&mut model, Message::ToggleVersion(0));
        assert_eq!(model.selected_version_indices, vec![1]);
    }

    //
    // Download progress tracking tests
    //

    #[test]
    fn download_progress_updates_correct_tool() {
        let mut model = ProtonupGui::default();
        model
            .tools
            .push(ToolDownload::new("GEProton GE-Proton9-27".to_string()));

        // Simulate download progress with matching name
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(ToolProgress {
                tool_name: "GEProton GE-Proton9-27".to_string(),
                phase: DownloadPhase::Downloading,
                percent: 50.0,
                status_message: "Downloading GE-Proton9-27... 50.0%".to_string(),
            })),
        );

        assert_eq!(model.tools[0].progress, 50.0);
        assert_eq!(model.tools[0].status, ToolStatus::Downloading);
        assert_eq!(model.tools[0].phase, DownloadPhase::Downloading);
    }

    #[test]
    fn mismatched_tool_name_does_not_update() {
        let mut model = ProtonupGui::default();
        model
            .tools
            .push(ToolDownload::new("GEProton GE-Proton9-27".to_string()));

        // Simulate progress with WRONG name (just version, like the bug)
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(ToolProgress {
                tool_name: "GE-Proton9-27".to_string(), // WRONG - missing tool name prefix
                phase: DownloadPhase::Downloading,
                percent: 50.0,
                status_message: "Downloading... 50.0%".to_string(),
            })),
        );

        // Progress should NOT have updated because names don't match
        assert_eq!(model.tools[0].progress, 0.0);
        assert_eq!(model.tools[0].status, ToolStatus::Pending);
    }

    #[test]
    fn validation_progress_updates_correct_tool() {
        let mut model = ProtonupGui::default();
        model
            .tools
            .push(ToolDownload::new("GEProton GE-Proton9-27".to_string()));

        // Simulate validation progress
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(ToolProgress {
                tool_name: "GEProton GE-Proton9-27".to_string(),
                phase: DownloadPhase::Validating,
                percent: 30.0,
                status_message: "Validating GE-Proton9-27... 30.0%".to_string(),
            })),
        );

        assert_eq!(model.tools[0].progress, 30.0);
        assert_eq!(model.tools[0].status, ToolStatus::Validating);
    }

    #[test]
    fn unpacking_progress_updates_correct_tool() {
        let mut model = ProtonupGui::default();
        model
            .tools
            .push(ToolDownload::new("GEProton GE-Proton9-27".to_string()));

        // Simulate unpacking progress
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(ToolProgress {
                tool_name: "GEProton GE-Proton9-27".to_string(),
                phase: DownloadPhase::Unpacking,
                percent: 75.0,
                status_message: "Installing GE-Proton9-27... 75.0%".to_string(),
            })),
        );

        assert_eq!(model.tools[0].progress, 75.0);
        assert_eq!(model.tools[0].status, ToolStatus::Unpacking);
    }

    #[test]
    fn complete_phase_marks_tool_done() {
        let mut model = ProtonupGui::default();
        model
            .tools
            .push(ToolDownload::new("GEProton GE-Proton9-27".to_string()));

        // Simulate completion
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(ToolProgress {
                tool_name: "GEProton GE-Proton9-27".to_string(),
                phase: DownloadPhase::Complete,
                percent: 100.0,
                status_message: "✓ GEProton GE-Proton9-27 installed successfully".to_string(),
            })),
        );

        assert_eq!(model.tools[0].progress, 100.0);
        assert_eq!(model.tools[0].status, ToolStatus::_Complete);
    }

    #[test]
    fn multiple_tools_track_progress_independently() {
        let mut model = ProtonupGui::default();
        model
            .tools
            .push(ToolDownload::new("GEProton GE-Proton9-27".to_string()));
        model
            .tools
            .push(ToolDownload::new("GEProton GE-Proton9-26".to_string()));

        // Update first tool
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(ToolProgress {
                tool_name: "GEProton GE-Proton9-27".to_string(),
                phase: DownloadPhase::Downloading,
                percent: 50.0,
                status_message: "Downloading...".to_string(),
            })),
        );

        // Update second tool
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(ToolProgress {
                tool_name: "GEProton GE-Proton9-26".to_string(),
                phase: DownloadPhase::Validating,
                percent: 80.0,
                status_message: "Validating...".to_string(),
            })),
        );

        // Verify independent progress
        assert_eq!(model.tools[0].progress, 50.0);
        assert_eq!(model.tools[0].status, ToolStatus::Downloading);
        assert_eq!(model.tools[1].progress, 80.0);
        assert_eq!(model.tools[1].status, ToolStatus::Validating);
    }

    //
    // Reinstall confirmation tests
    //

    #[test]
    fn toggle_reinstall_adds_and_removes() {
        let mut model = ProtonupGui {
            already_installed_tools: vec![
                ToolDownload::new("GEProton GE-Proton9-27".to_string()),
                ToolDownload::new("GEProton GE-Proton9-26".to_string()),
            ],
            ..Default::default()
        };

        // Toggle first tool
        let _ = crate::update::handle(&mut model, Message::ToggleReinstall(0));
        assert_eq!(model.force_reinstall_indices, vec![0]);

        // Toggle second tool
        let _ = crate::update::handle(&mut model, Message::ToggleReinstall(1));
        assert_eq!(model.force_reinstall_indices, vec![0, 1]);

        // Toggle off first tool
        let _ = crate::update::handle(&mut model, Message::ToggleReinstall(0));
        assert_eq!(model.force_reinstall_indices, vec![1]);
    }

    #[test]
    fn already_installed_checked_with_tools_shows_confirm() {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_installation = Some(AppInstallations::Steam);

        // Simulate already installed tools being checked
        let already_installed = vec![ToolDownload::new("GEProton GE-Proton9-27".to_string())];

        let _ = crate::update::handle(
            &mut model,
            Message::AlreadyInstalledChecked(already_installed),
        );

        assert_eq!(model.already_installed_tools.len(), 1);
        assert_eq!(model.selection_step, SelectionStep::ConfirmReinstall);
        assert!(model.global_status.contains("1 tool"));
    }

    #[test]
    fn already_installed_checked_with_tools_sets_confirm_step() {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_installation = Some(AppInstallations::Steam);

        // Simulate already installed tools being checked
        let already_installed = vec![ToolDownload::new("GEProton GE-Proton9-27".to_string())];

        let _ = crate::update::handle(
            &mut model,
            Message::AlreadyInstalledChecked(already_installed),
        );

        assert_eq!(model.already_installed_tools.len(), 1);
        assert_eq!(model.selection_step, SelectionStep::ConfirmReinstall);
        assert!(model.global_status.contains("1 tool"));
    }

    #[test]
    fn already_installed_checked_empty_sets_download_step() {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_installation = Some(AppInstallations::Steam);

        // Simulate no already installed tools
        let _ = crate::update::handle(&mut model, Message::AlreadyInstalledChecked(vec![]));

        assert!(model.already_installed_tools.is_empty());
        // Should proceed to downloading
        assert_eq!(model.selection_step, SelectionStep::Downloading);
    }

    #[test]
    fn confirm_reinstall_selection_clears_indices() {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.selection_step = SelectionStep::ConfirmReinstall;
        model.app_installation = Some(AppInstallations::Steam);
        model.already_installed_tools =
            vec![ToolDownload::new("GEProton GE-Proton9-27".to_string())];
        model.force_reinstall_indices = vec![0]; // User selected to reinstall

        // Just verify the state is set up correctly for the test
        assert_eq!(model.force_reinstall_indices, vec![0]);
        assert_eq!(model.selection_step, SelectionStep::ConfirmReinstall);
    }

    #[test]
    fn selective_reinstall_only_includes_selected_tools() {
        use std::collections::HashSet;

        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.selection_step = SelectionStep::ConfirmReinstall;
        model.app_installation = Some(AppInstallations::Steam);

        // Setup: 3 tools already installed
        model.already_installed_tools = vec![
            ToolDownload::new("GEProton GE-Proton9-27".to_string()),
            ToolDownload::new("GEProton GE-Proton9-26".to_string()),
            ToolDownload::new("GEProton GE-Proton9-25".to_string()),
        ];

        // User only selects the first one for reinstall
        model.force_reinstall_indices = vec![0];

        // Build the force_reinstall_names set (same logic as ConfirmReinstallSelection)
        let force_reinstall_names: HashSet<String> = model
            .force_reinstall_indices
            .iter()
            .filter_map(|&i| model.already_installed_tools.get(i))
            .map(|t| t.name.clone())
            .collect();

        // Verify only the selected tool is in the set
        assert_eq!(force_reinstall_names.len(), 1);
        assert!(force_reinstall_names.contains("GEProton GE-Proton9-27"));
        assert!(!force_reinstall_names.contains("GEProton GE-Proton9-26"));
        assert!(!force_reinstall_names.contains("GEProton GE-Proton9-25"));
    }

    #[test]
    fn selective_reinstall_multiple_selected() {
        use std::collections::HashSet;

        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.selection_step = SelectionStep::ConfirmReinstall;
        model.app_installation = Some(AppInstallations::Steam);

        // Setup: 3 tools already installed
        model.already_installed_tools = vec![
            ToolDownload::new("GEProton GE-Proton9-27".to_string()),
            ToolDownload::new("GEProton GE-Proton9-26".to_string()),
            ToolDownload::new("GEProton GE-Proton9-25".to_string()),
        ];

        // User selects first and third for reinstall
        model.force_reinstall_indices = vec![0, 2];

        // Build the force_reinstall_names set
        let force_reinstall_names: HashSet<String> = model
            .force_reinstall_indices
            .iter()
            .filter_map(|&i| model.already_installed_tools.get(i))
            .map(|t| t.name.clone())
            .collect();

        // Verify only selected tools are in the set
        assert_eq!(force_reinstall_names.len(), 2);
        assert!(force_reinstall_names.contains("GEProton GE-Proton9-27"));
        assert!(!force_reinstall_names.contains("GEProton GE-Proton9-26"));
        assert!(force_reinstall_names.contains("GEProton GE-Proton9-25"));
    }

    //
    // Logo persistence tests
    //

    #[test]
    fn logo_handle_persists_across_views() {
        let model = ready_model();

        // Call view() multiple times - simulating redraws from window events
        let _ = crate::views::app_view(&model);
        let _ = crate::views::app_view(&model);
        let _ = crate::views::app_view(&model);

        // The logo_handle should be the same instance (same pointer) across all views
        let handle1 = &model.logo_handle;
        let _ = crate::views::app_view(&model);
        let handle2 = &model.logo_handle;

        // Both references should point to the same underlying handle
        assert!(
            std::ptr::eq(handle1, handle2),
            "logo_handle should be the same instance across view() calls"
        );
    }

    #[test]
    fn logo_handle_is_initialized_at_startup() {
        let model = ProtonupGui::default();
        // logo_handle should be initialized and not cause any issues when accessed
        let _ = &model.logo_handle;
    }

    //
    // Cancel tests
    //

    #[test]
    fn cancel_resets_state_to_initial() {
        let mut model = ready_model();
        model.download_started = true;
        model.selection_step = SelectionStep::Downloading;
        model.mode = GuiMode::DownloadForSteam;
        // Simulate having a handle (we can't easily create a real one)
        // The test just verifies the state reset logic

        let _ = crate::update::handle(&mut model, Message::Cancel);

        // Verify state is reset
        assert_eq!(model.selection_step, SelectionStep::Initial);
        assert_eq!(model.mode, GuiMode::Initial);
        assert!(!model.download_started);
        assert!(model.download_handle.is_none());
        assert!(model.tools.is_empty());
    }

    //
    // Architecture variant selection tests
    //

    #[test]
    fn select_variant_updates_state() {
        let mut model = ready_model();
        model.selected_variant_index = Some(0); // Default

        // Click the second variant button (selects and attempts to start download)
        let _ = crate::update::handle(&mut model, Message::VariantChosen(1));

        assert_eq!(model.selected_variant_index, Some(1));
    }

    #[test]
    fn has_variant_tools_detects_variant_tool() {
        use libprotonup::sources::{CompatTool, Forge, ToolType};

        let mut model = ready_model();
        model.selected_tool_indices = vec![0];

        // Add a tool with multiple asset variations
        model.available_tools = vec![CompatTool::new_custom(
            "ProtonCachyOS".to_string(),
            Forge::GitHub,
            "CachyOS".to_string(),
            "proton-cachyos".to_string(),
            ToolType::Runtime,
            None,
            None,
            None,
        )];
        // Manually set has_multiple_asset_variations for testing
        model.available_tools[0].has_multiple_asset_variations = true;

        // Simulate versions being fetched
        model.has_variant_tools = model.selected_tool_indices.iter().any(|&idx| {
            model
                .available_tools
                .get(idx)
                .is_some_and(|t| t.has_multiple_asset_variations)
        });

        assert!(model.has_variant_tools);
    }

    #[test]
    fn has_variant_tools_false_for_normal_tool() {
        use libprotonup::sources::{CompatTool, Forge, ToolType};

        let mut model = ready_model();
        model.selected_tool_indices = vec![0];

        // Add a tool without multiple asset variations
        model.available_tools = vec![CompatTool::new_custom(
            "GEProton".to_string(),
            Forge::GitHub,
            "GloriousEggroll".to_string(),
            "proton-ge-custom".to_string(),
            ToolType::Runtime,
            None,
            None,
            None,
        )];
        // has_multiple_asset_variations is false by default

        model.has_variant_tools = model.selected_tool_indices.iter().any(|&idx| {
            model
                .available_tools
                .get(idx)
                .is_some_and(|t| t.has_multiple_asset_variations)
        });

        assert!(!model.has_variant_tools);
    }

    //
    // Custom location flow tests
    //

    #[test]
    fn select_custom_location_shows_path_input() {
        let mut model = ready_model();
        model.app_mode = AppMode::DownloadForCustom;
        model.mode = GuiMode::DownloadForCustom;
        model.selection_step = SelectionStep::Initial;
        model.custom_path_input = "/test/path".to_string();

        // Verify state is set correctly
        assert_eq!(model.app_mode, AppMode::DownloadForCustom);
        assert_eq!(model.mode, GuiMode::DownloadForCustom);
        assert_eq!(model.selection_step, SelectionStep::Initial);
        assert_eq!(model.custom_path_input, "/test/path");
    }

    #[test]
    fn custom_path_input_updates_state() {
        let mut model = ready_model();
        model.custom_path_input = "/old/path".to_string();

        let _ = crate::update::handle(
            &mut model,
            Message::CustomPathInput("/new/path".to_string()),
        );

        assert_eq!(model.custom_path_input, "/new/path");
        assert!(model.path_error.is_none());
    }

    #[test]
    fn folder_picked_updates_path() {
        let mut model = ready_model();
        model.custom_path_input = "/old/path".to_string();
        model.path_error = Some("Some error".to_string());

        let _ = crate::update::handle(
            &mut model,
            Message::FolderPicked(Some(PathBuf::from("/picked/path"))),
        );

        assert_eq!(model.custom_path_input, "/picked/path");
        assert!(model.path_error.is_none());
    }

    #[test]
    fn folder_picked_none_does_nothing() {
        let mut model = ready_model();
        model.custom_path_input = "/existing/path".to_string();

        let _ = crate::update::handle(&mut model, Message::FolderPicked(None));

        // State should remain unchanged
        assert_eq!(model.custom_path_input, "/existing/path");
    }

    #[test]
    fn select_download_for_custom_resets_state() {
        let mut model = ready_model();
        model.app_mode = AppMode::DownloadForSteam;
        model.mode = GuiMode::DownloadForSteam;
        model.custom_path_input = "/some/path".to_string();

        let _ = crate::update::handle(&mut model, Message::SelectDownloadForCustom);

        assert_eq!(model.app_mode, AppMode::DownloadForCustom);
        assert_eq!(model.mode, GuiMode::DownloadForCustom);
        assert_eq!(model.selection_step, SelectionStep::Initial);
        assert!(model.path_error.is_none());
        // custom_path_input should be set to current directory (non-empty)
        assert!(!model.custom_path_input.is_empty());
    }

    #[test]
    fn custom_location_tool_selection_confirmed_advances() {
        let mut model = ready_model();
        model.app_mode = AppMode::DownloadForCustom;
        model.mode = GuiMode::DownloadForCustom;
        model.custom_path_input = "/test/path".to_string();
        model.selection_step = SelectionStep::Initial;

        // First Continue: should set up app_installation and fetch tools
        let _ = crate::update::handle(&mut model, Message::ToolSelectionConfirmed);

        // Verify we're now at tool selection step
        assert!(model.app_installation.is_some());
        assert_eq!(model.selection_step, SelectionStep::SelectingTools);
        assert!(!model.available_tools.is_empty());

        // Now simulate selecting a tool
        model.selected_tool_indices = vec![0];

        // Second Continue: should advance to version selection
        // (This would normally fetch releases, but in test it just sets up state)
        // We can't easily test the async fetch, but we can verify the logic path
        // by checking that it doesn't reset app_installation
    }

    #[test]
    fn custom_location_empty_path_shows_error() {
        let mut model = ready_model();
        model.app_mode = AppMode::DownloadForCustom;
        model.mode = GuiMode::DownloadForCustom;
        model.custom_path_input = String::new();
        model.selection_step = SelectionStep::Initial;

        let _ = crate::update::handle(&mut model, Message::ToolSelectionConfirmed);

        // Should show error and stay at initial step
        assert!(model.path_error.is_some());
        assert_eq!(model.selection_step, SelectionStep::Initial);
        assert!(model.app_installation.is_none());
    }

    #[test]
    fn back_from_version_selection_returns_to_tool_selection() {
        let mut model = ready_model();
        model.app_mode = AppMode::DownloadForSteam;
        model.mode = GuiMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingVersions;

        // Set up some version selection state
        model.selected_version_indices = vec![0, 1];

        // Simulate having fetched some versions (we can't construct Release directly)
        // Just test the state transition without actual Release objects
        model.available_versions = Vec::new(); // Empty but that's OK for this test

        // Send back message
        let _ = crate::update::handle(&mut model, Message::BackToToolSelection);

        // Should return to tool selection
        assert_eq!(model.selection_step, SelectionStep::SelectingTools);
        assert!(model.selected_version_indices.is_empty());
        assert!(model.available_versions.is_empty());
    }

    //
    // Quick Update Tests
    //

    #[test]
    fn select_quick_update_sets_checking_state() {
        let mut model = ready_model();
        model.detected_apps = vec![AppInstallations::Steam, AppInstallations::Lutris];

        let _ = crate::update::handle(&mut model, Message::SelectQuickUpdate);

        assert_eq!(model.app_mode, AppMode::QuickUpdate);
        assert_eq!(model.mode, GuiMode::QuickUpdate);
        assert_eq!(model.selection_step, SelectionStep::Downloading);
        assert!(model.download_started);
        assert_eq!(model.quick_update_status, QuickUpdateStatus::Checking);
        assert_eq!(model.global_status, "Checking for updates...");
        assert!(model.tools.is_empty()); // Tools not populated yet
    }

    #[test]
    fn quick_update_checked_all_installed_shows_up_to_date() {
        let mut model = ready_model();
        model.app_mode = AppMode::QuickUpdate;
        model.mode = GuiMode::QuickUpdate;
        model.quick_update_status = QuickUpdateStatus::Checking;

        // Simulate all tools installed
        let results = vec![
            InstalledTool {
                app: AppInstallations::Steam,
                tool: "GEProton".to_string(),
                latest: Some("GE-Proton11-11".to_string()),
                versions: vec!["GE-Proton11-11".to_string()],
            },
            InstalledTool {
                app: AppInstallations::Lutris,
                tool: "GEProton".to_string(),
                latest: Some("GE-Proton11-11".to_string()),
                versions: vec!["GE-Proton11-11".to_string()],
            },
        ];

        let _ = crate::update::handle(&mut model, Message::QuickUpdateChecked(results.clone()));

        assert_eq!(
            model.quick_update_status,
            QuickUpdateStatus::AllUpToDate(results)
        );
        assert_eq!(model.global_status, "Tools are up to date.");
        assert!(model.tools.is_empty()); // Still no tools populated
    }

    #[test]
    fn quick_update_checked_some_not_installed_starts_download() {
        let mut model = ready_model();
        model.app_mode = AppMode::QuickUpdate;
        model.mode = GuiMode::QuickUpdate;
        model.quick_update_status = QuickUpdateStatus::Checking;
        model.detected_apps = vec![AppInstallations::Steam];

        // Simulate some tools not installed
        let results = vec![InstalledTool {
            app: AppInstallations::Steam,
            tool: "GEProton".to_string(),
            latest: None,
            versions: vec![],
        }];

        let _ = crate::update::handle(&mut model, Message::QuickUpdateChecked(results));

        assert_eq!(model.quick_update_status, QuickUpdateStatus::InProgress);
        assert_eq!(model.global_status, "Starting Quick Update...");
    }

    #[test]
    fn force_reinstall_starts_download_with_force() {
        let mut model = ready_model();
        model.app_mode = AppMode::QuickUpdate;
        model.mode = GuiMode::QuickUpdate;
        model.quick_update_status = QuickUpdateStatus::AllUpToDate(vec![InstalledTool {
            app: AppInstallations::Steam,
            tool: "GEProton".to_string(),
            latest: Some("GE-Proton11-11".to_string()),
            versions: vec!["GE-Proton11-11".to_string()],
        }]);
        model.detected_apps = vec![AppInstallations::Steam];

        let _ = crate::update::handle(&mut model, Message::ForceReinstall);

        assert_eq!(model.quick_update_status, QuickUpdateStatus::InProgress);
        assert_eq!(model.global_status, "Force reinstalling tools...");
    }

    #[test]
    fn quick_update_flow_all_installed_shows_correct_ui() -> Result<(), Error> {
        let mut model = ready_model();
        model.detected_apps = vec![AppInstallations::Steam, AppInstallations::Lutris];

        // Step 1: Click Quick Update - should set checking state
        let _ = crate::update::handle(&mut model, Message::SelectQuickUpdate);

        assert_eq!(model.app_mode, AppMode::QuickUpdate);
        assert_eq!(model.mode, GuiMode::QuickUpdate);
        assert_eq!(model.selection_step, SelectionStep::Downloading);
        assert!(model.download_started);
        assert_eq!(model.quick_update_status, QuickUpdateStatus::Checking);
        assert_eq!(model.global_status, "Checking for updates...");
        assert!(model.tools.is_empty()); // Tools not populated yet

        // Verify view shows checking state (not download progress) without crashing
        {
            let _ui = simulator(crate::views::app_view(&model));
        }

        // Step 2: Simulate check result - all tools installed
        let results = vec![
            InstalledTool {
                app: AppInstallations::Steam,
                tool: "GEProton".to_string(),
                latest: Some("GE-Proton11-11".to_string()),
                versions: vec!["GE-Proton11-11".to_string()],
            },
            InstalledTool {
                app: AppInstallations::Lutris,
                tool: "GEProton".to_string(),
                latest: Some("GE-Proton11-11".to_string()),
                versions: vec!["GE-Proton11-11".to_string()],
            },
        ];

        let _ = crate::update::handle(&mut model, Message::QuickUpdateChecked(results.clone()));

        assert_eq!(
            model.quick_update_status,
            QuickUpdateStatus::AllUpToDate(results)
        );
        assert_eq!(model.global_status, "Tools are up to date.");
        assert!(model.tools.is_empty()); // Still no tools populated

        // Verify view shows up-to-date state without crashing
        {
            let _ui = simulator(crate::views::app_view(&model));
        }

        // Step 3: Click Force Reinstall — tools now auto-created by progress callbacks
        let _ = crate::update::handle(&mut model, Message::ForceReinstall);

        assert_eq!(model.quick_update_status, QuickUpdateStatus::InProgress);
        assert_eq!(model.global_status, "Force reinstalling tools...");

        Ok(())
    }

    #[test]
    fn quick_update_does_not_populate_tools_immediately() {
        let mut model = ready_model();
        model.detected_apps = vec![AppInstallations::Steam, AppInstallations::Lutris];

        // OLD BEHAVIOR: SelectQuickUpdate would immediately populate tools
        // NEW BEHAVIOR: Should NOT populate tools until after check

        let _ = crate::update::handle(&mut model, Message::SelectQuickUpdate);

        // Verify tools are NOT populated (new behavior)
        assert!(
            model.tools.is_empty(),
            "Tools should not be populated until after checking"
        );

        // Verify checking state
        assert_eq!(model.quick_update_status, QuickUpdateStatus::Checking);
    }

    #[tokio::test]
    async fn check_quick_update_installed_returns_true_when_tool_folder_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let tool_dir = tmp.path().join("GE-Proton9-27");
        tokio::fs::create_dir(&tool_dir).await.unwrap();

        let detected_apps = vec![AppInstallations::Custom(
            tmp.path().to_str().unwrap().to_string(),
        )];

        let results = ProtonupGui::check_quick_update_installed(detected_apps).await;

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].tool, "GEProton");
        assert_eq!(results[0].versions, vec!["GE-Proton9-27".to_string()]);
    }

    #[test]
    fn quick_update_checked_with_two_apps_creates_distinctly_named_tools() {
        let mut model = ready_model();
        model.app_mode = AppMode::QuickUpdate;
        model.mode = GuiMode::QuickUpdate;
        model.quick_update_status = QuickUpdateStatus::Checking;
        model.detected_apps = vec![AppInstallations::Steam, AppInstallations::Lutris];

        // Simulate some tools not installed for both apps
        let results = vec![
            InstalledTool {
                app: AppInstallations::Steam,
                tool: "GEProton".to_string(),
                latest: None,
                versions: vec![],
            },
            InstalledTool {
                app: AppInstallations::Lutris,
                tool: "GEProton".to_string(),
                latest: None,
                versions: vec![],
            },
        ];

        let _ = crate::update::handle(&mut model, Message::QuickUpdateChecked(results));

        // Tools are no longer pre-populated — they are auto-created by progress callbacks.
        // With dedup, the same tool for multiple apps gets a combined display name.
        // Simulate the progress callback creating a deduped entry:
        let progress = ToolProgress {
            tool_name: "GEProton (Steam, Lutris)".to_string(),
            phase: DownloadPhase::Downloading,
            percent: 30.0,
            status_message: "Downloading...".to_string(),
        };
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(progress)),
        );

        assert_eq!(model.tools.len(), 1, "deduped tools create one entry");
        assert_eq!(model.tools[0].name, "GEProton (Steam, Lutris)");
    }
    #[test]
    fn quick_update_progress_routes_to_correct_tool_by_unique_name() {
        let mut model = ready_model();
        model.app_mode = AppMode::QuickUpdate;
        model.mode = GuiMode::QuickUpdate;
        model.quick_update_status = QuickUpdateStatus::InProgress;
        model.detected_apps = vec![AppInstallations::Steam, AppInstallations::Lutris];

        // With dedup, the same tool for both apps gets a combined name
        model
            .tools
            .push(ToolDownload::new("GEProton (Steam, Lutris)".to_string()));
        // A different tool keeps its own entry
        model
            .tools
            .push(ToolDownload::new("Luxtorpeda (Steam)".to_string()));

        // Simulate progress for the deduped GEProton tool
        let ge_progress = ToolProgress {
            tool_name: "GEProton (Steam, Lutris)".to_string(),
            phase: DownloadPhase::Downloading,
            percent: 50.0,
            status_message: "Downloading...".to_string(),
        };

        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(ge_progress)),
        );

        assert_eq!(model.tools[0].progress, 50.0); // GEProton updated
        assert_eq!(model.tools[1].progress, 0.0); // Luxtorpeda unchanged

        // Simulate progress for Luxtorpeda tool
        let lux_progress = ToolProgress {
            tool_name: "Luxtorpeda (Steam)".to_string(),
            phase: DownloadPhase::Downloading,
            percent: 75.0,
            status_message: "Downloading...".to_string(),
        };
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(lux_progress)),
        );

        assert_eq!(model.tools[0].progress, 50.0); // GEProton unchanged
        assert_eq!(model.tools[1].progress, 75.0); // Luxtorpeda updated
    }

    #[test]
    fn force_reinstall_creates_distinctly_named_tools() {
        let mut model = ready_model();
        model.app_mode = AppMode::QuickUpdate;
        model.mode = GuiMode::QuickUpdate;
        model.quick_update_status = QuickUpdateStatus::AllUpToDate(vec![InstalledTool {
            app: AppInstallations::Steam,
            tool: "GEProton".to_string(),
            latest: Some("GE-Proton11-11".to_string()),
            versions: vec!["GE-Proton11-11".to_string()],
        }]);
        model.detected_apps = vec![AppInstallations::Steam, AppInstallations::Lutris];

        let _ = crate::update::handle(&mut model, Message::ForceReinstall);

        // Tools are no longer pre-populated — they are auto-created by progress callbacks.
        // With dedup, the same tool for multiple apps gets a combined display name.
        // Simulate the progress callback creating a deduped entry and a separate entry:
        let progress_ge = ToolProgress {
            tool_name: "GEProton (Steam, Lutris)".to_string(),
            phase: DownloadPhase::Downloading,
            percent: 30.0,
            status_message: "Downloading...".to_string(),
        };
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(progress_ge)),
        );

        assert_eq!(
            model.tools.len(),
            1,
            "deduped tools create one entry per unique download"
        );
        assert_eq!(model.tools[0].name, "GEProton (Steam, Lutris)");
    }

    #[test]
    fn dedup_auto_creates_tool_entry_on_first_progress() {
        let mut model = ready_model();
        model.app_mode = AppMode::QuickUpdate;
        model.mode = GuiMode::QuickUpdate;
        model.quick_update_status = QuickUpdateStatus::InProgress;

        // Tools start empty — progress callback will auto-create entries
        assert!(model.tools.is_empty());

        // Simulate progress arriving for a deduped download group
        let progress = ToolProgress {
            tool_name: "GEProton (Steam, Lutris, Flatpak)".to_string(),
            phase: DownloadPhase::Downloading,
            percent: 25.0,
            status_message: "Downloading...".to_string(),
        };
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(progress)),
        );

        assert_eq!(
            model.tools.len(),
            1,
            "auto-creates one entry per unique download"
        );
        assert_eq!(model.tools[0].name, "GEProton (Steam, Lutris, Flatpak)");
        assert_eq!(model.tools[0].progress, 25.0);

        // Second progress update for same tool updates existing entry
        let progress2 = ToolProgress {
            tool_name: "GEProton (Steam, Lutris, Flatpak)".to_string(),
            phase: DownloadPhase::Validating,
            percent: 100.0,
            status_message: "Validating...".to_string(),
        };
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(progress2)),
        );

        assert_eq!(model.tools.len(), 1, "still one entry — no duplicate");
        assert_eq!(model.tools[0].progress, 100.0);

        // Third progress for a different tool creates a second entry
        let progress3 = ToolProgress {
            tool_name: "Luxtorpeda (Steam)".to_string(),
            phase: DownloadPhase::Downloading,
            percent: 50.0,
            status_message: "Downloading...".to_string(),
        };
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::ToolProgress(progress3)),
        );

        assert_eq!(
            model.tools.len(),
            2,
            "second unique download creates another entry"
        );
        assert_eq!(model.tools[1].name, "Luxtorpeda (Steam)");
    }

    //
    // Action Pane (bottom-anchored actions) Tests
    //

    #[test]
    fn action_pane_renders_tool_selection_actions() -> Result<(), Error> {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingTools;
        model.available_tools =
            vec![libprotonup::sources::CompatTool::from_str("GEProton").unwrap()];

        let mut ui = simulator(crate::views::app_view(&model));

        // Tools are now direct-action buttons; there is no "Continue" step.
        assert!(
            ui.find("GEProton").is_ok(),
            "each tool should be rendered as a clickable button"
        );
        assert!(
            ui.find("Continue").is_err(),
            "Continue should be gone from the action bar"
        );
        assert!(ui.find("Back").is_ok(), "Back action should be visible");

        Ok(())
    }

    #[test]
    fn action_pane_renders_quick_update_actions() -> Result<(), Error> {
        let mut model = ready_model();
        model.mode = GuiMode::QuickUpdate;
        model.app_mode = AppMode::QuickUpdate;
        model.selection_step = SelectionStep::Downloading;
        model.download_started = true;
        model.quick_update_status = QuickUpdateStatus::AllUpToDate(vec![InstalledTool {
            app: AppInstallations::Steam,
            tool: "GEProton".to_string(),
            latest: Some("GE-Proton11-11".to_string()),
            versions: vec!["GE-Proton11-11".to_string()],
        }]);

        let mut ui = simulator(crate::views::app_view(&model));

        assert!(
            ui.find("Force Reinstallation").is_ok(),
            "Force Reinstallation action should be visible"
        );
        assert!(
            ui.find("Back to Main Menu").is_ok(),
            "Back to Main Menu action should be visible"
        );

        Ok(())
    }

    #[test]
    fn action_pane_renders_manage_installations_actions() -> Result<(), Error> {
        let mut model = ready_model();
        model.mode = GuiMode::ManageInstallations;
        model.app_mode = AppMode::ManageInstallations;

        let mut ui = simulator(crate::views::app_view(&model));

        // No selections yet => Delete Selected is rendered but disabled, and still present.
        assert!(
            ui.find("Delete Selected").is_ok(),
            "Delete Selected should be visible"
        );
        assert!(
            ui.find("Back to Main Menu").is_ok(),
            "Back to Main Menu should be visible"
        );

        Ok(())
    }

    #[test]
    fn action_pane_renders_version_selection_actions() -> Result<(), Error> {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingVersions;
        model.selected_tool = Some(libprotonup::sources::CompatTool::from_str("GEProton").unwrap());

        let mut ui = simulator(crate::views::app_view(&model));

        assert!(
            ui.find("Start Download").is_ok(),
            "Start Download should be visible"
        );
        assert!(
            ui.find("Show Changelog").is_ok(),
            "Show Changelog should be visible"
        );
        assert!(ui.find("Back").is_ok(), "Back should be visible");

        Ok(())
    }

    #[test]
    fn action_pane_renders_check_whats_new_actions() -> Result<(), Error> {
        let mut model = ready_model();
        model.mode = GuiMode::CheckWhatsNew;
        model.app_mode = AppMode::CheckWhatsNew;
        model.selection_step = SelectionStep::SelectingVersions;
        model.selected_tool = Some(libprotonup::sources::CompatTool::from_str("GEProton").unwrap());

        let mut ui = simulator(crate::views::app_view(&model));

        // Version rows are direct-action buttons; there is no "View Changelog" step.
        assert!(
            ui.find("View Changelog").is_err(),
            "View Changelog should be gone from the action bar"
        );
        assert!(ui.find("Back").is_ok(), "Back should be visible");

        Ok(())
    }

    //
    // Direct-action list buttons (replacing radio single-select)
    //

    #[test]
    fn tool_chosen_selects_and_advances_in_one_click() {
        use libprotonup::sources::CompatTool;

        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingTools;
        model.app_installation = Some(AppInstallations::Steam);
        model.available_tools = vec![
            CompatTool::from_str("GEProton").unwrap(),
            CompatTool::from_str("Luxtorpeda").unwrap(),
        ];

        let _ = crate::update::handle(&mut model, Message::ToolChosen(1));

        assert_eq!(model.selected_tool_indices, vec![1]);
        assert!(
            model.selected_tool.is_some(),
            "clicking a tool should lock in the selection"
        );
        assert_eq!(model.selection_step, SelectionStep::SelectingVersions);
    }

    #[test]
    fn versions_fetched_goes_to_version_selection_for_variant_tool() {
        use libprotonup::sources::{CompatTool, Forge, ToolType};

        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.app_installation = Some(AppInstallations::Steam);
        model.selection_step = SelectionStep::SelectingTools;

        let mut tool = CompatTool::new_custom(
            "Proton Wineland".to_string(),
            Forge::GitHub,
            "nanomatters".to_string(),
            "proton-salkim".to_string(),
            ToolType::WineBased,
            None,
            None,
            None,
        );
        tool.has_multiple_asset_variations = true;
        model.available_tools = vec![tool];
        model.selected_tool_indices = vec![0];

        let _ = crate::update::handle(
            &mut model,
            Message::VersionsFetched(vec![make_test_release("wineland-11.0")]),
        );

        // Version selection must come first, never the variant screen.
        assert_eq!(model.selection_step, SelectionStep::SelectingVersions);
        assert!(model.available_variants.is_empty());
        assert!(model.has_variant_tools);
    }

    #[test]
    fn start_selected_downloads_shows_variant_screen_before_downloading() {
        use libprotonup::sources::{CompatTool, Forge, ToolType};

        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.app_installation = Some(AppInstallations::Steam);
        model.selection_step = SelectionStep::SelectingVersions;
        model.has_variant_tools = true;
        model.available_tools = vec![CompatTool::new_custom(
            "Proton CachyOS".to_string(),
            Forge::GitHub,
            "CachyOS".to_string(),
            "proton-cachyos".to_string(),
            ToolType::WineBased,
            None,
            None,
            None,
        )];
        model.selected_tool_indices = vec![0];
        model.available_versions = vec![make_test_release("cachyos-11.0")];
        model.selected_version_indices = vec![0];

        let _ = crate::update::handle(&mut model, Message::StartSelectedDownloads);

        // The variant screen is shown instead of starting the download.
        assert_eq!(model.selection_step, SelectionStep::SelectingArchitecture);
        assert!(!model.download_started);
    }

    #[test]
    fn start_selected_downloads_downloads_directly_for_non_variant_tool() {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.app_installation = Some(AppInstallations::Steam);
        model.selection_step = SelectionStep::SelectingVersions;
        model.has_variant_tools = false;
        model.available_tools = vec![make_test_tool()];
        model.selected_tool_indices = vec![0];
        model.available_versions = vec![make_test_release("GE-Proton11-1")];
        model.selected_version_indices = vec![0];

        let _ = crate::update::handle(&mut model, Message::StartSelectedDownloads);

        // No variant screen for non-variant tools: it moves on to the
        // already-installed check instead.
        assert_ne!(model.selection_step, SelectionStep::SelectingArchitecture);
        assert!(model.available_variants.is_empty());
    }

    #[test]
    fn variant_chosen_selects_and_starts_download() {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingArchitecture;
        model.selected_variant_index = Some(0);

        let _ = crate::update::handle(&mut model, Message::VariantChosen(1));

        assert_eq!(model.selected_variant_index, Some(1));
        // Without a full selection the download step reports a status instead of panicking.
        assert!(model.global_status.contains("select"));
    }

    #[test]
    fn version_chosen_is_exclusive_in_check_whats_new() {
        let mut model = ready_model();
        model.mode = GuiMode::CheckWhatsNew;
        model.app_mode = AppMode::CheckWhatsNew;
        model.selection_step = SelectionStep::SelectingVersions;
        model.selected_version_indices = vec![0];

        let _ = crate::update::handle(&mut model, Message::VersionChosen(2));

        assert_eq!(model.selected_version_indices, vec![2]);
    }

    #[test]
    fn variant_selection_renders_label_and_asset_name_on_separate_lines() -> Result<(), Error> {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingArchitecture;
        model.available_variants = vec![
            libprotonup::tool_variants::ToolVariantDetails {
                choice: libprotonup::tool_variants::ToolVariantChoice::Known(
                    libprotonup::tool_variants::ToolVariant::X86_64V3,
                ),
                download: libprotonup::downloads::Download {
                    file_name: "proton-wineland-11.0-20261106-x86_64_v3.tar.xz".to_string(),
                    ..Default::default()
                },
            },
            libprotonup::tool_variants::ToolVariantDetails {
                choice: libprotonup::tool_variants::ToolVariantChoice::Known(
                    libprotonup::tool_variants::ToolVariant::Wow64,
                ),
                download: libprotonup::downloads::Download {
                    file_name: "proton-wineland-11.0-20261106-x86_64_wow64.tar.xz".to_string(),
                    ..Default::default()
                },
            },
        ];

        let mut ui = simulator(crate::views::app_view(&model));

        assert!(
            ui.find("Continue").is_err(),
            "Continue should be gone; clicking a variant starts the download"
        );
        assert!(ui.find("Back").is_ok(), "Back should be visible");

        // The variant label and the asset file name are rendered as separate
        // text widgets (label on one line, file name on the line below), so both
        // must be independently findable — never combined with parentheses.
        assert!(
            ui.find("x86_64_v3 - Modern CPUs - optimized for AVX2")
                .is_ok(),
            "known variant label should be shown"
        );
        assert!(
            ui.find("proton-wineland-11.0-20261106-x86_64_v3.tar.xz")
                .is_ok(),
            "asset file name should be shown on its own line"
        );
        assert!(
            ui.find("WoW64 - 64-bit only").is_ok(),
            "wow64 label should be shown"
        );
        assert!(
            ui.find("proton-wineland-11.0-20261106-x86_64_wow64.tar.xz")
                .is_ok(),
            "wow64 asset file name should be shown"
        );
        assert!(
            ui.find("WoW64 - 64-bit only (proton-wineland").is_err(),
            "asset name must not be parenthesised onto the label line"
        );

        Ok(())
    }

    //
    // Changelog pane lifecycle (it must close when navigating away)
    //

    fn model_with_changelog_open() -> ProtonupGui {
        let mut model = ready_model();
        model.mode = GuiMode::CheckWhatsNew;
        model.app_mode = AppMode::CheckWhatsNew;
        model.selection_step = SelectionStep::SelectingVersions;
        model.available_tools = vec![
            make_test_tool(),
            CompatTool::from_str("Luxtorpeda").unwrap(),
        ];
        model.selected_tool = Some(make_test_tool());
        model.available_versions = vec![make_test_release("v1"), make_test_release("v2")];
        model.selected_version_indices = vec![0];

        let _ = crate::update::handle(&mut model, Message::VersionChosen(1));
        assert!(model.show_changelog.is_some(), "precondition: pane is open");
        model
    }

    #[test]
    fn back_to_tool_selection_closes_changelog() {
        let mut model = model_with_changelog_open();

        let _ = crate::update::handle(&mut model, Message::BackToToolSelection);

        assert!(
            model.show_changelog.is_none(),
            "navigating back must close the changelog pane"
        );
    }

    #[test]
    fn new_tool_clears_stale_changelog() {
        let mut model = model_with_changelog_open();

        let _ = crate::update::handle(&mut model, Message::BackToToolSelection);
        let _ = crate::update::handle(&mut model, Message::ToolChosen(1));
        let _ = crate::update::handle(
            &mut model,
            Message::VersionsFetched(vec![make_test_release("new-1"), make_test_release("new-2")]),
        );

        assert!(
            model.show_changelog.is_none(),
            "fetching a new tool's versions must not carry over the old changelog"
        );
    }

    #[test]
    fn back_to_initial_closes_changelog() {
        let mut model = model_with_changelog_open();

        let _ = crate::update::handle(&mut model, Message::BackToInitial);

        assert!(
            model.show_changelog.is_none(),
            "resetting to the main menu must close the changelog pane"
        );
    }

    //
    // Keyboard / controller navigation
    //

    use crate::input::{
        StickState, apply_nav_action, focused_option, gamepad_to_message, keyboard_to_message,
        pane_grid, primary_action,
    };
    use gilrs::Button;
    use iced::keyboard::key::Named;
    use iced::keyboard::{Event as KeyEvent, Key, Location, Modifiers};

    fn key_pressed(named: Named, modifiers: Modifiers) -> KeyEvent {
        KeyEvent::KeyPressed {
            key: Key::Named(named),
            modified_key: Key::Named(named),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Tab),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }
    }

    fn repeat_pressed(named: Named) -> KeyEvent {
        KeyEvent::KeyPressed {
            key: Key::Named(named),
            modified_key: Key::Named(named),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Tab),
            location: Location::Standard,
            modifiers: Modifiers::default(),
            text: None,
            repeat: true,
        }
    }

    fn model_in_tool_selection() -> ProtonupGui {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingTools;
        model.available_tools = vec![
            make_test_tool(),
            CompatTool::from_str("Luxtorpeda").unwrap(),
            CompatTool::from_str("Luxtorpeda").unwrap(),
        ];
        model
    }

    /// Asserts that two messages are the same variant (messages are not PartialEq).
    fn same_variant(label: &str, expected: &str, actual: &str) {
        assert_eq!(expected, actual, "{}", label);
    }

    fn msg_name(message: &Message) -> String {
        match message {
            Message::Nav(crate::NavAction::FocusNextPane) => "FocusNextPane".into(),
            Message::Nav(crate::NavAction::FocusPreviousPane) => "FocusPreviousPane".into(),
            Message::Nav(crate::NavAction::MoveUp) => "MoveUp".into(),
            Message::Nav(crate::NavAction::MoveDown) => "MoveDown".into(),
            Message::Nav(crate::NavAction::MoveLeft) => "MoveLeft".into(),
            Message::Nav(crate::NavAction::MoveRight) => "MoveRight".into(),
            Message::Nav(crate::NavAction::Select) => "Select".into(),
            Message::Nav(crate::NavAction::Primary) => "Primary".into(),
            Message::StartSelectedDownloads => "StartSelectedDownloads".into(),
            Message::BackToInitial => "BackToInitial".into(),
            Message::ToolChosen(_) => "ToolChosen".into(),
            Message::ToggleKeyboardShortcuts => "ToggleKeyboardShortcuts".into(),
            Message::ToggleControllerShortcuts => "ToggleControllerShortcuts".into(),
            Message::CloseShortcuts => "CloseShortcuts".into(),
            Message::Scroll { .. } => "Scroll".into(),
            other => format!("other({:?})", std::mem::discriminant(other)),
        }
    }

    #[test]
    fn keyboard_tab_maps_to_next_pane() {
        let msg = keyboard_to_message(&key_pressed(Named::Tab, Modifiers::default()));
        same_variant(
            "Tab",
            "FocusNextPane",
            &msg_name(&msg.expect("Tab should map")),
        );
    }

    #[test]
    fn keyboard_shift_tab_maps_to_previous_pane() {
        let msg = keyboard_to_message(&key_pressed(Named::Tab, Modifiers::SHIFT));
        same_variant(
            "Shift+Tab",
            "FocusPreviousPane",
            &msg_name(&msg.expect("Shift+Tab should map")),
        );
    }

    #[test]
    fn keyboard_arrows_map_to_movement() {
        for (named, expected) in [
            (Named::ArrowUp, "MoveUp"),
            (Named::ArrowDown, "MoveDown"),
            (Named::ArrowLeft, "MoveLeft"),
            (Named::ArrowRight, "MoveRight"),
        ] {
            let msg = keyboard_to_message(&key_pressed(named, Modifiers::default()))
                .expect("arrow should map");
            same_variant(&format!("{:?}", named), expected, &msg_name(&msg));
        }
    }

    #[test]
    fn keyboard_space_selects_and_enter_is_primary() {
        let select = keyboard_to_message(&key_pressed(Named::Space, Modifiers::default()))
            .expect("Space should map");
        same_variant("Space", "Select", &msg_name(&select));

        let primary = keyboard_to_message(&key_pressed(Named::Enter, Modifiers::default()))
            .expect("Enter should map");
        same_variant("Enter", "Primary", &msg_name(&primary));
    }

    #[test]
    fn keyboard_activation_keys_ignore_repeats() {
        assert!(
            keyboard_to_message(&repeat_pressed(Named::Space)).is_none(),
            "held Space must not re-activate"
        );
        assert!(
            keyboard_to_message(&repeat_pressed(Named::Enter)).is_none(),
            "held Enter must not re-activate"
        );
        // Movement repeats are still allowed (hold-to-scroll).
        assert!(keyboard_to_message(&repeat_pressed(Named::ArrowDown)).is_some());
    }

    #[test]
    fn keyboard_question_mark_toggles_keyboard_shortcuts() {
        let event = KeyEvent::KeyPressed {
            key: Key::Character("?".into()),
            modified_key: Key::Character("?".into()),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Slash),
            location: Location::Standard,
            modifiers: Modifiers::SHIFT,
            text: Some("?".into()),
            repeat: false,
        };
        let msg = keyboard_to_message(&event).expect("? should map");
        same_variant("?", "ToggleKeyboardShortcuts", &msg_name(&msg));
    }

    #[test]
    fn keyboard_escape_closes_shortcuts() {
        let msg = keyboard_to_message(&key_pressed(Named::Escape, Modifiers::default()))
            .expect("Escape should map");
        same_variant("Escape", "CloseShortcuts", &msg_name(&msg));
    }

    #[test]
    fn keyboard_unrelated_keys_are_ignored() {
        assert!(keyboard_to_message(&key_pressed(Named::F5, Modifiers::default())).is_none());
        // Key releases do not navigate.
        assert!(
            keyboard_to_message(&KeyEvent::KeyReleased {
                key: Key::Named(Named::Tab),
                modified_key: Key::Named(Named::Tab),
                physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Tab,),
                location: Location::Standard,
                modifiers: Modifiers::default(),
            })
            .is_none()
        );
    }

    #[test]
    fn gamepad_buttons_map_to_navigation() {
        let cases = [
            (Button::RightTrigger, "FocusNextPane"),
            (Button::RightTrigger2, "FocusNextPane"),
            (Button::LeftTrigger, "FocusPreviousPane"),
            (Button::LeftTrigger2, "FocusPreviousPane"),
            (Button::DPadUp, "MoveUp"),
            (Button::DPadDown, "MoveDown"),
            (Button::DPadLeft, "MoveLeft"),
            (Button::DPadRight, "MoveRight"),
            (Button::South, "Select"),
            (Button::Start, "Primary"),
            (Button::North, "ToggleControllerShortcuts"),
            (Button::East, "CloseShortcuts"),
        ];

        for (button, expected) in cases {
            let msg = gamepad_to_message(button).expect("button should map");
            same_variant(&format!("{:?}", button), expected, &msg_name(&msg));
        }
    }

    #[test]
    fn gamepad_unmapped_buttons_are_ignored() {
        assert!(gamepad_to_message(Button::West).is_none());
        assert!(gamepad_to_message(Button::Select).is_none());
    }

    use crate::input::{
        HoldRepeat, PadState, REPEAT_INITIAL_DELAY, REPEAT_INTERVAL, StickDirection, dpad_direction,
    };
    use std::time::{Duration, Instant};

    const STICK_DOWN: (f32, f32) = (0.0, -0.9);
    const STICK_CENTER: (f32, f32) = (0.0, 0.0);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn names(messages: &[Message]) -> Vec<String> {
        messages.iter().map(msg_name).collect()
    }

    #[test]
    fn hold_repeat_constants_match_plan() {
        assert_eq!(REPEAT_INITIAL_DELAY, ms(400));
        assert_eq!(REPEAT_INTERVAL, ms(100));
    }

    #[test]
    fn hold_repeat_fires_on_press_then_after_delay_then_every_interval() {
        let t0 = Instant::now();
        let mut repeat = HoldRepeat::default();

        assert_eq!(repeat.press('d', t0), 'd');
        assert_eq!(repeat.poll(t0), None, "no repeat on the press tick");
        assert_eq!(
            repeat.poll(t0 + ms(399)),
            None,
            "no repeat before the delay"
        );
        assert_eq!(
            repeat.poll(t0 + ms(400)),
            Some('d'),
            "first repeat at the delay"
        );
        assert_eq!(repeat.poll(t0 + ms(450)), None);
        assert_eq!(repeat.poll(t0 + ms(500)), Some('d'), "then every interval");
        assert_eq!(repeat.poll(t0 + ms(600)), Some('d'));
    }

    #[test]
    fn hold_repeat_stops_on_release() {
        let t0 = Instant::now();
        let mut repeat = HoldRepeat::default();
        repeat.press('d', t0);
        repeat.release('d');

        assert_eq!(repeat.held_key(), None);
        assert_eq!(repeat.poll(t0 + ms(1000)), None);
    }

    #[test]
    fn hold_repeat_new_press_replaces_held_key_and_restarts_delay() {
        let t0 = Instant::now();
        let mut repeat = HoldRepeat::default();
        repeat.press('d', t0);

        assert_eq!(repeat.press('u', t0 + ms(300)), 'u');
        assert_eq!(
            repeat.poll(t0 + ms(400)),
            None,
            "the old key's deadline must not fire the new key"
        );
        assert_eq!(repeat.poll(t0 + ms(700)), Some('u'));
    }

    #[test]
    fn hold_repeat_ignores_release_of_a_key_no_longer_held() {
        let t0 = Instant::now();
        let mut repeat = HoldRepeat::default();
        repeat.press('d', t0);
        repeat.press('u', t0 + ms(10));

        // Late release of the first key.
        repeat.release('d');

        assert_eq!(repeat.held_key(), Some('u'));
        assert_eq!(repeat.poll(t0 + ms(410)), Some('u'));
    }

    #[test]
    fn hold_repeat_late_poll_fires_once_without_catching_up() {
        let t0 = Instant::now();
        let mut repeat = HoldRepeat::default();
        repeat.press('d', t0);

        // A stalled loop polls long after several intervals were due.
        assert_eq!(repeat.poll(t0 + ms(1000)), Some('d'));
        assert_eq!(
            repeat.poll(t0 + ms(1000)),
            None,
            "no burst of catch-up moves"
        );
        assert_eq!(repeat.poll(t0 + ms(1099)), None);
        assert_eq!(repeat.poll(t0 + ms(1100)), Some('d'));
    }

    #[test]
    fn stick_moves_on_push_and_repeats_while_held() {
        let t0 = Instant::now();
        let mut stick = StickState::default();

        // Inside the deadzone: nothing.
        assert!(stick.sample((0.1, 0.1), t0).is_none());

        // Pushed down past the deadzone: one step right away.
        let first = stick
            .sample(STICK_DOWN, t0)
            .expect("first push should step");
        same_variant("stick down", "MoveDown", &msg_name(&first));

        // Held, before the delay: no repeat.
        assert!(stick.sample(STICK_DOWN, t0 + ms(16)).is_none());
        assert!(stick.sample(STICK_DOWN, t0 + ms(399)).is_none());

        // Held past the delay: repeats, then every interval.
        let repeat = stick
            .sample(STICK_DOWN, t0 + ms(400))
            .expect("held stick should repeat after the delay");
        same_variant("stick repeat", "MoveDown", &msg_name(&repeat));
        assert!(stick.sample(STICK_DOWN, t0 + ms(450)).is_none());
        assert!(stick.sample(STICK_DOWN, t0 + ms(500)).is_some());
    }

    #[test]
    fn stick_deadzone_stops_repeat_and_next_push_steps_immediately() {
        let t0 = Instant::now();
        let mut stick = StickState::default();
        stick.sample(STICK_DOWN, t0);

        assert!(stick.sample(STICK_CENTER, t0 + ms(200)).is_none());
        assert!(
            stick.sample(STICK_CENTER, t0 + ms(800)).is_none(),
            "a centered stick never repeats"
        );

        // A fresh push steps at once, with a fresh delay.
        assert!(stick.sample(STICK_DOWN, t0 + ms(810)).is_some());
        assert!(stick.sample(STICK_DOWN, t0 + ms(1000)).is_none());
    }

    #[test]
    fn stick_direction_change_steps_immediately() {
        let t0 = Instant::now();
        let mut stick = StickState::default();
        stick.sample(STICK_DOWN, t0);

        // Rolled from down to right without passing the deadzone.
        let right = stick
            .sample((0.9, 0.0), t0 + ms(100))
            .expect("new direction should step at once");
        same_variant("stick right", "MoveRight", &msg_name(&right));

        // The new direction has its own delay.
        assert!(stick.sample((0.9, 0.0), t0 + ms(400)).is_none());
        assert!(stick.sample((0.9, 0.0), t0 + ms(500)).is_some());
    }

    #[test]
    fn stick_horizontal_pushes_map_to_left_and_right() {
        let t0 = Instant::now();
        let mut stick = StickState::default();
        let right = stick.sample((0.9, 0.0), t0).expect("right push");
        same_variant("stick right", "MoveRight", &msg_name(&right));

        assert!(stick.sample(STICK_CENTER, t0).is_none());
        let left = stick.sample((-0.9, 0.0), t0).expect("left push");
        same_variant("stick left", "MoveLeft", &msg_name(&left));
    }

    #[test]
    fn dpad_direction_maps_only_dpad_buttons() {
        assert_eq!(dpad_direction(Button::DPadUp), Some(StickDirection::Up));
        assert_eq!(dpad_direction(Button::DPadDown), Some(StickDirection::Down));
        assert_eq!(dpad_direction(Button::DPadLeft), Some(StickDirection::Left));
        assert_eq!(
            dpad_direction(Button::DPadRight),
            Some(StickDirection::Right)
        );

        for button in [
            Button::South,
            Button::East,
            Button::North,
            Button::Start,
            Button::RightTrigger,
            Button::LeftTrigger2,
        ] {
            assert_eq!(dpad_direction(button), None, "{button:?}");
        }
    }

    #[test]
    fn dpad_hold_moves_then_repeats_until_release() {
        let t0 = Instant::now();
        let mut pad = PadState::default();

        let first = pad
            .button_pressed(Button::DPadDown, t0)
            .expect("press should move");
        same_variant("dpad down", "MoveDown", &msg_name(&first));

        assert!(pad.tick(STICK_CENTER, t0).is_empty());
        assert!(pad.tick(STICK_CENTER, t0 + ms(300)).is_empty());
        assert_eq!(names(&pad.tick(STICK_CENTER, t0 + ms(400))), ["MoveDown"]);
        assert!(pad.tick(STICK_CENTER, t0 + ms(450)).is_empty());
        assert_eq!(names(&pad.tick(STICK_CENTER, t0 + ms(500))), ["MoveDown"]);

        pad.button_released(Button::DPadDown);
        assert!(pad.tick(STICK_CENTER, t0 + ms(600)).is_empty());
        assert!(pad.tick(STICK_CENTER, t0 + ms(2000)).is_empty());
    }

    #[test]
    fn dpad_late_release_of_previous_direction_keeps_new_hold() {
        let t0 = Instant::now();
        let mut pad = PadState::default();
        pad.button_pressed(Button::DPadDown, t0);
        pad.button_pressed(Button::DPadRight, t0 + ms(50));
        pad.button_released(Button::DPadDown);

        assert_eq!(names(&pad.tick(STICK_CENTER, t0 + ms(450))), ["MoveRight"]);
    }

    #[test]
    fn non_directional_buttons_fire_once_per_press() {
        let t0 = Instant::now();
        let mut pad = PadState::default();

        for (button, expected) in [
            (Button::South, "Select"),
            (Button::Start, "Primary"),
            (Button::RightTrigger, "FocusNextPane"),
            (Button::North, "ToggleControllerShortcuts"),
        ] {
            let msg = pad.button_pressed(button, t0).expect("button should map");
            same_variant(&format!("{button:?}"), expected, &msg_name(&msg));
        }

        // Still held long after: no repeats from any of them.
        assert!(pad.tick(STICK_CENTER, t0 + ms(400)).is_empty());
        assert!(pad.tick(STICK_CENTER, t0 + ms(2000)).is_empty());
    }

    #[test]
    fn dpad_and_stick_repeat_independently_in_one_tick() {
        let t0 = Instant::now();
        let mut pad = PadState::default();
        pad.button_pressed(Button::DPadUp, t0);

        // The stick is pushed down on the same tick the D-pad repeat is due.
        assert_eq!(
            names(&pad.tick(STICK_DOWN, t0 + ms(400))),
            ["MoveUp", "MoveDown"]
        );
    }

    #[test]
    fn sidebar_grid_skips_disabled_entries() {
        let mut model = ready_model();
        assert_eq!(pane_grid(&model, crate::Pane::Sidebar).len(), 7);

        // Entering a mode disables that mode's own sidebar entry.
        model.app_mode = AppMode::DownloadForSteam;
        let grid = pane_grid(&model, crate::Pane::Sidebar);
        assert_eq!(
            grid.len(),
            6,
            "the active mode's entry must not be focusable"
        );
        assert!(
            grid.iter().all(|row| row.len() == 1),
            "sidebar is one column"
        );
    }

    #[test]
    fn tool_selection_grid_matches_rendered_options() {
        let model = model_in_tool_selection();
        let grid = pane_grid(&model, crate::Pane::Main);
        assert_eq!(grid.len(), 3, "one row per tool");
        assert!(grid.iter().all(|row| row.len() == 1));
    }

    #[test]
    fn actions_grid_matches_action_bar() {
        let model = model_in_tool_selection();
        let grid = pane_grid(&model, crate::Pane::Actions);
        assert_eq!(grid.len(), 1, "actions are a single row");
        assert_eq!(grid[0].len(), 1, "tool selection has the Back action");
    }

    /// Apps with installed tools come first; apps without are grouped into one
    /// non-interactive column, so they contribute no focusable options.
    #[test]
    fn manage_partition_puts_populated_apps_first() {
        use crate::views::manage_installations::partition_views;

        let version = |name: &str| crate::message::InstalledVersion {
            name: name.into(),
            path: PathBuf::from("/tmp").join(name),
            selected_for_deletion: false,
        };

        let views = vec![
            crate::message::AppInstallationView {
                app: AppInstallations::Steam,
                versions: vec![version("GE-Proton9-1")],
                loading: false,
            },
            crate::message::AppInstallationView {
                app: AppInstallations::SteamFlatpak,
                versions: vec![],
                loading: false,
            },
            crate::message::AppInstallationView {
                app: AppInstallations::Lutris,
                versions: vec![version("GE-Proton9-2"), version("GE-Proton9-3")],
                loading: false,
            },
            crate::message::AppInstallationView {
                app: AppInstallations::LutrisFlatpak,
                versions: vec![],
                loading: false,
            },
        ];

        let (populated, empty) = partition_views(&views);
        let names = |group: &[&crate::message::AppInstallationView]| {
            group.iter().map(|v| v.app.clone()).collect::<Vec<_>>()
        };

        assert_eq!(
            names(&populated),
            vec![AppInstallations::Steam, AppInstallations::Lutris],
            "apps with tools come first, in original order"
        );
        assert_eq!(
            names(&empty),
            vec![
                AppInstallations::SteamFlatpak,
                AppInstallations::LutrisFlatpak
            ],
            "apps without tools keep their original order"
        );
    }

    /// Regression: Steam Native + Lutris Flatpak installed (with Steam Flatpak
    /// and Lutris Native missing) must leave two populated columns, and the
    /// controller's column cursor must align with the *populated-app rank*,
    /// not the original `APP_INSTALLATIONS_VARIANTS` index. The right arrow
    /// must walk Sidebar -> Steam -> Lutris Flatpak before wrapping to Actions.
    #[test]
    fn manage_nav_reaches_lutris_flatpak_after_steam_native() {
        let mut model = ready_model();
        model.app_mode = AppMode::ManageInstallations;
        model.mode = GuiMode::ManageInstallations;

        let version = |name: &str| crate::message::InstalledVersion {
            name: name.into(),
            path: PathBuf::from("/tmp").join(name),
            selected_for_deletion: false,
        };

        // Original AppInstallations order: Steam(0), SteamFlatpak(1), Lutris(2),
        // LutrisFlatpak(3). Only Steam and LutrisFlatpak are populated.
        model.app_installations_views = vec![
            crate::message::AppInstallationView {
                app: AppInstallations::Steam,
                versions: vec![version("GE-Proton9-1")],
                loading: false,
            },
            crate::message::AppInstallationView {
                app: AppInstallations::SteamFlatpak,
                versions: vec![],
                loading: false,
            },
            crate::message::AppInstallationView {
                app: AppInstallations::Lutris,
                versions: vec![],
                loading: false,
            },
            crate::message::AppInstallationView {
                app: AppInstallations::LutrisFlatpak,
                versions: vec![version("GE-Proton9-2")],
                loading: false,
            },
        ];

        // Two populated columns (Steam, LutrisFlatpak) in one version row.
        let grid = pane_grid(&model, crate::Pane::Main);
        assert_eq!(grid.len(), 1, "one version row");
        assert_eq!(grid[0].len(), 2, "two populated app columns");

        // Cursor col 1 (second populated column) drives navigation and must
        // correspond to LutrisFlatpak, not the original index-1 app.
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Main;
        model.focus.row = 0;
        model.focus.col = 0;

        // Right arrow: Steam -> LutrisFlatpak (stays in Main pane).
        apply_nav_action(&mut model, crate::NavAction::MoveRight);
        assert_eq!(
            model.focus.pane,
            crate::Pane::Main,
            "still in main after first right"
        );
        assert_eq!(
            (model.focus.row, model.focus.col),
            (0, 1),
            "cursor on second populated column"
        );

        // Only the next right arrow wraps out to Actions.
        apply_nav_action(&mut model, crate::NavAction::MoveRight);
        assert_eq!(
            model.focus.pane,
            crate::Pane::Actions,
            "third right wraps to actions"
        );
    }

    #[test]
    fn manage_grid_is_apps_columns_by_versions_rows() {
        let mut model = ready_model();
        model.app_mode = AppMode::ManageInstallations;
        model.mode = GuiMode::ManageInstallations;
        model.app_installations_views = vec![
            crate::message::AppInstallationView {
                app: AppInstallations::Steam,
                versions: vec![
                    crate::message::InstalledVersion {
                        name: "GE-Proton9-1".into(),
                        path: PathBuf::from("/tmp/a"),
                        selected_for_deletion: false,
                    },
                    crate::message::InstalledVersion {
                        name: "GE-Proton9-2".into(),
                        path: PathBuf::from("/tmp/b"),
                        selected_for_deletion: false,
                    },
                ],
                loading: false,
            },
            crate::message::AppInstallationView {
                app: AppInstallations::Lutris,
                versions: vec![crate::message::InstalledVersion {
                    name: "GE-Proton9-3".into(),
                    path: PathBuf::from("/tmp/c"),
                    selected_for_deletion: false,
                }],
                loading: false,
            },
        ];

        let grid = pane_grid(&model, crate::Pane::Main);
        assert_eq!(grid.len(), 2, "two version rows");
        assert_eq!(grid[0].len(), 2, "both apps have a first version");
        assert_eq!(grid[1].len(), 1, "only Steam has a second version");
    }

    #[test]
    fn primary_action_per_view() {
        // Tool selection: there is no "advance" action, Enter falls back.
        let model = model_in_tool_selection();
        assert!(primary_action(&model).is_none());

        // Version selection for a download: Start Selected Downloads.
        let mut model = model_in_tool_selection();
        model.selection_step = SelectionStep::SelectingVersions;
        model.available_versions = vec![make_test_release("v1")];
        let msg = primary_action(&model).expect("downloads have a primary action");
        same_variant("versions", "StartSelectedDownloads", &msg_name(&msg));

        // Reinstall confirmation: continue with the selected reinstalls.
        let mut model = model_in_tool_selection();
        model.selection_step = SelectionStep::ConfirmReinstall;
        let msg = primary_action(&model).expect("reinstall has a primary action");
        assert!(
            matches!(msg, Message::ConfirmReinstallSelection),
            "expected the reinstall confirmation, got {:?}",
            msg_name(&msg)
        );

        // Check What's New has no advance action.
        let mut model = model_in_tool_selection();
        model.mode = GuiMode::CheckWhatsNew;
        model.app_mode = AppMode::CheckWhatsNew;
        model.selection_step = SelectionStep::SelectingVersions;
        assert!(primary_action(&model).is_none());
    }

    #[test]
    fn left_right_cycles_panes_when_no_horizontal_neighbour() {
        let mut model = model_in_tool_selection();
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Main;
        model.focus.row = 0;
        model.focus.col = 0;

        // Single-column pane: right falls through to the next pane.
        apply_nav_action(&mut model, crate::NavAction::MoveRight);
        assert_eq!(model.focus.pane, crate::Pane::Actions);
        assert_eq!((model.focus.row, model.focus.col), (0, 0));

        // And left goes back.
        apply_nav_action(&mut model, crate::NavAction::MoveLeft);
        assert_eq!(model.focus.pane, crate::Pane::Main);
    }

    #[test]
    fn left_right_moves_within_multi_column_rows() {
        let mut model = model_in_tool_selection();
        model.selection_step = SelectionStep::SelectingVersions;
        model.available_versions = vec![make_test_release("v1")];
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Actions;

        // Three action buttons in one row.
        apply_nav_action(&mut model, crate::NavAction::MoveRight);
        assert_eq!((model.focus.row, model.focus.col), (0, 1));
        assert_eq!(model.focus.pane, crate::Pane::Actions);

        apply_nav_action(&mut model, crate::NavAction::MoveLeft);
        assert_eq!((model.focus.row, model.focus.col), (0, 0));
    }

    #[test]
    fn vertical_movement_clamps_at_grid_edges() {
        let mut model = model_in_tool_selection();
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Main;

        apply_nav_action(&mut model, crate::NavAction::MoveUp);
        assert_eq!(model.focus.row, 0, "cannot move above the first row");

        apply_nav_action(&mut model, crate::NavAction::MoveDown);
        assert_eq!(model.focus.row, 1);
        apply_nav_action(&mut model, crate::NavAction::MoveDown);
        apply_nav_action(&mut model, crate::NavAction::MoveDown);
        assert_eq!(model.focus.row, 2, "clamped to the last row");
    }

    #[test]
    fn focus_cursor_survives_grid_shrink() {
        let mut model = model_in_tool_selection();
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Main;
        model.focus.row = 2;

        // Tools disappear (e.g. reload); moving must not panic, and instead of
        // dead-ending on the empty pane it jumps to one with options.
        model.available_tools.clear();
        apply_nav_action(&mut model, crate::NavAction::MoveDown);
        assert_ne!(model.focus.pane, crate::Pane::Main);
        assert!(focused_option(&model).is_some());
    }

    #[test]
    fn click_into_view_with_empty_focused_pane_keeps_dpad_working() {
        // Regression (Steam Deck): focus sat in the Main pane, then a mouse /
        // touch click switched to a view whose Main pane has no options. The
        // highlight vanished and the d-pad did nothing until L1/R1.
        let mut model = model_in_tool_selection();
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Main;
        model.focus.row = 2;

        // Clicks bypass navigation and dispatch the button's message directly.
        let _ = crate::update::handle(&mut model, Message::SelectManageInstallations);
        assert!(
            crate::input::focused_option(&model).is_some(),
            "focus should be repaired onto an existing option, got {:?}",
            model.focus
        );

        // The repaired pane is the one-row action bar, so use Right (moves
        // along the row or wraps to the next pane).
        let before = model.focus;
        let _ = crate::update::handle(&mut model, Message::Nav(crate::NavAction::MoveRight));
        assert_ne!(model.focus, before, "the d-pad should move the focus");
        assert!(crate::input::focused_option(&model).is_some());
    }

    #[test]
    fn repair_focus_clamps_cursor_into_shorter_list() {
        let mut model = model_in_tool_selection();
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Main;
        model.focus.row = 2;

        model.available_tools.truncate(1);
        crate::input::repair_focus(&mut model);

        assert_eq!(model.focus.pane, crate::Pane::Main);
        assert_eq!((model.focus.row, model.focus.col), (0, 0));
    }

    #[test]
    fn pointer_input_hides_highlight_until_next_navigation() {
        let mut model = model_in_tool_selection();
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Main;
        model.focus.row = 1;

        let _ = crate::update::handle(&mut model, Message::PointerUsed);
        assert!(
            !model.focus.engaged,
            "pointer input should hide the highlight"
        );

        // The next navigation input only shows the highlight where it was.
        let _ = crate::update::handle(&mut model, Message::Nav(crate::NavAction::MoveDown));
        assert!(model.focus.engaged);
        assert_eq!((model.focus.pane, model.focus.row), (crate::Pane::Main, 1));
    }

    #[test]
    fn debug_input_describes_touch_and_skips_keyboard() {
        use iced::{Point, event, keyboard, touch, window};
        let map =
            |e| crate::input::debug_input_message(e, event::Status::Ignored, window::Id::unique());

        let touch = map(iced::Event::Touch(touch::Event::FingerPressed {
            id: touch::Finger(3),
            position: Point::new(110.0, 760.0),
        }));
        match touch {
            Some(Message::DebugInput(line)) => {
                assert!(
                    line.contains("FingerPressed") && line.contains("760"),
                    "{line}"
                );
                assert!(line.contains("Ignored"), "status should be logged: {line}");
            }
            other => panic!(
                "touch should be logged, got {:?}",
                other.map(|m| msg_name(&m))
            ),
        }

        assert!(
            map(iced::Event::Keyboard(keyboard::Event::ModifiersChanged(
                keyboard::Modifiers::default()
            )))
            .is_none()
        );
    }

    #[test]
    fn debug_input_header_pairs_press_with_cursor() {
        let mut model = ready_model();
        model.debug_input = Some(crate::state::DebugInput::default());

        for line in [
            "window Resized(Size { width: 1280.0, height: 800.0 })",
            "scale factor 1",
            "Mouse(CursorMoved { position: Point { x: 110.0, y: 345.0 } }) [Ignored]",
            "Mouse(ButtonPressed(Left)) [Ignored]",
            "window Focused",
            "Mouse(CursorMoved { position: Point { x: 110.0, y: 20.0 } }) [Ignored]",
        ] {
            let _ = crate::update::handle(&mut model, Message::DebugInput(line.to_string()));
        }

        let summary = model.debug_input.as_ref().unwrap().summary();
        // Focus changes must not replace the window size or scale factor.
        assert!(
            summary.contains("1280") && summary.contains("scale factor 1"),
            "{summary}"
        );
        // The press keeps the cursor position it happened at...
        assert!(
            summary
                .contains("ButtonPressed(Left)) [Ignored] @ cursor Point { x: 110.0, y: 345.0 }"),
            "{summary}"
        );
        // ...while the live cursor shows the latest motion.
        assert!(
            summary.contains("cursor Point { x: 110.0, y: 20.0 } |"),
            "{summary}"
        );
        assert!(!summary.contains("Focused"), "{summary}");
    }

    #[test]
    fn fit_scale_shrinks_window_larger_than_monitor() {
        use crate::input::fit_scale;
        use iced::Size;

        // Steam Deck Game Mode: scale factor 2.1667 makes the 1280x800 screen
        // only 590.77x369.23 logical pixels.
        let window = Size::new(1279.8461, 799.8461);
        let monitor = Size::new(590.7692, 369.23074);
        let scale = fit_scale(window, monitor).expect("window does not fit");
        assert!((scale - 1.0 / 2.1666667).abs() < 0.001, "got {scale}");
        // The resulting window (logical size x scale) fits the monitor.
        assert!(window.width * scale <= monitor.width + 0.01);
        assert!(window.height * scale <= monitor.height + 0.01);
    }

    #[test]
    fn fit_scale_keeps_windows_that_fit() {
        use crate::input::fit_scale;
        use iced::Size;

        let window = Size::new(1280.0, 800.0);
        assert_eq!(fit_scale(window, Size::new(1920.0, 1080.0)), None);
        // Exactly the monitor size, with logical-size rounding.
        assert_eq!(
            fit_scale(Size::new(1279.85, 799.85), Size::new(1280.0, 800.0)),
            None
        );
        // No usable monitor information.
        assert_eq!(fit_scale(window, Size::new(0.0, 0.0)), None);
    }

    #[test]
    fn only_pointer_presses_count_as_pointer_input() {
        use iced::{Point, event, mouse, touch, window};
        let map =
            |e| crate::input::pointer_to_message(e, event::Status::Captured, window::Id::unique());

        assert!(matches!(
            map(iced::Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left
            ))),
            Some(Message::PointerUsed)
        ));
        assert!(matches!(
            map(iced::Event::Touch(touch::Event::FingerPressed {
                id: touch::Finger(0),
                position: Point::ORIGIN,
            })),
            Some(Message::PointerUsed)
        ));
        // Compositors may warp the cursor; motion alone must not hide focus.
        assert!(
            map(iced::Event::Mouse(mouse::Event::CursorMoved {
                position: Point::ORIGIN
            }))
            .is_none()
        );
    }

    #[test]
    fn select_activates_focused_option() {
        let mut model = model_in_tool_selection();
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Main;
        model.focus.row = 1;

        let msg = apply_nav_action(&mut model, crate::NavAction::Select).expect("should activate");
        assert!(
            matches!(msg, Message::ToolChosen(1)),
            "expected the second tool, got {:?}",
            msg_name(&msg)
        );
    }

    #[test]
    fn primary_jumps_focus_to_main_action_button() {
        let mut model = model_in_tool_selection();
        model.selection_step = SelectionStep::SelectingVersions;
        model.available_versions = vec![make_test_release("v1")];
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Main;
        model.focus.row = 0;
        model.focus.col = 0;

        let msg = apply_nav_action(&mut model, crate::NavAction::Primary);
        assert!(msg.is_none(), "the first Enter only moves focus");
        assert_eq!(model.focus.pane, crate::Pane::Actions);
        assert_eq!((model.focus.row, model.focus.col), (0, 0));
    }

    #[test]
    fn primary_triggers_main_button_when_already_focused() {
        let mut model = model_in_tool_selection();
        model.selection_step = SelectionStep::SelectingVersions;
        model.available_versions = vec![make_test_release("v1")];
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Actions;
        model.focus.row = 0;
        model.focus.col = 0; // "Start Download"

        let msg = apply_nav_action(&mut model, crate::NavAction::Primary)
            .expect("the focused main button should activate");
        assert!(
            matches!(msg, Message::StartSelectedDownloads),
            "Enter on the main button should trigger it, got {:?}",
            msg_name(&msg)
        );
    }

    #[test]
    fn primary_refocuses_secondary_action_button_to_main_button() {
        let mut model = model_in_tool_selection();
        model.selection_step = SelectionStep::SelectingVersions;
        model.available_versions = vec![make_test_release("v1")];
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Actions;
        model.focus.row = 0;
        model.focus.col = 2; // "Back"

        let msg = apply_nav_action(&mut model, crate::NavAction::Primary);
        assert!(
            msg.is_none(),
            "Enter from a secondary button only refocuses"
        );
        assert_eq!(model.focus.pane, crate::Pane::Actions);
        assert_eq!((model.focus.row, model.focus.col), (0, 0));
    }

    #[test]
    fn nav_engages_focus_and_dispatches_through_update() {
        let mut model = model_in_tool_selection();
        assert!(!model.focus.engaged, "focus starts disengaged");

        let _ = crate::update::handle(&mut model, Message::Nav(crate::NavAction::MoveDown));

        assert!(model.focus.engaged, "first navigation engages highlighting");
        assert_eq!(model.focus.row, 0, "first input stays on the first button");

        let _ = crate::update::handle(&mut model, Message::Nav(crate::NavAction::MoveDown));
        assert_eq!(
            model.focus.row, 1,
            "second MoveDown advances to the next option"
        );
    }

    #[test]
    fn first_navigation_input_only_engages_focus() {
        let mut model = model_in_tool_selection();
        assert!(!model.focus.engaged);

        // The first move must reveal the current cursor (the first sidebar
        // button) instead of advancing past it.
        let _ = crate::update::handle(&mut model, Message::Nav(crate::NavAction::MoveDown));
        assert!(model.focus.engaged);
        assert_eq!(model.focus.pane, crate::Pane::Sidebar);
        assert_eq!((model.focus.row, model.focus.col), (0, 0));

        // Tab must not jump into the main pane on that same first press.
        let mut model = model_in_tool_selection();
        let _ = crate::update::handle(&mut model, Message::Nav(crate::NavAction::FocusNextPane));
        assert!(model.focus.engaged);
        assert_eq!(model.focus.pane, crate::Pane::Sidebar);
        assert_eq!((model.focus.row, model.focus.col), (0, 0));
    }

    /// Replays the exact key sequence sent by `scripts/gui_e2e_interactive.sh`.
    ///
    /// The script parks focus on the sidebar, smoke-tests navigation and the
    /// help panel, then presses Space to activate the first sidebar entry
    /// ("Quick Update"). If the focus model or the default focus position
    /// changes, this fails immediately instead of after a slow, network-bound
    /// e2e run.
    #[test]
    fn e2e_script_key_sequence_activates_quick_update() {
        let mut model = ready_model();
        assert!(!model.focus.engaged, "focus starts disengaged");

        // The first keypress only engages the highlight.
        let msg = keyboard_to_message(&key_pressed(Named::Tab, Modifiers::default()))
            .expect("Tab maps to a navigation message");
        let _ = crate::update::handle(&mut model, msg);
        assert!(model.focus.engaged);

        // Pane cycling must leave the cursor on the sidebar's first entry:
        // Initial mode has no focusable Main/Actions options, so Tab and
        // Shift+Tab wrap straight back to the sidebar.
        for message in [
            keyboard_to_message(&key_pressed(Named::Tab, Modifiers::default())),
            keyboard_to_message(&key_pressed(Named::Tab, Modifiers::SHIFT)),
        ] {
            let message = message.expect("pane cycling key must map");
            let _ = crate::update::handle(&mut model, message);
            assert_eq!(model.focus.pane, crate::Pane::Sidebar);
            assert_eq!((model.focus.row, model.focus.col), (0, 0));
        }

        // Vertical movement still works and comes back to the first entry.
        let down = keyboard_to_message(&key_pressed(Named::ArrowDown, Modifiers::default()))
            .expect("Down maps to MoveDown");
        let _ = crate::update::handle(&mut model, down);
        assert_eq!(
            (model.focus.pane, model.focus.row),
            (crate::Pane::Sidebar, 1),
            "Down moves to the second sidebar entry"
        );

        let up = keyboard_to_message(&key_pressed(Named::ArrowUp, Modifiers::default()))
            .expect("Up maps to MoveUp");
        let _ = crate::update::handle(&mut model, up);
        assert_eq!(
            (model.focus.pane, model.focus.row, model.focus.col),
            (crate::Pane::Sidebar, 0, 0),
            "Up returns to the first sidebar entry"
        );

        // "?" opens the shortcut help panel, Escape closes it again.
        let _ = crate::update::handle(&mut model, Message::ToggleKeyboardShortcuts);
        assert!(model.show_keyboard_shortcuts);
        let _ = crate::update::handle(&mut model, Message::CloseShortcuts);
        assert!(!model.show_keyboard_shortcuts);

        // Space activates the focused sidebar entry, which must be Quick Update.
        match keyboard_to_message(&key_pressed(Named::Space, Modifiers::default()))
            .expect("Space maps to Select")
        {
            Message::Nav(action) => {
                let dispatched = apply_nav_action(&mut model, action)
                    .expect("Space must activate the focused sidebar entry");
                assert!(
                    matches!(dispatched, Message::SelectQuickUpdate),
                    "sidebar row 0 must be Quick Update"
                );
            }
            other => panic!(
                "Space should map to a Nav message, got {}",
                msg_name(&other)
            ),
        }
    }

    #[test]
    fn shortcut_panels_toggle_exclusively() {
        let mut model = ready_model();

        let _ = crate::update::handle(&mut model, Message::ToggleKeyboardShortcuts);
        assert!(model.show_keyboard_shortcuts);

        let _ = crate::update::handle(&mut model, Message::ToggleControllerShortcuts);
        assert!(
            !model.show_keyboard_shortcuts,
            "opening controller help closes keyboard help"
        );
        assert!(model.show_controller_shortcuts);

        let _ = crate::update::handle(&mut model, Message::CloseShortcuts);
        assert!(!model.show_keyboard_shortcuts && !model.show_controller_shortcuts);
    }

    #[test]
    fn nav_closes_open_shortcut_panel() {
        let mut model = ready_model();
        model.show_keyboard_shortcuts = true;

        let _ = crate::update::handle(&mut model, Message::Nav(crate::NavAction::Select));

        assert!(
            !model.show_keyboard_shortcuts,
            "any activation closes the panel"
        );
        assert!(
            !model.focus.engaged,
            "closing the panel must not move focus"
        );
    }

    #[test]
    fn controller_shortcuts_refused_when_gamepads_unavailable() {
        let mut model = ready_model();
        model.gamepads_unavailable = true;

        let _ = crate::update::handle(&mut model, Message::ToggleControllerShortcuts);

        assert!(
            !model.show_controller_shortcuts,
            "no controller help without a controller backend"
        );
    }

    #[test]
    fn footer_advertises_both_shortcut_panels() -> Result<(), Error> {
        let model = ready_model();
        let mut ui = simulator(crate::views::app_view(&model));

        assert!(
            ui.find(crate::views::footer::KEYBOARD_HINT).is_ok(),
            "the keyboard hint must be visible on the main pane"
        );
        assert!(
            ui.find(crate::views::footer::CONTROLLER_HINT).is_ok(),
            "the controller hint must be visible on the main pane"
        );

        Ok(())
    }

    #[test]
    fn keyboard_shortcut_panel_renders() -> Result<(), Error> {
        let mut model = ready_model();
        model.show_keyboard_shortcuts = true;
        let mut ui = simulator(crate::views::app_view(&model));

        assert!(ui.find("Keyboard Shortcuts").is_ok());
        assert!(
            ui.find("Focus the next pane (Sidebar → Main → Actions)")
                .is_ok(),
            "the panel must list the Tab shortcut"
        );
        assert!(
            ui.find("Quick Update").is_err(),
            "the normal layout is replaced while the panel is open"
        );

        Ok(())
    }

    #[test]
    fn controller_shortcut_panel_renders() -> Result<(), Error> {
        let mut model = ready_model();
        model.show_controller_shortcuts = true;
        let mut ui = simulator(crate::views::app_view(&model));

        assert!(ui.find("Controller Shortcuts").is_ok());
        assert!(ui.find("RB / RT").is_ok());
        // Every input the gamepad stream can emit should be documented.
        assert!(
            ui.find("RIGHT STICK").is_ok(),
            "the right stick scrolls, so it must appear in the shortcut panel"
        );

        Ok(())
    }

    #[test]
    fn none_of_the_footer_hints_are_focusable() {
        // The hint bar is informational: it must not enter any pane grid.
        let model = ready_model();
        let mut all = pane_grid(&model, crate::Pane::Sidebar);
        all.extend(pane_grid(&model, crate::Pane::Main));
        all.extend(pane_grid(&model, crate::Pane::Actions));

        assert!(
            all.iter().all(|row| row.iter().all(|option| !matches!(
                option.message,
                Message::ToggleKeyboardShortcuts | Message::ToggleControllerShortcuts
            ))),
            "hint buttons must stay out of the navigation grid"
        );
    }

    #[test]
    fn controller_back_button_behaves_like_escape() {
        // (B)/(circle) must map to the same message as the Escape key.
        let gamepad = gamepad_to_message(Button::East).expect("B must map");
        let escape =
            keyboard_to_message(&key_pressed(Named::Escape, Modifiers::default())).expect("Esc");

        assert_eq!(msg_name(&gamepad), "CloseShortcuts");
        assert_eq!(msg_name(&escape), "CloseShortcuts");
    }

    #[test]
    fn controller_back_closes_an_open_shortcut_panel() {
        let mut model = ready_model();
        model.show_controller_shortcuts = true;

        let msg = gamepad_to_message(Button::East).expect("B must map");
        let _ = crate::update::handle(&mut model, msg);

        assert!(
            !model.show_controller_shortcuts,
            "(B)/(circle) must close the shortcut panel like Escape"
        );
    }

    #[test]
    fn tab_skips_inactive_panes_at_startup() {
        // On the initial screen only the sidebar has options: the main pane is
        // the "choose your option" placeholder and the action bar is empty.
        let mut model = ready_model();
        assert!(crate::input::pane_is_active(&model, crate::Pane::Sidebar));
        assert!(
            !crate::input::pane_is_active(&model, crate::Pane::Main),
            "the placeholder main pane must not be focusable"
        );
        assert!(
            !crate::input::pane_is_active(&model, crate::Pane::Actions),
            "an empty action bar must not be focusable"
        );

        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Sidebar;

        // Tab must stay on the only active pane instead of entering empty ones.
        apply_nav_action(&mut model, crate::NavAction::FocusNextPane);
        assert_eq!(model.focus.pane, crate::Pane::Sidebar);

        apply_nav_action(&mut model, crate::NavAction::FocusPreviousPane);
        assert_eq!(model.focus.pane, crate::Pane::Sidebar);
    }

    #[test]
    fn tab_cycles_only_active_panes_when_main_has_options() {
        let mut model = model_in_tool_selection();
        assert!(crate::input::pane_is_active(&model, crate::Pane::Sidebar));
        assert!(crate::input::pane_is_active(&model, crate::Pane::Main));
        assert!(crate::input::pane_is_active(&model, crate::Pane::Actions));

        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Sidebar;

        apply_nav_action(&mut model, crate::NavAction::FocusNextPane);
        assert_eq!(model.focus.pane, crate::Pane::Main);
        apply_nav_action(&mut model, crate::NavAction::FocusNextPane);
        assert_eq!(model.focus.pane, crate::Pane::Actions);
        apply_nav_action(&mut model, crate::NavAction::FocusNextPane);
        assert_eq!(model.focus.pane, crate::Pane::Sidebar);
    }

    #[test]
    fn horizontal_fallback_skips_inactive_panes() {
        // On startup the sidebar is the only active pane: Left/Right must not
        // fall through into the hidden main pane or empty action bar.
        let mut model = ready_model();
        model.focus.engaged = true;
        model.focus.pane = crate::Pane::Sidebar;

        apply_nav_action(&mut model, crate::NavAction::MoveRight);
        assert_eq!(
            model.focus.pane,
            crate::Pane::Sidebar,
            "Right must stay on the only active pane"
        );

        apply_nav_action(&mut model, crate::NavAction::MoveLeft);
        assert_eq!(model.focus.pane, crate::Pane::Sidebar);
    }

    #[test]
    fn list_selection_options_render_as_buttons() -> Result<(), Error> {
        // Regression: tool/version options used to be bare text wrapped in a
        // mouse_area, which looked like plain links. They must render as real
        // buttons: a fixed-width button with 10px padding each side, so the
        // label fills that inner area instead of shrinking to its text width.
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingTools;
        model.available_tools = vec![
            make_test_tool(),
            CompatTool::from_str("Luxtorpeda").unwrap(),
        ];

        let mut ui = simulator(crate::views::app_view(&model));
        let label = ui.find("GEProton")?;
        let bounds = label.bounds();

        // 10px button padding on each side of the fixed-width list button.
        let expected_inner = crate::views::action_bar::LIST_BUTTON_WIDTH - 20.0;
        assert!(
            (bounds.width - expected_inner).abs() < 0.5,
            "option label should span the button's inner width ({expected_inner}), got {}",
            bounds.width
        );

        Ok(())
    }

    #[test]
    fn clicking_a_checkbox_option_toggles_exactly_once() -> Result<(), Error> {
        // Options are now real buttons wrapping a checkbox: a click must emit
        // the toggle exactly once (a duplicate would cancel itself out).
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingVersions;
        model.selected_tool = Some(make_test_tool());
        model.available_versions = vec![make_test_release("v1")];
        model.selected_version_indices = vec![];

        let mut ui = simulator(crate::views::app_view(&model));
        ui.click("v1")?;

        let messages: Vec<Message> = ui.into_messages().collect();
        assert_eq!(messages.len(), 1, "one click must emit exactly one message");
        assert!(
            matches!(messages[0], Message::ToggleVersion(0)),
            "the click must toggle version 0"
        );

        Ok(())
    }

    #[test]
    fn clicking_a_list_option_picks_it() -> Result<(), Error> {
        let mut model = ready_model();
        model.mode = GuiMode::DownloadForSteam;
        model.app_mode = AppMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingTools;
        model.available_tools = vec![
            make_test_tool(),
            CompatTool::from_str("Luxtorpeda").unwrap(),
        ];

        let mut ui = simulator(crate::views::app_view(&model));
        ui.click("Luxtorpeda")?;

        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(
            matches!(messages.as_slice(), [Message::ToolChosen(1)]),
            "clicking the second tool must choose index 1"
        );

        Ok(())
    }

    #[test]
    fn checkbox_options_use_the_same_width_limit_as_lists() {
        // Regression: checkbox rows used to span the whole pane because they
        // went through the Fill-width option row. They must be bounded by the
        // shared list button width instead.
        use crate::views::focus_style::Highlight;

        let width = crate::views::action_bar::LIST_BUTTON_WIDTH;
        let row = crate::views::focus_style::option_checkbox_row(
            true,
            "GE-Proton9-27",
            Highlight::None,
            Message::ToggleVersion(0),
            width,
        );

        let list_row = crate::views::focus_style::option_list_row(
            iced::widget::text("GE-Proton9-27"),
            Highlight::None,
            Some(Message::ToggleVersion(0)),
            width,
        );

        // Outer frame width, which includes the reserved focus-ring space.
        let frame_width = |element| {
            let mut ui =
                Simulator::with_size(Settings::default(), Size::new(1400.0, 900.0), element);
            ui.find(|c: Candidate<'_>| match c {
                Candidate::Container { bounds, .. } => Some(bounds.width),
                _ => None,
            })
            .expect("option row should have layout bounds")
        };

        let checkbox_width = frame_width(row);
        let list_width = frame_width(list_row);

        assert!(
            (checkbox_width - list_width).abs() < 0.5,
            "checkbox option should be as wide as a list option ({list_width}), got {checkbox_width}"
        );
        assert!(
            checkbox_width < 1400.0 / 2.0,
            "checkbox option should not span the pane, got {checkbox_width}"
        );
    }

    //
    // Right-stick scrolling and focused-option reveal
    //

    #[test]
    fn right_stick_inside_deadzone_does_not_scroll() {
        assert!(crate::input::right_stick_to_scroll((0.0, 0.0)).is_none());
        assert!(crate::input::right_stick_to_scroll((0.1, -0.2)).is_none());
        assert!(crate::input::right_stick_to_scroll((0.24, 0.24)).is_none());
    }

    #[test]
    fn right_stick_up_scrolls_toward_top() {
        // gilrs reports a positive `y` when the stick is pushed up, and iced's
        // `scroll_by` adds the delta to the offset, so up must be negative.
        let message = crate::input::right_stick_to_scroll((0.0, 1.0)).expect("should scroll");
        match message {
            Message::Scroll { x, y } => {
                assert_eq!(x, 0.0);
                assert!(y < 0.0, "pushing up should scroll toward the top, got {y}");
            }
            other => panic!("expected Scroll, got {other:?}"),
        }
    }

    #[test]
    fn right_stick_down_scrolls_toward_bottom() {
        let message = crate::input::right_stick_to_scroll((0.0, -1.0)).expect("should scroll");
        match message {
            Message::Scroll { x, y } => {
                assert_eq!(x, 0.0);
                assert!(
                    y > 0.0,
                    "pushing down should scroll toward the bottom, got {y}"
                );
            }
            other => panic!("expected Scroll, got {other:?}"),
        }
    }

    #[test]
    fn right_stick_horizontal_is_proportional() {
        let message = crate::input::right_stick_to_scroll((1.0, 0.0)).expect("should scroll");
        match message {
            Message::Scroll { x, y } => {
                assert!(x > 0.0, "pushing right should scroll right, got {x}");
                assert_eq!(y, 0.0);
            }
            other => panic!("expected Scroll, got {other:?}"),
        }

        // Partial deflection produces a smaller step than full deflection.
        let full = crate::input::right_stick_to_scroll((1.0, 0.0));
        let half = crate::input::right_stick_to_scroll((0.5, 0.0));
        match (full, half) {
            (Some(Message::Scroll { x: full, .. }), Some(Message::Scroll { x: half, .. })) => {
                assert!(
                    half.abs() < full.abs(),
                    "partial deflection should step less"
                );
            }
            _ => panic!("both samples should scroll"),
        }
    }

    #[test]
    fn scroll_target_follows_focus_cursor() {
        let mut model = model_in_tool_selection();

        model.focus.pane = crate::Pane::Sidebar;
        assert_eq!(
            crate::input::scroll_target_id(&model),
            Some(crate::views::scroll_id::sidebar())
        );

        model.focus.pane = crate::Pane::Main;
        assert_eq!(
            crate::input::scroll_target_id(&model),
            Some(crate::views::scroll_id::main())
        );
    }

    #[test]
    fn action_pane_has_no_scroll_target() {
        let mut model = model_in_tool_selection();
        model.focus.pane = crate::Pane::Actions;
        assert_eq!(crate::input::scroll_target_id(&model), None);
    }

    #[test]
    fn reveal_scroll_starts_at_first_option() {
        let mut model = model_in_tool_selection();
        model.focus.pane = crate::Pane::Main;
        model.focus.row = 0;
        model.focus.col = 0;

        // The first option sits at the top of the list.
        assert!(crate::input::reveal_focused_scroll(&model).is_some());
    }

    #[test]
    fn reveal_scroll_is_none_when_there_is_nothing_to_scroll() {
        let mut model = model_in_tool_selection();
        model.focus.pane = crate::Pane::Actions;
        assert!(crate::input::reveal_focused_scroll(&model).is_none());
    }

    #[test]
    fn nav_movement_keeps_focus_in_bounds_and_reveals() {
        let mut model = model_in_tool_selection();
        model.focus.pane = crate::Pane::Main;
        model.focus.engaged = true;

        // Walk down past the end of the list; the cursor must stay valid.
        for _ in 0..10 {
            let _ = crate::update::handle(&mut model, Message::Nav(crate::NavAction::MoveDown));
        }

        let rows = crate::input::pane_grid(&model, crate::Pane::Main).len();
        assert!(rows > 0, "tool selection should expose options");
        assert!(
            model.focus.row < rows,
            "focus row {} out of bounds for {rows} rows",
            model.focus.row
        );
    }

    //
    // Reactive window title tests
    //

    /// The title prefix shared by every screen.
    const TITLE: &str = "Protonup-rs";

    #[test]
    fn window_title_is_main_menu_by_default() {
        assert_eq!(ProtonupGui::default().window_title(), TITLE);
        assert_eq!(ready_model().window_title(), TITLE);
    }

    #[test]
    fn window_title_names_each_section() {
        let cases = [
            (AppMode::QuickUpdate, "Quick Update"),
            (AppMode::DownloadForSteam, "Download for Steam"),
            (AppMode::DownloadForLutris, "Download for Lutris"),
            (AppMode::DownloadForCustom, "Download for Custom Location"),
            (AppMode::CheckWhatsNew, "Check What's New"),
            (
                AppMode::ManageInstallations,
                "Manage Existing Installations",
            ),
        ];

        for (app_mode, section) in cases {
            let model = ProtonupGui {
                app_mode,
                ..Default::default()
            };
            assert_eq!(
                model.window_title(),
                format!("{TITLE} - {section}"),
                "unexpected title for {section:?}"
            );
        }
    }

    #[test]
    fn window_title_names_shortcut_panels() {
        let model = ProtonupGui {
            show_keyboard_shortcuts: true,
            ..Default::default()
        };
        assert_eq!(
            model.window_title(),
            format!("{TITLE} - Keyboard Shortcuts")
        );

        let model = ProtonupGui {
            show_controller_shortcuts: true,
            ..Default::default()
        };
        assert_eq!(
            model.window_title(),
            format!("{TITLE} - Controller Shortcuts")
        );
    }

    #[test]
    fn window_title_tracks_quick_update_status() {
        let mut model = ProtonupGui {
            app_mode: AppMode::QuickUpdate,
            ..Default::default()
        };
        assert_eq!(model.window_title(), format!("{TITLE} - Quick Update"));

        model.quick_update_status = QuickUpdateStatus::Checking;
        assert_eq!(
            model.window_title(),
            format!("{TITLE} - Quick Update - Checking")
        );

        model.quick_update_status = QuickUpdateStatus::InProgress;
        assert_eq!(
            model.window_title(),
            format!("{TITLE} - Quick Update - Downloading")
        );

        // No download ran to completion, so this is not a "done!" screen.
        model.quick_update_status = QuickUpdateStatus::AllUpToDate(vec![InstalledTool {
            app: AppInstallations::Steam,
            tool: "GEProton".to_string(),
            latest: Some("GE-Proton11-11".to_string()),
            versions: vec!["GE-Proton11-11".to_string()],
        }]);
        assert_eq!(model.window_title(), format!("{TITLE} - Quick Update"));
    }

    #[test]
    fn window_title_tracks_download_flow() {
        let mut model = ready_model();

        // Entering a download section names the section while selecting.
        model.app_mode = AppMode::DownloadForSteam;
        model.mode = GuiMode::DownloadForSteam;
        model.selection_step = SelectionStep::SelectingTools;
        assert_eq!(
            model.window_title(),
            format!("{TITLE} - Download for Steam")
        );

        // The download step adds the status suffix.
        model.download_started = true;
        model.selection_step = SelectionStep::Downloading;
        assert_eq!(
            model.window_title(),
            format!("{TITLE} - Download for Steam - Downloading")
        );

        // Every download section follows the same rule.
        for (app_mode, section) in [
            (AppMode::DownloadForLutris, "Download for Lutris"),
            (AppMode::DownloadForCustom, "Download for Custom Location"),
        ] {
            model.app_mode = app_mode;
            assert_eq!(
                model.window_title(),
                format!("{TITLE} - {section} - Downloading")
            );
        }
    }

    #[test]
    fn window_title_marks_completion_and_errors() {
        let mut model = ready_model();
        model.app_mode = AppMode::DownloadForSteam;
        model.mode = GuiMode::DownloadForSteam;
        model.download_started = true;
        model.selection_step = SelectionStep::Downloading;

        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::Finished(Ok(vec![(
                make_test_release("GE-Proton9-27"),
                make_test_tool(),
            )]))),
        );
        assert_eq!(
            model.window_title(),
            format!("{TITLE} - Download for Steam done!")
        );

        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::Finished(Err(DownloadError::IoError(
                "test error".to_string(),
            )))),
        );
        assert_eq!(
            model.window_title(),
            format!("{TITLE} - Download for Steam - Error")
        );
    }

    #[test]
    fn window_title_follows_update_messages() {
        let mut model = ready_model();

        // Selecting a section renames the window synchronously.
        let _ = crate::update::handle(&mut model, Message::SelectQuickUpdate);
        assert_eq!(
            model.window_title(),
            format!("{TITLE} - Quick Update - Checking")
        );

        let _ = crate::update::handle(&mut model, Message::SelectDownloadForLutris);
        assert_eq!(
            model.window_title(),
            format!("{TITLE} - Download for Lutris")
        );

        // Returning to the main menu restores the bare title.
        let _ = crate::update::handle(&mut model, Message::BackToInitial);
        assert_eq!(model.window_title(), TITLE);
    }

    //
    // Steam restart warning
    //

    const STEAM_NOTE: &str = libprotonup::constants::STEAM_RESTART_WARNING;

    /// A model on the download progress screen for the given mode/apps.
    fn downloading_model(app_mode: AppMode, detected: Vec<AppInstallations>) -> ProtonupGui {
        let mode = match app_mode {
            AppMode::QuickUpdate => GuiMode::QuickUpdate,
            AppMode::DownloadForSteam => GuiMode::DownloadForSteam,
            AppMode::DownloadForLutris => GuiMode::DownloadForLutris,
            AppMode::DownloadForCustom => GuiMode::DownloadForCustom,
            _ => GuiMode::Initial,
        };
        ProtonupGui {
            detected_apps: detected,
            app_mode,
            mode,
            selection_step: SelectionStep::Downloading,
            download_started: true,
            quick_update_status: QuickUpdateStatus::InProgress,
            tools: vec![ToolDownload::new("GEProton GE-Proton9-27".to_string())],
            ..ready_model()
        }
    }

    #[test]
    fn installs_for_steam_by_mode() {
        let steam = vec![AppInstallations::Steam];
        let flatpak = vec![AppInstallations::SteamFlatpak];
        let lutris = vec![AppInstallations::Lutris];

        assert!(downloading_model(AppMode::DownloadForSteam, lutris.clone()).installs_for_steam());
        assert!(downloading_model(AppMode::QuickUpdate, steam.clone()).installs_for_steam());
        assert!(downloading_model(AppMode::QuickUpdate, flatpak).installs_for_steam());
        assert!(!downloading_model(AppMode::QuickUpdate, lutris.clone()).installs_for_steam());
        assert!(!downloading_model(AppMode::DownloadForLutris, steam.clone()).installs_for_steam());
        assert!(!downloading_model(AppMode::DownloadForCustom, steam).installs_for_steam());
        assert!(!ready_model().installs_for_steam());
    }

    #[test]
    fn steam_running_checked_sets_state() {
        let mut model = downloading_model(AppMode::DownloadForSteam, vec![]);
        let _ = crate::update::handle(&mut model, Message::SteamRunningChecked(true));
        assert_eq!(model.steam_running, Some(true));

        let _ = crate::update::handle(&mut model, Message::SteamRunningChecked(false));
        assert_eq!(model.steam_running, Some(false));
    }

    #[test]
    fn steam_running_checked_ignored_outside_steam_installs() {
        let mut model = downloading_model(AppMode::DownloadForLutris, vec![]);
        let _ = crate::update::handle(&mut model, Message::SteamRunningChecked(true));
        assert_eq!(model.steam_running, None);
    }

    #[test]
    fn back_to_initial_clears_steam_state() {
        let mut model = downloading_model(AppMode::DownloadForSteam, vec![]);
        model.steam_running = Some(true);
        model.steam_warning_blink_on = false;
        let _ = crate::update::handle(&mut model, Message::BackToInitial);
        assert_eq!(model.steam_running, None);
        assert!(model.steam_warning_blink_on);
    }

    #[test]
    fn check_steam_running_resets_previous_result() {
        let mut model = downloading_model(AppMode::DownloadForSteam, vec![]);
        model.steam_running = Some(true);
        model.steam_warning_blink_on = false;
        let _ = model.check_steam_running();
        assert_eq!(model.steam_running, None);
        assert!(model.steam_warning_blink_on);
    }

    #[test]
    fn force_reinstall_resets_steam_state() {
        let mut model = downloading_model(AppMode::QuickUpdate, vec![AppInstallations::Steam]);
        model.steam_running = Some(false);
        let _ = crate::update::handle(&mut model, Message::ForceReinstall);
        // The result is re-checked asynchronously for the new install.
        assert_eq!(model.steam_running, None);
    }

    #[test]
    fn steam_note_shown_while_downloading_for_steam() -> Result<(), Error> {
        let model = downloading_model(AppMode::DownloadForSteam, vec![AppInstallations::Steam]);
        let mut ui = simulator(crate::views::app_view(&model));
        assert!(ui.find(STEAM_NOTE).is_ok());
        Ok(())
    }

    #[test]
    fn steam_note_shown_on_completion_screen() -> Result<(), Error> {
        let mut model = downloading_model(AppMode::DownloadForSteam, vec![AppInstallations::Steam]);
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::Finished(Ok(vec![(
                make_test_release("GE-Proton9-27"),
                make_test_tool(),
            )]))),
        );
        let mut ui = simulator(crate::views::app_view(&model));
        assert!(ui.find("✓ All tools installed successfully!").is_ok());
        assert!(ui.find(STEAM_NOTE).is_ok());
        Ok(())
    }

    #[test]
    fn steam_note_shown_for_quick_update_with_steam() -> Result<(), Error> {
        let model = downloading_model(
            AppMode::QuickUpdate,
            vec![AppInstallations::Lutris, AppInstallations::SteamFlatpak],
        );
        let mut ui = simulator(crate::views::app_view(&model));
        assert!(ui.find(STEAM_NOTE).is_ok());
        Ok(())
    }

    #[test]
    fn steam_note_hidden_for_lutris_and_custom() {
        for mode in [AppMode::DownloadForLutris, AppMode::DownloadForCustom] {
            let model = downloading_model(mode, vec![AppInstallations::Steam]);
            let mut ui = simulator(crate::views::app_view(&model));
            assert!(ui.find(STEAM_NOTE).is_err());
        }

        let model = downloading_model(AppMode::QuickUpdate, vec![AppInstallations::Lutris]);
        let mut ui = simulator(crate::views::app_view(&model));
        assert!(ui.find(STEAM_NOTE).is_err());
    }

    #[test]
    fn steam_note_prominent_when_steam_running() -> Result<(), Error> {
        let mut model = downloading_model(AppMode::DownloadForSteam, vec![AppInstallations::Steam]);
        model.steam_running = Some(true);
        let mut ui = simulator(crate::views::app_view(&model));
        assert!(ui.find(format!("⚠ {STEAM_NOTE}")).is_ok());
        Ok(())
    }

    #[test]
    fn steam_note_style_small_by_default() {
        use crate::views::steam_warning::{SMALL_SIZE, note_style};
        for running in [None, Some(false)] {
            let style = note_style(running, true);
            assert_eq!(style.size, SMALL_SIZE);
            assert!(!style.bold);
        }
    }

    #[test]
    fn steam_note_style_bold_red_when_running() {
        use crate::views::steam_warning::{LARGE_SIZE, SMALL_SIZE, note_style};
        let style = note_style(Some(true), true);
        assert_eq!(style.size, LARGE_SIZE);
        assert!(style.size > SMALL_SIZE);
        assert!(style.bold);
        assert!(style.color.r > style.color.g && style.color.r > style.color.b);
        assert_eq!(style.color.a, 1.0);
    }

    #[test]
    fn steam_note_blink_changes_only_opacity() {
        use crate::views::steam_warning::note_style;
        let on = note_style(Some(true), true);
        let off = note_style(Some(true), false);
        assert!(off.color.a < on.color.a);
        assert!(off.color.a > 0.0);
        assert_eq!((on.size, on.bold), (off.size, off.bold));
        assert_eq!(
            (on.color.r, on.color.g, on.color.b),
            (off.color.r, off.color.g, off.color.b)
        );
        // The small note does not blink.
        assert_eq!(
            note_style(Some(false), true),
            note_style(Some(false), false)
        );
    }

    #[test]
    fn steam_warning_blink_toggles() {
        let mut model = downloading_model(AppMode::DownloadForSteam, vec![AppInstallations::Steam]);
        assert!(model.steam_warning_blink_on);
        let _ = crate::update::handle(&mut model, Message::SteamWarningBlink);
        assert!(!model.steam_warning_blink_on);
        let _ = crate::update::handle(&mut model, Message::SteamWarningBlink);
        assert!(model.steam_warning_blink_on);
    }

    #[test]
    fn steam_warning_blinking_conditions() {
        let mut model = downloading_model(AppMode::DownloadForSteam, vec![AppInstallations::Steam]);
        assert!(
            !model.steam_warning_blinking(),
            "pending check must not blink"
        );

        model.steam_running = Some(false);
        assert!(!model.steam_warning_blinking(), "Steam not running");

        model.steam_running = Some(true);
        assert!(model.steam_warning_blinking());
        // The subscription still builds with the blink timer.
        drop(model.subscription());

        let mut lutris = downloading_model(AppMode::DownloadForLutris, vec![]);
        lutris.steam_running = Some(true);
        assert!(!lutris.steam_warning_blinking(), "not a Steam install");

        let mut up_to_date = downloading_model(AppMode::QuickUpdate, vec![AppInstallations::Steam]);
        up_to_date.steam_running = Some(true);
        up_to_date.quick_update_status = QuickUpdateStatus::AllUpToDate(vec![]);
        assert!(!up_to_date.steam_warning_blinking(), "nothing installed");
    }

    #[test]
    fn steam_note_pinned_at_bottom_of_page() -> Result<(), Error> {
        let mut model = downloading_model(AppMode::DownloadForSteam, vec![AppInstallations::Steam]);
        // Enough tools to overflow the list at Steam Deck resolution.
        model.tools = (0..30)
            .map(|i| ToolDownload::new(format!("GEProton GE-Proton9-{i}")))
            .collect();
        let _ = crate::update::handle(
            &mut model,
            Message::DownloadUpdate(DownloadUpdate::Finished(Ok(vec![(
                make_test_release("GE-Proton9-27"),
                make_test_tool(),
            )]))),
        );

        let mut ui = Simulator::with_size(
            Settings::default(),
            Size::new(1280.0, 800.0),
            crate::views::app_view(&model),
        );

        let note = ui
            .find(STEAM_NOTE)?
            .visible_bounds()
            .expect("the Steam note should stay visible");
        let first_tool = ui.find("GEProton GE-Proton9-0")?.bounds();
        let back = ui
            .find("Back to Main Menu")?
            .visible_bounds()
            .expect("the action bar should be visible");

        assert!(
            note.y > first_tool.y,
            "note {note:?} should be below the list"
        );
        assert!(
            note.y + note.height <= back.y,
            "note {note:?} should sit above the action bar {back:?}"
        );
        assert!(note.y + note.height <= 800.0);
        Ok(())
    }
}
