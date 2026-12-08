//! Pure keyboard/gamepad-to-message mapping, pane focus grids and focus
//! movement rules. Everything in here is side-effect free so it can be unit
//! tested without an iced runtime.

use std::time::{Duration, Instant};

use gilrs::Button;

use iced::Task;
use iced::keyboard::{self, Key};
use iced::widget::Id;

use crate::message::{Focusable, Message, NavAction, Pane};
use crate::state::ProtonupGui;
use crate::views::{
    confirm_reinstall, custom_location, download_progress, manage_installations, quick_update,
    scroll_id, selection_flow, sidebar, tool_selection, tool_variant_selection, version_selection,
};

const STICK_DEADZONE: f32 = 0.5;
/// Deadzone for the right stick before it drives scrolling.
const RIGHT_STICK_SCROLL_DEADZONE: f32 = 0.25;
/// Pixel step per tick at full right-stick deflection.
const RIGHT_STICK_SCROLL_SPEED: f32 = 25.0;

/// Maps an ignored iced keyboard event to a navigation message.
///
/// Returns `None` for events that should not drive navigation (repeats of
/// activation keys, unknown keys, …).
pub(crate) fn keyboard_to_message(event: &keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed {
        key,
        modified_key,
        modifiers,
        repeat,
        ..
    } = event
    else {
        return None;
    };

    let named = match key {
        Key::Named(named) => *named,
        // `?` is layout-dependent, so it is matched on the modified character.
        Key::Character(_) => {
            if !repeat && modified_key.as_ref() == Key::Character("?") {
                return Some(Message::ToggleKeyboardShortcuts);
            }
            return None;
        }
        Key::Unidentified => return None,
    };

    let action = match named {
        keyboard::key::Named::Tab => {
            if modifiers.shift() {
                NavAction::FocusPreviousPane
            } else {
                NavAction::FocusNextPane
            }
        }
        keyboard::key::Named::ArrowUp => NavAction::MoveUp,
        keyboard::key::Named::ArrowDown => NavAction::MoveDown,
        keyboard::key::Named::ArrowLeft => NavAction::MoveLeft,
        keyboard::key::Named::ArrowRight => NavAction::MoveRight,
        keyboard::key::Named::Space if !repeat => NavAction::Select,
        keyboard::key::Named::Enter if !repeat => NavAction::Primary,
        keyboard::key::Named::Escape if !repeat => return Some(Message::CloseShortcuts),
        _ => return None,
    };

    Some(Message::Nav(action))
}

/// Maps a raw runtime event to [`Message::PointerUsed`] when it is a mouse
/// or touch interaction.
///
/// Only presses and wheel scrolls count: cursor motion alone can be
/// synthesized by the compositor (e.g. gamescope warping the cursor) and must
/// not hide the controller highlight.
pub(crate) fn pointer_to_message(
    event: iced::Event,
    _status: iced::event::Status,
    _window: iced::window::Id,
) -> Option<Message> {
    use iced::{mouse, touch};

    match event {
        iced::Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. })
        | iced::Event::Touch(touch::Event::FingerPressed { .. }) => Some(Message::PointerUsed),
        _ => None,
    }
}

/// Maps a window-opened event to [`Message::WindowOpened`].
pub(crate) fn window_opened_message(
    event: iced::Event,
    _status: iced::event::Status,
    window: iced::window::Id,
) -> Option<Message> {
    match event {
        iced::Event::Window(iced::window::Event::Opened { size, .. }) => {
            Some(Message::WindowOpened(window, size))
        }
        _ => None,
    }
}

/// The app scale factor that makes a window of `window` size fit `monitor`,
/// or `None` when it already fits.
///
/// Both sizes must be logical sizes at the same scale factor. Under
/// gamescope (Steam Deck Game Mode) X11 can report a high DPI (a scale
/// factor of about 2.17), so a 1280x800 logical window becomes 2773x1733
/// physical pixels on a 1280x800 screen. gamescope still shows it shrunk to
/// fit, but the pointer is limited to the screen, so taps can never reach the
/// lower and right parts of the window. Scaling the app down by this factor
/// (and resizing the window) makes the window match the screen again.
pub(crate) fn fit_scale(window: iced::Size, monitor: iced::Size) -> Option<f32> {
    // Tolerates the rounding of logical sizes (e.g. 1279.85 for 1280).
    const TOLERANCE: f32 = 1.0;

    if window.width <= 0.0 || window.height <= 0.0 || monitor.width <= 0.0 || monitor.height <= 0.0
    {
        return None;
    }

    if window.width <= monitor.width + TOLERANCE && window.height <= monitor.height + TOLERANCE {
        return None;
    }

    Some((monitor.width / window.width).min(monitor.height / window.height))
}

/// Environment variable that turns on pointer/touch input diagnostics.
pub(crate) const DEBUG_INPUT_ENV: &str = "PROTONUP_DEBUG_INPUT";

/// Whether input diagnostics were requested (`PROTONUP_DEBUG_INPUT` set to
/// anything other than empty or `0`).
pub(crate) fn debug_input_enabled() -> bool {
    std::env::var(DEBUG_INPUT_ENV).is_ok_and(|value| !value.is_empty() && value != "0")
}

/// Describes mouse, touch and window-geometry events for input diagnostics.
///
/// Every other event is ignored. The text includes the event status, so a
/// log shows whether a widget consumed the event.
pub(crate) fn debug_input_message(
    event: iced::Event,
    status: iced::event::Status,
    window: iced::window::Id,
) -> Option<Message> {
    use iced::window::Event as WindowEvent;

    match event {
        iced::Event::Window(WindowEvent::Opened { position, size }) => {
            Some(Message::DebugWindowOpened(
                window,
                format!("window opened size={size:?} position={position:?}"),
            ))
        }
        iced::Event::Window(
            ref window_event @ (WindowEvent::Resized(_)
            | WindowEvent::Rescaled(_)
            | WindowEvent::Focused
            | WindowEvent::Unfocused),
        ) => Some(Message::DebugInput(format!("window {window_event:?}"))),
        iced::Event::Mouse(_) | iced::Event::Touch(_) => {
            Some(Message::DebugInput(format!("{event:?} [{status:?}]")))
        }
        _ => None,
    }
}

/// Maps a just-pressed gamepad button to a navigation message.
pub(crate) fn gamepad_to_message(button: Button) -> Option<Message> {
    let action = match button {
        Button::RightTrigger | Button::RightTrigger2 => NavAction::FocusNextPane,
        Button::LeftTrigger | Button::LeftTrigger2 => NavAction::FocusPreviousPane,
        Button::DPadUp => NavAction::MoveUp,
        Button::DPadDown => NavAction::MoveDown,
        Button::DPadLeft => NavAction::MoveLeft,
        Button::DPadRight => NavAction::MoveRight,
        Button::South => NavAction::Select,
        Button::Start => NavAction::Primary,
        Button::East => return Some(Message::CloseShortcuts),
        Button::North => return Some(Message::ToggleControllerShortcuts),
        _ => return None,
    };

    Some(Message::Nav(action))
}

/// Maps a right-stick sample to a continuous scroll request.
///
/// Returns `None` while the stick sits in the deadzone. The returned delta is
/// a pixel step for the current tick: pushing the stick up scrolls toward the
/// top of the content (matching the left stick's "up = up" direction), and
/// pushing it right scrolls to the right.
pub(crate) fn right_stick_to_scroll(stick: (f32, f32)) -> Option<Message> {
    let (x, y) = stick;

    if x.abs() < RIGHT_STICK_SCROLL_DEADZONE && y.abs() < RIGHT_STICK_SCROLL_DEADZONE {
        return None;
    }

    // `y` is negated: a positive stick `y` (pushed up) should scroll the view
    // toward the top, i.e. a negative iced offset delta.
    Some(Message::Scroll {
        x: x * RIGHT_STICK_SCROLL_SPEED,
        y: -y * RIGHT_STICK_SCROLL_SPEED,
    })
}

/// The direction the left stick is currently pointing (dominant axis only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StickDirection {
    Up,
    Down,
    Left,
    Right,
}

impl StickDirection {
    fn button(self) -> Button {
        match self {
            Self::Up => Button::DPadUp,
            Self::Down => Button::DPadDown,
            Self::Left => Button::DPadLeft,
            Self::Right => Button::DPadRight,
        }
    }
}

/// How long a direction must be held before it starts repeating.
pub(crate) const REPEAT_INITIAL_DELAY: Duration = Duration::from_millis(400);
/// Time between repeated moves once repeating has started.
pub(crate) const REPEAT_INTERVAL: Duration = Duration::from_millis(100);

/// Hold-to-repeat timer for one input source (the D-pad or the left stick).
///
/// A press fires once immediately. While the key stays held, [`Self::poll`]
/// fires again after [`REPEAT_INITIAL_DELAY`] and then every
/// [`REPEAT_INTERVAL`]. The caller passes the current time in, so the logic
/// is deterministic and testable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HoldRepeat<K> {
    /// The held key and the instant it fires next.
    held: Option<(K, Instant)>,
}

impl<K> Default for HoldRepeat<K> {
    fn default() -> Self {
        Self { held: None }
    }
}

impl<K: Copy + Eq> HoldRepeat<K> {
    /// Starts holding `key` and fires it once. Pressing a new key while
    /// another is held replaces it and restarts the delay.
    pub fn press(&mut self, key: K, now: Instant) -> K {
        self.held = Some((key, now + REPEAT_INITIAL_DELAY));
        key
    }

    /// Stops repeating `key`. Releasing a key that is not the held one (e.g.
    /// a late release after switching direction) is ignored.
    pub fn release(&mut self, key: K) {
        if self.held_key() == Some(key) {
            self.held = None;
        }
    }

    /// Forgets any held key.
    pub fn clear(&mut self) {
        self.held = None;
    }

    /// The key currently held, if any.
    pub fn held_key(&self) -> Option<K> {
        self.held.map(|(key, _)| key)
    }

    /// Fires the held key when its repeat is due.
    ///
    /// The next repeat is scheduled from `now`, so a late poll fires at most
    /// once instead of catching up with a burst of moves.
    pub fn poll(&mut self, now: Instant) -> Option<K> {
        let (key, next) = self.held.as_mut()?;
        if now < *next {
            return None;
        }
        *next = now + REPEAT_INTERVAL;
        Some(*key)
    }
}

/// Maps a D-pad button to its direction. Other buttons return `None`.
pub(crate) fn dpad_direction(button: Button) -> Option<StickDirection> {
    match button {
        Button::DPadUp => Some(StickDirection::Up),
        Button::DPadDown => Some(StickDirection::Down),
        Button::DPadLeft => Some(StickDirection::Left),
        Button::DPadRight => Some(StickDirection::Right),
        _ => None,
    }
}

fn direction_message(direction: StickDirection) -> Option<Message> {
    gamepad_to_message(direction.button())
}

/// Cross-poll state for the left stick.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct StickState {
    repeat: HoldRepeat<StickDirection>,
}

impl StickState {
    /// Feeds one stick sample in and emits at most one navigation message.
    ///
    /// Pushing the stick past the deadzone moves once. Holding it in the
    /// same direction repeats the move (see [`HoldRepeat`]). Changing
    /// direction moves immediately, and returning to the deadzone stops.
    pub fn sample(&mut self, stick: (f32, f32), now: Instant) -> Option<Message> {
        let (x, y) = stick;

        let direction = if y.abs() >= STICK_DEADZONE && y.abs() >= x.abs() {
            if y < 0.0 {
                StickDirection::Down
            } else {
                StickDirection::Up
            }
        } else if x.abs() >= STICK_DEADZONE {
            if x < 0.0 {
                StickDirection::Left
            } else {
                StickDirection::Right
            }
        } else {
            // Inside the deadzone.
            self.repeat.clear();
            return None;
        };

        let fired = if self.repeat.held_key() == Some(direction) {
            self.repeat.poll(now)
        } else {
            Some(self.repeat.press(direction, now))
        };

        fired.and_then(direction_message)
    }
}

/// Input state of one gamepad: D-pad and left-stick hold-to-repeat.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct PadState {
    dpad: HoldRepeat<StickDirection>,
    stick: StickState,
}

impl PadState {
    /// Handles a button press. D-pad directions start hold-to-repeat; every
    /// other button fires once per press.
    pub fn button_pressed(&mut self, button: Button, now: Instant) -> Option<Message> {
        match dpad_direction(button) {
            Some(direction) => direction_message(self.dpad.press(direction, now)),
            None => gamepad_to_message(button),
        }
    }

    /// Handles a button release, stopping a held D-pad direction.
    pub fn button_released(&mut self, button: Button) {
        if let Some(direction) = dpad_direction(button) {
            self.dpad.release(direction);
        }
    }

    /// Called once per poll tick: emits a due D-pad repeat and the left-stick
    /// message for the current stick sample.
    pub fn tick(&mut self, left_stick: (f32, f32), now: Instant) -> Vec<Message> {
        self.dpad
            .poll(now)
            .and_then(direction_message)
            .into_iter()
            .chain(self.stick.sample(left_stick, now))
            .collect()
    }
}

/// The focusable options of one pane, as a 2D grid of rows (each row is a
/// horizontal group of options in rendering order).
pub(crate) fn pane_grid(state: &ProtonupGui, pane: Pane) -> Vec<Vec<Focusable>> {
    match pane {
        Pane::Sidebar => sidebar::focusable_options(state),
        Pane::Main => main_grid(state),
        Pane::Actions => actions_grid(state),
    }
}

fn downloading(state: &ProtonupGui) -> bool {
    selection_flow::downloading(state)
}

fn main_grid(state: &ProtonupGui) -> Vec<Vec<Focusable>> {
    if downloading(state) {
        return download_progress::main_focusable_options(state);
    }

    match &state.mode {
        crate::message::GuiMode::QuickUpdate => quick_update::main_focusable_options(state),
        crate::message::GuiMode::DownloadForSteam
        | crate::message::GuiMode::DownloadForLutris
        | crate::message::GuiMode::DownloadForCustom
        | crate::message::GuiMode::CheckWhatsNew => {
            if state.mode == crate::message::GuiMode::DownloadForCustom
                && state.selection_step == crate::message::SelectionStep::Initial
            {
                custom_location::main_focusable_options(state)
            } else {
                main_selection_grid(state).unwrap_or_default()
            }
        }
        crate::message::GuiMode::ManageInstallations => {
            manage_installations::main_focusable_options(state)
        }
        _ => Vec::new(),
    }
}

fn main_selection_grid(state: &ProtonupGui) -> Option<Vec<Vec<Focusable>>> {
    match state.selection_step {
        crate::message::SelectionStep::SelectingTools => {
            Some(tool_selection::main_focusable_options(state))
        }
        crate::message::SelectionStep::SelectingVersions => {
            Some(version_selection::main_focusable_options(state))
        }
        crate::message::SelectionStep::SelectingArchitecture => {
            Some(tool_variant_selection::main_focusable_options(state))
        }
        crate::message::SelectionStep::ConfirmReinstall => {
            Some(confirm_reinstall::main_focusable_options(state))
        }
        _ => None,
    }
}

fn actions_grid(state: &ProtonupGui) -> Vec<Vec<Focusable>> {
    let actions: Vec<Focusable> = crate::views::main_content_actions(state)
        .into_iter()
        .filter_map(|action| {
            action
                .message
                .as_ref()
                .map(|message| Focusable::new(message.clone()))
        })
        .collect();

    if actions.is_empty() {
        Vec::new()
    } else {
        vec![actions]
    }
}

/// The view's primary "advance" action (Enter / Start), if any.
pub(crate) fn primary_action(state: &ProtonupGui) -> Option<Message> {
    if downloading(state) {
        return download_progress::primary_action(state);
    }

    match &state.mode {
        crate::message::GuiMode::QuickUpdate => quick_update::primary_action(state),
        crate::message::GuiMode::ManageInstallations => manage_installations::primary_action(state),
        crate::message::GuiMode::DownloadForCustom
            if state.selection_step == crate::message::SelectionStep::Initial =>
        {
            Some(Message::ToolSelectionConfirmed)
        }
        crate::message::GuiMode::DownloadForSteam
        | crate::message::GuiMode::DownloadForLutris
        | crate::message::GuiMode::DownloadForCustom
            if state.selection_step == crate::message::SelectionStep::ConfirmReinstall =>
        {
            Some(Message::ConfirmReinstallSelection)
        }
        crate::message::GuiMode::DownloadForSteam
        | crate::message::GuiMode::DownloadForLutris
        | crate::message::GuiMode::DownloadForCustom
        | crate::message::GuiMode::CheckWhatsNew
            if state.selection_step == crate::message::SelectionStep::SelectingVersions =>
        {
            // Check What's New has no "advance" action; Enter falls back to
            // activating the focused version.
            (state.mode != crate::message::GuiMode::CheckWhatsNew)
                .then_some(Message::StartSelectedDownloads)
        }
        _ => None,
    }
}

/// Whether the given pane currently has any focusable option (i.e. is
/// relevant to the current view). Tabbing must never land on a hidden pane.
pub(crate) fn pane_is_active(state: &ProtonupGui, pane: Pane) -> bool {
    !pane_grid(state, pane).is_empty()
}

/// Applies a navigation action to the focus state, clamping the cursor into
/// the current pane grid. Returns the domain message to dispatch when the
/// action activates something.
pub(crate) fn apply_nav_action(state: &mut ProtonupGui, action: NavAction) -> Option<Message> {
    let focus = &mut state.focus;
    focus.engaged = true;

    match action {
        NavAction::FocusNextPane => {
            focus_pane_cycled(state, true);
        }
        NavAction::FocusPreviousPane => {
            focus_pane_cycled(state, false);
        }
        NavAction::MoveUp | NavAction::MoveDown | NavAction::MoveLeft | NavAction::MoveRight => {
            move_focus(state, action);
        }
        NavAction::Select => {
            return focused_option(state)
                .filter(|option| option.widget_focus.is_none())
                .map(|option| option.message);
        }
        NavAction::Primary => {
            // Enter/Start first moves focus to the view's main button on the
            // action bar. Only when focus is already on that button does it
            // trigger it. Without a main action, it falls back to activating
            // the focused option.
            if let Some(main_action) = primary_action(state) {
                let on_main_button = state.focus.pane == Pane::Actions
                    && state.focus.row == 0
                    && state.focus.col == 0;

                if on_main_button {
                    return Some(main_action);
                }

                state.focus.pane = Pane::Actions;
                state.focus.row = 0;
                state.focus.col = 0;
                return None;
            }

            return focused_option(state)
                .filter(|option| option.widget_focus.is_none())
                .map(|option| option.message);
        }
    }

    None
}

/// Moves focus to the next (`true`) or previous (`false`) *active* pane,
/// skipping hidden panes until one with options is found.
pub(crate) fn focus_pane_cycled(state: &mut ProtonupGui, forward: bool) {
    let mut pane = if forward {
        state.focus.pane.next()
    } else {
        state.focus.pane.previous()
    };

    // Guard against a pane cycle with no active pane at all.
    for _ in 0..3 {
        if pane_is_active(state, pane) {
            break;
        }
        pane = if forward {
            pane.next()
        } else {
            pane.previous()
        };
    }

    state.focus.pane = pane;
    state.focus.row = 0;
    state.focus.col = 0;
}

/// Keeps the focus cursor on an option that exists in the current view.
///
/// Views can change without any navigation input (mouse/touch clicks, async
/// results), which may leave the cursor on a pane that is now empty or past
/// the end of a shorter list. That hides the highlight and makes directional
/// input do nothing, so after every update the cursor is moved to the next
/// active pane and clamped into its grid.
pub(crate) fn repair_focus(state: &mut ProtonupGui) {
    if !pane_is_active(state, state.focus.pane) {
        focus_pane_cycled(state, true);
    }

    let grid = pane_grid(state, state.focus.pane);
    let Some(last_row) = grid.len().checked_sub(1) else {
        // No pane has any option at all; nothing to clamp to.
        return;
    };

    let row = state.focus.row.min(last_row);
    let last_col = grid[row].len().saturating_sub(1);
    state.focus.row = row;
    state.focus.col = state.focus.col.min(last_col);
}

/// Whether a `Select` on the current focus should focus a text input instead
/// of dispatching a message.
pub(crate) fn focused_widget_focus(state: &ProtonupGui) -> Option<iced::widget::Id> {
    focused_option(state)?.widget_focus
}

/// Moves the focus cursor within the current pane. Left/right navigation
/// falls back to pane cycling when there is no horizontal neighbor.
fn move_focus(state: &mut ProtonupGui, action: NavAction) {
    let pane = state.focus.pane;
    let grid = pane_grid(state, pane);
    let focus = &mut state.focus;

    // Clamps the current cursor into the grid (the grid may have shrunk
    // since the last move, e.g. when a list finished loading).
    let rows = grid.len();
    if rows == 0 {
        // The focused pane has nothing to navigate (e.g. a click switched to a
        // view where it is empty): jump to a pane that does.
        focus_pane_cycled(state, true);
        return;
    }
    let row = focus.row.min(rows - 1);
    let cols = grid[row].len().max(1);
    let col = focus.col.min(cols - 1);
    focus.row = row;
    focus.col = col;

    match action {
        NavAction::MoveUp => {
            if row > 0 {
                focus.row = row - 1;
            }
        }
        NavAction::MoveDown => {
            if row + 1 < rows {
                focus.row = row + 1;
            }
        }
        NavAction::MoveLeft => {
            if col > 0 {
                focus.col = col - 1;
            } else {
                focus_pane_cycled(state, false);
            }
        }
        NavAction::MoveRight => {
            if col + 1 < cols {
                focus.col = col + 1;
            } else {
                focus_pane_cycled(state, true);
            }
        }
        _ => {}
    }
}

/// The option under the focus cursor in the current pane.
pub(crate) fn focused_option(state: &ProtonupGui) -> Option<Focusable> {
    let (row, col) = (state.focus.row, state.focus.col);
    pane_grid(state, state.focus.pane)
        .into_iter()
        .nth(row)
        .and_then(|row| row.into_iter().nth(col))
}

/// The scrollable that currently holds the focus cursor, if any.
///
/// Follows the focus cursor: the sidebar cursor scrolls the sidebar, the main
/// cursor scrolls the main list, and the action bar has no scrollable.
pub(crate) fn scroll_target_id(state: &ProtonupGui) -> Option<Id> {
    match state.focus.pane {
        Pane::Sidebar => Some(scroll_id::sidebar()),
        Pane::Main => Some(scroll_id::main()),
        Pane::Actions => None,
    }
}

/// A task that snaps the focused scrollable so the focused option is visible.
///
/// Uses a relative (percentage) offset derived from the focus cursor's
/// position within its pane grid, so it works without knowing the exact pixel
/// geometry of any option. Returns `None` when there is nothing to scroll.
pub(crate) fn reveal_focused_scroll(state: &ProtonupGui) -> Option<Task<Message>> {
    let grid = pane_grid(state, state.focus.pane);
    let rows = grid.len();
    if rows == 0 {
        return None;
    }

    let row = state.focus.row.min(rows - 1);
    let cols = grid[row].len().max(1);
    let col = state.focus.col.min(cols - 1);

    // Map the cursor's grid position to a scroll percentage (0.0 = start,
    // 1.0 = end) so the focused option is brought into view.
    let y = if rows > 1 {
        row as f32 / (rows - 1) as f32
    } else {
        0.0
    };
    let x = if cols > 1 {
        col as f32 / (cols - 1) as f32
    } else {
        0.0
    };

    let id = scroll_target_id(state)?;

    Some(iced::widget::operation::snap_to(
        id,
        iced::widget::operation::RelativeOffset { x, y },
    ))
}
