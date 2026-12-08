//! Main-pane message shown when the app chosen in "Download for Steam" or
//! "Download for Lutris" is not installed.

use iced::widget::{Column, center, container, text};
use iced::{Element, Fill};

use libprotonup::apps::App;

use crate::message::Message;

/// Where users report detection bugs (the crate's `repository` field).
pub(crate) const REPO_URL: &str = env!("CARGO_PKG_REPOSITORY");

/// First line: which app is missing and what to do instead.
pub(crate) fn headline(app: &App) -> String {
    format!("{app} not detected. Choose other or use \"Custom Location\" instead.")
}

/// Second line: where to report a detection bug.
pub(crate) fn report_line() -> String {
    format!("Is this a bug? Report in {REPO_URL}")
}

pub(crate) fn view(app: &App) -> Element<'static, Message> {
    let lines = Column::new()
        .spacing(10)
        .align_x(iced::Center)
        .push(text(headline(app)).size(18))
        .push(text(report_line()).size(14));

    container(center(lines)).width(Fill).height(Fill).into()
}
