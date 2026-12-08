use iced::widget::{Column, center, container, text};
use iced::{Element, Fill};

use crate::message::{AppMode, GuiMode, Message, QuickUpdateStatus, SelectionStep};
use crate::state::ProtonupGui;

use super::action_bar::Action;
use super::{
    app_not_detected, confirm_reinstall, custom_location, download_progress, manage_installations,
    quick_update, tool_selection, tool_variant_selection, version_selection,
};

/// The action bar for the current state.
///
/// This is the single source of truth for the action pane: both rendering and
/// [`crate::input::pane_grid`] derive from it, so focus order always matches
/// what is on screen.
pub(crate) fn view_actions(state: &ProtonupGui) -> Vec<Action> {
    if state.app_mode == AppMode::None {
        return Vec::new();
    }

    if downloading(state) {
        return download_progress::actions(state);
    }

    match &state.mode {
        GuiMode::QuickUpdate => quick_update::actions(state),
        GuiMode::DownloadForSteam | GuiMode::DownloadForLutris | GuiMode::DownloadForCustom => {
            view_selection_actions(state)
        }
        GuiMode::CheckWhatsNew => version_selection::actions(state),
        GuiMode::ManageInstallations => manage_installations::actions(state),
        GuiMode::Initial => Vec::new(),
    }
}

pub(crate) fn downloading(state: &ProtonupGui) -> bool {
    state.download_started
        && state.selection_step == SelectionStep::Downloading
        && !matches!(
            state.quick_update_status,
            QuickUpdateStatus::Checking | QuickUpdateStatus::AllUpToDate(_)
        )
}

pub(crate) fn view_main_content(state: &ProtonupGui) -> Element<'_, Message> {
    let content: Element<Message> = {
        if state.app_mode == AppMode::None {
            container(center(text("⬅️ Choose your option").size(18)))
                .width(Fill)
                .height(Fill)
                .into()
        } else if downloading(state) {
            Column::new()
                .spacing(10)
                .push(download_progress::view(state))
                .into()
        } else {
            match &state.mode {
                GuiMode::QuickUpdate => quick_update::view(state),
                GuiMode::DownloadForSteam
                | GuiMode::DownloadForLutris
                | GuiMode::DownloadForCustom
                | GuiMode::CheckWhatsNew => view_selection_flow(state),
                GuiMode::ManageInstallations => manage_installations::view(state),
                _ => container(center(text("⬅️ Choose your option").size(18)))
                    .width(Fill)
                    .height(Fill)
                    .into(),
            }
        }
    };

    container(content).width(Fill).height(Fill).into()
}

fn view_selection_actions(state: &ProtonupGui) -> Vec<Action> {
    if state.mode == GuiMode::DownloadForCustom && state.selection_step == SelectionStep::Initial {
        return custom_location::actions(state);
    }

    match &state.selection_step {
        SelectionStep::SelectingTools => tool_selection::actions(state),
        SelectionStep::SelectingVersions => version_selection::actions(state),
        SelectionStep::SelectingArchitecture => tool_variant_selection::actions(state),
        SelectionStep::ConfirmReinstall => confirm_reinstall::actions(state),
        SelectionStep::Initial | SelectionStep::Downloading => Vec::new(),
    }
}

fn view_selection_flow(state: &ProtonupGui) -> Element<'_, Message> {
    if state.mode == GuiMode::DownloadForCustom && state.selection_step == SelectionStep::Initial {
        return custom_location::view(state);
    }

    match &state.selection_step {
        SelectionStep::Initial => match &state.app_not_detected {
            Some(app) => app_not_detected::view(app),
            None => text("Initializing...").size(14).into(),
        },
        SelectionStep::SelectingTools => tool_selection::view(state),
        SelectionStep::SelectingVersions => version_selection::view(state),
        SelectionStep::SelectingArchitecture => tool_variant_selection::view(state),
        SelectionStep::ConfirmReinstall => confirm_reinstall::view(state),
        SelectionStep::Downloading => text("Preparing downloads...").size(14).into(),
    }
}
