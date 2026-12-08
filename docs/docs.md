# Protonup-rs/libprotonup Documentation

## High Level Architectural Overview

![svg drawing, made in excalidraw](./high-level-architectural-drawing.excalidraw.svg)

## Overview

ProtonUp-rs is a tool for managing compatibility tools (like GEProton, and Luxtorpeda) for apps like Steam and Lutris. It handles downloading, verifying, and installing tools from GitHub repositories.

---

## Usage Modes

### Interactive TUI Mode

Run without arguments to start the interactive text-based user interface:

```bash
protonup-rs
```

### CLI Mode (Non-Interactive)

Use CLI arguments for automation or scripting. When any of `--tool`, `--version`, or `--for` is provided, the TUI is bypassed:

```bash
# Install latest GEProton for Steam (auto-detected)
protonup-rs --tool GEProton

# Install specific version for Lutris
protonup-rs --tool GEProton --version 8.26 --for lutris

# Install to custom path
protonup-rs --tool GEProton --version latest --for ~/.local/steam

# Force overwrite existing installation
protonup-rs --tool GEProton --for steam --force
```

#### CLI Arguments

| Argument | Description |
|----------|-------------|
| `--tool <TOOL>` | Compatibility tool name (e.g., `GEProton`, `Luxtorpeda`) |
| `--version <VERSION>` | Version to install. Use `latest` for the latest version |
| `--for <TARGET>` | Installation target: `steam`, `lutris`, or a custom path |
| `--force` | Overwrite existing installations |
| `--quick-download` | Auto-detect apps and install default tools |

**`--for` argument behavior:**

- `steam` / `Steam` (case-insensitive) - Install to Steam (Native or Flatpak)
- `lutris` / `Lutris` (case-insensitive) - Install to Lutris (Native or Flatpak)
- `<path>` - Any other value is treated as a custom installation path (relative or absolute)
- Omitted - Auto-detects based on the tool's `compatible_applications` and what's installed

**Auto-detection logic:**

1. When `--tool` is specified, the tool's `compatible_applications` list is checked
2. Compatible apps are checked in order (Steam first, then Lutris, based on the tool's configuration)
3. First installed compatible app is selected
4. If no compatible apps are found, an error is shown

---

## Core Components

### 1. Applications (`apps` Module)

#### `App` Enum

Represents supported applications:

```rust
pub enum App {
    Steam,
    Lutris,
    Custom(String)  // User-provided path
}
```

- **Key Methods**:
  - `default_compatibility_tool()`: Returns default tool (e.g., GEProton for Steam)
  - `detect_installation_method()`: Checks for Native/Flatpak installations
  - `subfolder_for_tool()`: Gets tool-specific subfolder (e.g., "runners/wine" for Lutris Wine tools)

#### `AppInstallations` Enum

Tracks installation variants:

```rust
pub enum AppInstallations {
    Steam, SteamFlatpak,
    Lutris, LutrisFlatpak,
    Custom(String)
}
```

- **Key Methods**:
  - `installation_dir()`: Builds full path for tool installation
  - `list_installed_versions()`: Lists installed tool versions
  - `app_base_dir()`: Returns root directory (e.g., `~/.steam/steam`)

Adding support to new tools should be a simple process.
If it has a default installation folder, the existing methods should work to detect it.

#### Detecting a running Steam client

```rust
pub fn detect_steam_running() -> bool
```

Scans `/proc/<pid>/comm` for a process named exactly `steam`. Native and Flatpak
Steam are both detected, since sandboxed processes are visible in the host's
`/proc`. Helpers such as `steamwebhelper` are not matched, and any read error
counts as "not running".

Steam often needs a restart to pick up new compatibility tools, so both front ends
show `constants::STEAM_RESTART_WARNING` after installing into Steam:

- **GUI**: a small muted note on the download progress and completion screens of
  "Download for Steam" and of Quick Update when Steam is detected. If Steam was
  running when the download started, the note is larger, bold, and blinks red.
  Steam is checked once per download.
- **CLI**: printed to stderr after a successful install into Steam, only when Steam
  is running. Bold red on a terminal; plain when stderr is not a terminal or
  `NO_COLOR` is set.

---

### 2. Compatibility Tools (`sources` Module)

#### `CompatTool` Struct

Defines compatibility tool sources:

```rust
pub struct CompatTool {
    pub name: String,               // e.g., "GEProton"
    pub forge: Forge,               // Source (GitHub)
    pub repository_account: String, // "GloriousEggroll"
    pub repository_name: String,    // "proton-ge-custom"
    pub tool_type: ToolType,        // WineBased/Runtime
    // ... other fields
}
```

- **Key Methods**:
  - `installation_name()`: Processes version strings (e.g., "v1.5" → "dxvk-1.5")
  - `filter_asset()`: Matches release assets against the tool's `AssetFilter`

**Preconfigured Tools**:

- GEProton, Luxtorpeda, Boxtron, DXVK, etc.

### Asset filters

Each tool may define a `release_asset_filter` that selects the archive to
install. Filters match the *stable* part of an asset name only; the version
segment is treated as opaque, so a tool may renumber its releases without
breaking installs. Archive extensions (`tar.gz`, `tar.xz`, `tar.zst`, ...) are
**not** part of a filter — they are validated separately by
`files::check_supported_extension`.

```rust
pub enum AssetFilter {
    /// Asset name starts with this literal.
    Prefix(String),
    /// Asset name starts with any of these literals (tools that renamed over time).
    Prefixes(Vec<String>),
    /// Asset name starts with the prefix and ends with the suffix.
    PrefixSuffix(String, String),
}
```

When no filter is defined every asset is accepted by `filter_asset`; the
extension check still applies downstream.

Adding new tools should be a simple process. All data related to them are stored in the [sources.ron](libprotonup/src/sources.ron) file.
Functionality like templating is optional, and not necessary for all tools.

---

### 3. Release Handling (`downloads` Module)

#### `Release` Struct

```rust
pub struct Release {
    pub tag_name: String,  // Version tag
    pub assets: Vec<Asset> // Downloadable files
}
```

- `get_download_info()`: Creates `Download` object with URLs and hashes

#### `Download` Struct

```rust
pub struct Download {
    pub file_name: String,
    pub download_url: String,
    pub hash_sum: Option<HashSums>, // SHA256/512
    // ... other fields
}
```

**Key Functions**:

- `list_releases()`: Fetches GitHub releases
- `download_to_async_write()`: Downloads with progress tracking

---

### 4. File Operations (`files` Module)

**Key Features**:

- **Decompression**: Supports `.tar.gz`, `.tar.xz`, `.tar.zst`
- **Directory Management**:

  ```rust
  async fn list_folders_in_path(path: &PathBuf) -> Result<Vec<String>>
  async fn remove_dir_all(path: &PathBuf) -> Result<()>
  ```

- **Installation**:

  ```rust
  async fn unpack_file(reader: impl AsyncRead, install_path: &Path)
  ```

---

### 5. Security (`hashing` Module)

**Hash Verification**:

```rust
pub async fn hash_check_file(
    file_name: &str,
    file: &mut impl AsyncRead,
    git_hash: HashSums
) -> Result<bool>
```

- Supports SHA-256 and SHA-512
- Automatically verifies against checksum files from GitHub

---

## Utilities

### Path Expansion

```rust
utils::expand_tilde("~/.steam") // => "/home/user/.steam"
```

### Constants

```rust
pub const DEFAULT_STEAM_TOOL: &str = "GEProton";
pub const DEFAULT_LUTRIS_TOOL: &str = "GEProton";
pub const USER_AGENT: &str = "protoup-rs/vX.Y.Z";
```

---

## Workflow Example

1. **Detect Installed Apps**:

   ```rust
   let installed = list_installed_apps().await;
   // e.g., [AppInstallations::Steam]
   ```

2. **Fetch Releases**:

   ```rust
   let releases = list_releases(&compat_tool).await?;
   ```

3. **Download & Verify**:

   ```rust
   download_to_async_write(&url, &mut file).await?;
   hash_check_file(file_name, &mut file, expected_hash).await?;
   ```

4. **Install**:

   ```rust
   unpack_file(reader, install_path).await?;
   ```

### End-to-end CLI test

The `cargo_test` job of the `e2e` workflow installs a real tool with the CLI on
x64 and arm64 runners. It targets a local `./download` folder through `--for`, so
the runner's own Steam/Lutris is never involved:

```bash
cargo build --release

# Latest GEProton tag, stripped to its bare version (GE-Proton11-12 -> 11-12).
# The CLI matches that against the release tags with `match_version`.
# (scripts/check_latest_release.sh needs curl and jq.)
VERSION=$(bash ./scripts/check_latest_release.sh)

mkdir ./download
./target/release/protonup-rs --tool GEProton --force --for ./download --version "$VERSION"

# The install folder is named after the release tag, not the --version argument.
ls download/    # download/GE-Proton11-12
```

A second step checks the "already installed" short-circuit. Metadata requests are
allowed while every archive download is routed to a dead proxy, so a regression
fails the job instead of silently re-downloading:

```bash
HTTPS_PROXY=http://127.0.0.1:9 NO_PROXY=api.github.com \
  ./target/release/protonup-rs --tool GEProton --for ./download --version "$VERSION"
# prints "<tag> already installed at ..., skipping." and no "Installed <tag>"
```

Both steps call the GitHub API, so they need network access; the archive itself is
a few hundred MB and is only fetched by the first step.

### End-to-end GUI test

`scripts/gui_e2e_interactive.sh` runs the real GUI window, starts a Quick Update with
synthetic X11 key events (`xdotool`) and waits for the window title to report the
finished download. It uses a throwaway `HOME`, so your own Steam/Lutris installs are
never touched, and it starts its own `Xvfb` when no display is available.

```bash
cargo build --release -p protonup-rsui
bash scripts/gui_e2e_interactive.sh ./target/release/protonup-rsui
```

On Debian/Ubuntu the requirements are:

```bash
sudo apt-get install xvfb xdotool libxcursor1 libxi6 libxkbcommon-x11-0 libxcb-xkb1 libxfixes3
```

The script checks for these up front and prints the exact `apt-get` line for whatever
is missing. Since it downloads a real GEProton release, expect a few hundred MB;
`WAIT_SECONDS`, `E2E_HOME` and `E2E_KEEP` are documented at the top of the script.

If your desktop environment cannot deliver synthetic key events (or you would rather
not install the X11 stack), run the same test inside a container built from
`.devcontainer/Containerfile`:

```bash
bash scripts/gui_e2e_container.sh           # podman or docker, auto-detected
bash scripts/gui_e2e_container.sh --rebuild # rebuild the image first
```

The container mounts the repository read-only and keeps build artifacts and the cargo
cache in named volumes, so your working tree is untouched and the second run is fast.

---

## Install script (`scripts/install.sh`)

### Choosing a release

- Default: `releases/latest`, which only covers stable releases.
- `--pre-release`: asks `GET https://api.github.com/repos/auyer/protonup-rs/releases`
  and takes the first `tag_name` starting with `pre-release-` (the API lists
  newest first). Draft releases are not visible to this unauthenticated call.
- `--version` takes a tag in any of these forms:

| Input                              | Tag                                |
|------------------------------------|------------------------------------|
| `v0.16.0`, `0.16.0`                | `v0.16.0`                          |
| `pre-release-1.0.0-rc4-2026-11-05` | `pre-release-1.0.0-rc4-2026-11-05` |
| `1.0.0-rc4-2026-11-05` (ends in a date) | `pre-release-1.0.0-rc4-2026-11-05` |

All archives, the desktop entry and the icons are downloaded before anything is
installed. If the release has no archive for a requested app, the script exits
with `GUI not found in release '<tag>'` (or `CLI ...`) and leaves the system
untouched. The desktop entry and icons are read from raw GitHub at the same tag
(`main` for `latest`).

### Adding the GUI to Steam (`--add-to-steam`)

The approach comes from
[GloriousEggroll/steam-add-nonsteam-game](https://github.com/GloriousEggroll/steam-add-nonsteam-game).
No code was copied from it; `install.sh` has its own short bash version:

1. Create the sentinel file `/tmp/addnonsteamgamefile`. Steam only accepts the
   request while it exists.
2. Run `steam steam://addnonsteamgame/<percent-encoded path to protonup-rsui.desktop>`.
   Steam reads the name and icon from the desktop file and writes `shortcuts.vdf`
   itself, so no restart is needed. With this flag, the desktop file's `Icon=` is
   set to the absolute path of the installed 256px logo, so Steam does not have
   to resolve a theme icon name.
3. If Steam is not running (`pgrep -x steam`), the command is started detached,
   because it would otherwise become the Steam process and block the installer.

The step is skipped if any `userdata/*/config/shortcuts.vdf` already contains the
GUI binary or desktop file path. Missing Steam, Flatpak-only Steam and running as
root print manual instructions; they do not fail the install.

#### Library artwork

With `--add-to-steam`, the installer also downloads
`protonup-rsui/assets/steam/*.png` from the release tag and copies them into
`userdata/<user>/config/grid/`, named after the shortcut's app ID:

| Source file    | Grid file          | Size      | Steam slot                          |
|----------------|--------------------|-----------|-------------------------------------|
| `portrait.png` | `<appid>p.png`     | 600×900   | Library grid capsule                |
| `wide.png`     | `<appid>.png`      | 920×430   | Horizontal capsule ("Recent games") |
| `hero.png`     | `<appid>_hero.png` | 3840×1240 | Banner on the game page (no text)   |
| `logo.png`     | `<appid>_logo.png` | 905×675   | Transparent, drawn over the hero    |

Steam assigns the app ID when it adds the shortcut, so the installer reads it
from the binary `shortcuts.vdf` (no VDF parser needed):

1. Find the byte offset of the GUI binary or desktop file path (`grep -obUaF`).
2. Find the offsets of every `\x02appid` field. Steam writes `appid` first in
   each entry, so the last one before the path belongs to the same entry.
3. Read the 4 bytes after `\x02appid\x00` with `od` and combine them as a
   little-endian unsigned 32-bit number.

Steam writes `shortcuts.vdf` right after it adds the shortcut, so the installer
polls for the entry: up to 30 s when Steam is running, 120 s when it had to start
Steam (`PROTONUP_STEAM_WAIT` overrides both). If the entry does not show up, it
prints how to re-run; re-running with `--add-to-steam` on an existing shortcut
only installs the artwork. Releases without artwork print a warning and keep the
icon-only shortcut. Steam may need a restart to show new artwork.

For tests, `PROTONUP_API_BASE`, `PROTONUP_STEAM_BIN`, `PROTONUP_STEAM_SENTINEL`
and `PROTONUP_STEAM_WAIT` override the API URL, the Steam launcher, the sentinel
path and the wait time (see `scripts/tests/install.bats`).

### Generating the Steam artwork (`scripts/generate_steam_artwork.sh`)

The images above are committed; regenerate them when the logo changes:

```bash
bash scripts/generate_steam_artwork.sh            # writes protonup-rsui/assets/steam/
bash scripts/generate_steam_artwork.sh --help     # --font, --weight, --out, --print-font
```

Each image is `protonup-rsui/assets/protonup-rs-logo.png` padded on Steam's dark
blue (`#1b2838`), with "ProtonUp-RS" below it in light text (`#c7d5e0`). The hero
has only a large faded logo, because Steam draws `logo.png` over it.
Output is lossless 8-bit PNG (zlib level 9, adaptive filtering) with no
metadata or timestamps, so re-running with the same font gives identical files.

The text uses [Kibernetyk Mono](https://github.com/PavloKilko/KibernetykMono)
(SIL Open Font License 1.1), Bold by default. The script looks for it in this order:

1. `--font PATH`.
2. A system install, through `fc-list` (matched by family name and weight).
3. A previous download in `${XDG_CACHE_HOME:-~/.cache}/protonup-rs/fonts/<tag>/`.
4. The latest GitHub release: the zip is found through the releases API,
   downloaded, and extracted into the cache. The script prints its URL and SHA-256.

The font itself is not committed. If it ever is, `OFL.txt` must be committed
with it.

Dependencies (Debian/Ubuntu):

```bash
sudo apt-get install imagemagick curl unzip fontconfig
```

ImageMagick 7 (`magick`) is required; Debian ships it from trixie and Ubuntu
from 25.04. `fontconfig` is optional and only used to find a system font. The
tests are in `scripts/tests/generate_steam_artwork.bats`; the rendering tests are
skipped without ImageMagick 7 and the font (`KIBERNETYK_TEST_FONT=/path/to.ttf`).

## GUI (`protonup-rsui`)

### Keyboard and controller navigation

The focus moves between three panes: the sidebar, the main pane and the action
bar. The `?` key and the (△/Y) button open the full keyboard and controller
shortcut lists.

Holding a direction repeats the move:

- **D-pad and left stick**: the first move happens on press. After 400 ms
  (`REPEAT_INITIAL_DELAY`) the move repeats every 100 ms (`REPEAT_INTERVAL`)
  until the button is released or the stick returns to the deadzone. Changing
  direction moves at once and restarts the 400 ms delay. Both constants are in
  `protonup-rsui/src/input.rs`.
- **Keyboard arrows**: repeat at the operating system's key-repeat rate.

Select, Start, the shoulder buttons and triggers, Space and Enter fire once
per press.

### App not detected

"Download for Steam" and "Download for Lutris" first check that the app is
installed (native or Flatpak). When it is not, the main pane shows:

```
Steam not detected. Choose other or use "Custom Location" instead.
Is this a bug? Report in https://github.com/auyer/protonup-rs
```

The URL is the GUI crate's `repository` field. The message clears when another
sidebar option is chosen.

### Debugging GUI pointer and touch input

Set `PROTONUP_DEBUG_INPUT=1` to make the GUI report the mouse, touch and window
events it receives. This helps when taps or clicks do not reach a button, for
example on the Steam Deck under gamescope. When the variable is unset (or `0`)
nothing changes.

With the variable set, the GUI:

- prints one line per event to stderr, prefixed with `[protonup-rsui input]`:
  every mouse and touch event, window open/resize/rescale/focus changes, and the
  scale factor at startup;
- shows a summary in orange in the header bar (the top bar with "Protonup-rs"),
  so it can be read without a terminal:

  ```
  [input debug] window opened size=… | scale factor 1 | cursor Point { x: 110.0, y: 505.0 } | Mouse(ButtonReleased(Left)) [Captured] @ cursor Point { x: 110.0, y: 505.0 }
  ```

  The fields are the window size, the scale factor, the last cursor position the
  GUI received, and the last press/release/touch event together with the cursor
  position at that moment.

Reading an event:

- `[Captured]`: a widget used the event (a button that fired shows this).
- `[Ignored]`: no widget used it. For a mouse press, this means the cursor
  position was not over any button. Compare the `@ cursor` position with where
  you tapped. Gaps between buttons also report `[Ignored]`.
- `Mouse(...)` vs `Touch(...)`: whether the compositor delivered the tap as a
  mouse click or as a touch event. gamescope usually turns taps into mouse
  clicks.

If the header shows a scale factor above 1 together with a window larger than
the screen (for example `scale factor 2.1666667` on the Steam Deck's 1280x800
screen), the pointer cannot reach the lower and right parts of the window.
The GUI corrects this itself: when the window opens larger than its monitor, it
lowers its own scale factor and resizes the window to fit, and logs
`window … does not fit monitor …: ui scale …`. Setting
`WINIT_X11_SCALE_FACTOR=1` in the environment avoids the oversized window
altogether.

**Desktop (or Desktop Mode on the Steam Deck):**

```bash
PROTONUP_DEBUG_INPUT=1 protonup-rsui 2>&1 | tee ~/protonup-input.log
```

**Steam Deck Game Mode:** Game Mode does not show stderr, so send it to a file.
In Steam, open the shortcut's *Properties → Launch Options* and set:

```
PROTONUP_DEBUG_INPUT=1 %command% 2>> ~/protonup-input.log
```

If the file does not appear, use a version that starts its own shell:

```
bash -c 'PROTONUP_DEBUG_INPUT=1 exec "$@" 2>>"$HOME/protonup-input.log"' -- %command%
```

Start the app, reproduce the problem (waiting a second between taps makes the
log easier to read), and take a screenshot of the header with *Steam + R1* if
useful. The log is at `/home/deck/protonup-input.log`; read it from Desktop Mode
or over SSH. Clear the launch options afterwards.
