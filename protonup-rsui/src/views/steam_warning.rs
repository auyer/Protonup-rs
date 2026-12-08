//! Note reminding users that Steam may need a restart to pick up newly
//! installed compatibility tools.
//!
//! The note is small and muted by default. When Steam is running it becomes
//! larger, bold, and blinks red.

use std::time::Duration;

use iced::font::Weight;
use iced::widget::text;
use iced::{Color, Element, Font};

use libprotonup::constants::STEAM_RESTART_WARNING;

use crate::message::Message;
use crate::state::ProtonupGui;

/// Time between blink phase changes of the prominent warning.
pub(crate) const BLINK_INTERVAL: Duration = Duration::from_millis(500);

/// Text size of the default (Steam not running) note.
pub(crate) const SMALL_SIZE: f32 = 11.0;
/// Text size of the prominent (Steam running) warning.
pub(crate) const LARGE_SIZE: f32 = 16.0;

const MUTED: Color = Color::from_rgb(0.65, 0.65, 0.65);
const RED: Color = Color::from_rgb(1.0, 0.25, 0.25);
/// Opacity of the red warning during the "off" blink phase. Kept above zero
/// so the text stays readable and the layout never jumps.
const BLINK_OFF_ALPHA: f32 = 0.25;

/// Visual style of the note.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NoteStyle {
    pub size: f32,
    pub bold: bool,
    pub color: Color,
}

/// The style for the given Steam state and blink phase.
///
/// `steam_running` is `None` while the check is pending; the small note is
/// shown in that case.
pub(crate) fn note_style(steam_running: Option<bool>, blink_on: bool) -> NoteStyle {
    if steam_running == Some(true) {
        let alpha = if blink_on { 1.0 } else { BLINK_OFF_ALPHA };
        NoteStyle {
            size: LARGE_SIZE,
            bold: true,
            color: Color { a: alpha, ..RED },
        }
    } else {
        NoteStyle {
            size: SMALL_SIZE,
            bold: false,
            color: MUTED,
        }
    }
}

/// The label of the note, with a warning sign when Steam is running.
pub(crate) fn label(steam_running: Option<bool>) -> String {
    if steam_running == Some(true) {
        format!("⚠ {STEAM_RESTART_WARNING}")
    } else {
        STEAM_RESTART_WARNING.to_string()
    }
}

/// The note, or `None` when the current flow does not install into Steam.
pub(crate) fn view(state: &ProtonupGui) -> Option<Element<'_, Message>> {
    if !state.installs_for_steam() {
        return None;
    }

    let style = note_style(state.steam_running, state.steam_warning_blink_on);
    let font = if style.bold {
        Font {
            weight: Weight::Bold,
            ..Font::DEFAULT
        }
    } else {
        Font::DEFAULT
    };

    Some(
        text(label(state.steam_running))
            .size(style.size)
            .font(font)
            .color(style.color)
            .into(),
    )
}
