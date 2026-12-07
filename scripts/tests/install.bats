#!/usr/bin/env bats

# Tests for scripts/install.sh.
#
# These tests never touch the network: a fake `curl` is placed on PATH that
# serves `file://` URLs from a local fixture tree, and PROTONUP_RELEASES_BASE /
# PROTONUP_RAW_BASE point the installer at that tree.

INSTALLER="$(cd "$(dirname "$BATS_TEST_FILENAME")/.." && pwd)/install.sh"

setup() {
  TEST_ROOT="$(mktemp -d)"
  FIXTURE="$TEST_ROOT/fixture"
  BIN_DIR="$TEST_ROOT/bin"
  FAKEBIN="$TEST_ROOT/fakebin"

  mkdir -p "$FIXTURE" "$BIN_DIR" "$TEST_ROOT/home" "$FAKEBIN"

  # Fake curl: copies file:// URLs to the -o destination.
  cat > "$FAKEBIN/curl" <<'EOF'
#!/usr/bin/env bash
out=""
url=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    --connect-timeout) shift 2 ;;
    -*) shift ;;
    *) url="$1"; shift ;;
  esac
done
src="${url#file://}"
src="${src%%\?*}"
if [ -z "$out" ]; then
  echo "fake-curl: missing -o destination" >&2
  exit 2
fi
if [ ! -f "$src" ]; then
  echo "fake-curl: no such file: $src" >&2
  exit 37
fi
cp "$src" "$out"
EOF
  chmod +x "$FAKEBIN/curl"

  # Fake steam: records its arguments, one per line. If a prepared
  # shortcuts.vdf exists, "adds" the shortcut by installing it like Steam would.
  cat > "$FAKEBIN/steam" <<EOF
#!/usr/bin/env bash
printf '%s\n' "\$@" > "$TEST_ROOT/steam-args"
if [ -f "$TEST_ROOT/steam-writes.vdf" ]; then
  mkdir -p "\$HOME/.local/share/Steam/userdata/123/config"
  cp "$TEST_ROOT/steam-writes.vdf" "\$HOME/.local/share/Steam/userdata/123/config/shortcuts.vdf"
fi
EOF
  chmod +x "$FAKEBIN/steam"

  # Fake pgrep: Steam is "running" when $TEST_ROOT/steam-running exists.
  cat > "$FAKEBIN/pgrep" <<EOF
#!/usr/bin/env bash
[ -e "$TEST_ROOT/steam-running" ]
EOF
  chmod +x "$FAKEBIN/pgrep"

  export PATH="$FAKEBIN:$PATH"
  export HOME="$TEST_ROOT/home"
  export PROTONUP_RELEASES_BASE="file://$FIXTURE"
  export PROTONUP_RAW_BASE="file://$FIXTURE"
  export PROTONUP_API_BASE="file://$FIXTURE/api"
  export PROTONUP_STEAM_SENTINEL="$TEST_ROOT/addnonsteamgamefile"
  # Do not wait for Steam to write shortcuts.vdf unless a test asks for it.
  export PROTONUP_STEAM_WAIT=0

  make_fixture
}

PRE_TAG="pre-release-1.0.0-rc4-2026-11-05"

# Write a releases API response listing the given tags, newest first.
write_releases_json() {
  local tag first=1
  mkdir -p "$FIXTURE/api/repos/auyer/protonup-rs"
  {
    printf '[\n'
    for tag in "$@"; do
      [ "$first" = 1 ] || printf ',\n'
      first=0
      printf '  {\n    "tag_name": "%s",\n    "prerelease": true\n  }' "$tag"
    done
    printf '\n]\n'
  } > "$FIXTURE/api/repos/auyer/protonup-rs/releases"
}

# Wait up to ~5s for the (possibly backgrounded) fake steam to record its args.
wait_for_steam() {
  local i
  for i in $(seq 1 50); do
    [ -s "$TEST_ROOT/steam-args" ] && return 0
    sleep 0.1
  done
  return 1
}

teardown() {
  rm -rf "$TEST_ROOT"
}

# Release layout:
#   latest, v1.0.0, $PRE_TAG, pre-release-0.9.0-2026-01-01 -> CLI and GUI
#   v0.16.0                                                 -> CLI only
# Each binary prints "<name> <release>" so tests can tell releases apart.
make_fixture() {
  local arch bin rel
  for rel in latest v1.0.0 "$PRE_TAG" pre-release-0.9.0-2026-01-01 v0.16.0; do
    local dir="$FIXTURE/releases/download/$rel"
    [ "$rel" = "latest" ] && dir="$FIXTURE/releases/latest/download"
    mkdir -p "$dir"
    for bin in protonup-rs protonup-rsui; do
      [ "$rel" = "v0.16.0" ] && [ "$bin" = "protonup-rsui" ] && continue
      for arch in amd64 arm64; do
        (
          cd "$TEST_ROOT" &&
            printf '#!/bin/sh\necho %s %s\n' "$bin" "$rel" > "$bin" &&
            chmod +x "$bin" &&
            tar -czf "$dir/${bin}-linux-${arch}.tar.gz" "$bin"
        )
      done
    done
  done

  for rel in main "$PRE_TAG" pre-release-0.9.0-2026-01-01 v1.0.0; do
    make_raw_fixture "$rel"
  done

  write_releases_json v0.16.0 "$PRE_TAG" pre-release-0.9.0-2026-01-01
}

make_raw_fixture() {
  local ref="$1"
  mkdir -p "$FIXTURE/$ref/protonup-rsui/assets"
  cat > "$FIXTURE/$ref/protonup-rsui/protonup-rsui.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=ProtonUp-RS
Exec=protonup-rsui
TryExec=protonup-rsui
Icon=protonup-rsui
Terminal=false
Categories=Utility;
EOF
  printf '256x256\n' > "$FIXTURE/$ref/protonup-rsui/assets/protonup-rs-logo_256.png"
  printf '512x512\n' > "$FIXTURE/$ref/protonup-rsui/assets/protonup-rs-logo_512.png"
  printf 'full\n'      > "$FIXTURE/$ref/protonup-rsui/assets/protonup-rs-logo.png"
  mkdir -p "$FIXTURE/$ref/protonup-rsui/assets/steam"
  local art
  for art in portrait wide hero logo; do
    printf '%s\n' "$art" > "$FIXTURE/$ref/protonup-rsui/assets/steam/$art.png"
  done
}

# Write a binary shortcuts.vdf to $1 with an unrelated entry (appid bytes
# 01 02 03 04) followed by one whose Exe is $2 (appid bytes 78 56 34 b2,
# i.e. 0xb2345678 = 2989774456).
make_vdf() {
  local out="$1" exe="$2"
  mkdir -p "$(dirname "$out")"
  {
    printf '\x00shortcuts\x00'
    printf '\x000\x00\x02appid\x00\x01\x02\x03\x04'
    printf '\x01AppName\x00Other\x00\x01Exe\x00"/usr/bin/other"\x00\x08'
    printf '\x001\x00\x02appid\x00\x78\x56\x34\xb2'
    printf '\x01AppName\x00ProtonUp-RS\x00\x01Exe\x00"%s"\x00\x08' "$exe"
    printf '\x08\x08'
  } > "$out"
}

@test "prints help and exits 0" {
  run bash "$INSTALLER" --help
  [ "$status" -eq 0 ]
  [[ "$output" == *"--cli"* ]]
  [[ "$output" == *"--gui"* ]]
  [[ "$output" == *"--uninstall"* ]]
}

@test "rejects unknown options" {
  run bash "$INSTALLER" --bogus
  [ "$status" -ne 0 ]
}

@test "installs both apps by default" {
  run bash "$INSTALLER" --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  [ -x "$BIN_DIR/protonup-rs" ]
  [ -x "$BIN_DIR/protonup-rsui" ]
  [ -f "$HOME/.local/share/applications/protonup-rsui.desktop" ]
  [ -f "$HOME/.local/share/icons/hicolor/256x256/apps/protonup-rsui.png" ]
  [ -f "$HOME/.local/share/icons/hicolor/512x512/apps/protonup-rsui.png" ]
  [ -f "$HOME/.local/share/pixmaps/protonup-rsui.png" ]
}

@test "--cli installs only the CLI" {
  run bash "$INSTALLER" --cli --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  [ -x "$BIN_DIR/protonup-rs" ]
  [ ! -e "$BIN_DIR/protonup-rsui" ]
  [ ! -e "$HOME/.local/share/applications/protonup-rsui.desktop" ]
}

@test "--gui installs only the GUI plus desktop entry and icons" {
  run bash "$INSTALLER" --gui --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  [ ! -e "$BIN_DIR/protonup-rs" ]
  [ -x "$BIN_DIR/protonup-rsui" ]
  [ -f "$HOME/.local/share/applications/protonup-rsui.desktop" ]
  [ -f "$HOME/.local/share/icons/hicolor/256x256/apps/protonup-rsui.png" ]
}

@test "--no-desktop skips the desktop entry and icons" {
  run bash "$INSTALLER" --gui --no-desktop --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  [ -x "$BIN_DIR/protonup-rsui" ]
  [ ! -e "$HOME/.local/share/applications/protonup-rsui.desktop" ]
  [ ! -e "$HOME/.local/share/icons/hicolor/256x256/apps/protonup-rsui.png" ]
}

@test "rewrites Exec and TryExec to the installed binary path" {
  run bash "$INSTALLER" --gui --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  local desktop="$HOME/.local/share/applications/protonup-rsui.desktop"
  grep -q "^Exec=$BIN_DIR/protonup-rsui$" "$desktop"
  grep -q "^TryExec=$BIN_DIR/protonup-rsui$" "$desktop"
}

@test "installs a specific version" {
  run bash "$INSTALLER" --version v1.0.0 --cli --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  [ -x "$BIN_DIR/protonup-rs" ]
  [ ! -e "$BIN_DIR/protonup-rsui" ]
}

@test "--uninstall --cli removes only the CLI" {
  run bash "$INSTALLER" --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  run bash "$INSTALLER" --uninstall --cli --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  [ ! -e "$BIN_DIR/protonup-rs" ]
  [ -x "$BIN_DIR/protonup-rsui" ]
  [ -f "$HOME/.local/share/applications/protonup-rsui.desktop" ]
}

@test "--uninstall --gui removes the GUI and its desktop entry" {
  run bash "$INSTALLER" --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  run bash "$INSTALLER" --uninstall --gui --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  [ -x "$BIN_DIR/protonup-rs" ]
  [ ! -e "$BIN_DIR/protonup-rsui" ]
  [ ! -e "$HOME/.local/share/applications/protonup-rsui.desktop" ]
}

@test "--uninstall removes both by default" {
  run bash "$INSTALLER" --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  run bash "$INSTALLER" --uninstall --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  [ ! -e "$BIN_DIR/protonup-rs" ]
  [ ! -e "$BIN_DIR/protonup-rsui" ]
  [ ! -e "$HOME/.local/share/applications/protonup-rsui.desktop" ]
}

# --- version / pre-release resolution ---------------------------------------

@test "--version without 'v' resolves to the stable tag" {
  run bash "$INSTALLER" --version 1.0.0 --cli --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [ "$("$BIN_DIR/protonup-rs")" = "protonup-rs v1.0.0" ]
}

@test "--version accepts a bare pre-release version" {
  run bash "$INSTALLER" --version 1.0.0-rc4-2026-11-05 --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [ "$("$BIN_DIR/protonup-rs")" = "protonup-rs $PRE_TAG" ]
  [ "$("$BIN_DIR/protonup-rsui")" = "protonup-rsui $PRE_TAG" ]
  [ -f "$HOME/.local/share/applications/protonup-rsui.desktop" ]
}

@test "--version accepts a full pre-release tag" {
  run bash "$INSTALLER" --version "$PRE_TAG" --gui --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [ "$("$BIN_DIR/protonup-rsui")" = "protonup-rsui $PRE_TAG" ]
}

@test "--pre-release installs the newest pre-release from the API" {
  run bash "$INSTALLER" --pre-release --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [[ "$output" == *"Newest pre-release: $PRE_TAG"* ]]
  [ "$("$BIN_DIR/protonup-rs")" = "protonup-rs $PRE_TAG" ]
  [ "$("$BIN_DIR/protonup-rsui")" = "protonup-rsui $PRE_TAG" ]
}

@test "--pre-release fails when no pre-release is published" {
  write_releases_json v0.16.0 v0.15.1
  run bash "$INSTALLER" --pre-release --prefix "$BIN_DIR"
  [ "$status" -ne 0 ]
  [[ "$output" == *"no published pre-release"* ]]
  [ ! -e "$BIN_DIR/protonup-rs" ]
}

@test "--pre-release and --version are mutually exclusive" {
  run bash "$INSTALLER" --pre-release --version v1.0.0 --prefix "$BIN_DIR"
  [ "$status" -ne 0 ]
  [[ "$output" == *"cannot be used together"* ]]
}

@test "--version without a value fails" {
  run bash "$INSTALLER" --version
  [ "$status" -ne 0 ]
  [[ "$output" == *"requires a value"* ]]
}

# --- missing assets ----------------------------------------------------------

@test "fails with 'GUI not found' and installs nothing when the release has no GUI" {
  run bash "$INSTALLER" --version v0.16.0 --prefix "$BIN_DIR"
  [ "$status" -ne 0 ]
  [[ "$output" == *"GUI not found in release 'v0.16.0'"* ]]
  [ ! -e "$BIN_DIR/protonup-rs" ]
  [ ! -e "$BIN_DIR/protonup-rsui" ]
}

@test "--cli still works for a release without the GUI" {
  run bash "$INSTALLER" --version v0.16.0 --cli --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [ "$("$BIN_DIR/protonup-rs")" = "protonup-rs v0.16.0" ]
}

# --- Steam -------------------------------------------------------------------

@test "--add-to-steam sends the encoded desktop file URL to a running Steam" {
  export HOME="$TEST_ROOT/home dir"
  mkdir -p "$HOME"
  touch "$TEST_ROOT/steam-running"

  run bash "$INSTALLER" --gui --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [[ "$output" == *"Added ProtonUp-RS to Steam."* ]]

  local encoded="${HOME// /%20}/.local/share/applications/protonup-rsui.desktop"
  encoded="${encoded//\//%2F}"
  [ "$(cat "$TEST_ROOT/steam-args")" = "steam://addnonsteamgame/$encoded" ]
  [ -f "$PROTONUP_STEAM_SENTINEL" ]
}

@test "--add-to-steam points the desktop Icon at the installed logo" {
  touch "$TEST_ROOT/steam-running"
  run bash "$INSTALLER" --gui --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]

  grep -q "^Icon=$HOME/.local/share/icons/hicolor/256x256/apps/protonup-rsui.png$" \
    "$HOME/.local/share/applications/protonup-rsui.desktop"
}

@test "without --add-to-steam the desktop Icon stays a theme name" {
  run bash "$INSTALLER" --gui --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  grep -q "^Icon=protonup-rsui$" "$HOME/.local/share/applications/protonup-rsui.desktop"
  [ ! -e "$TEST_ROOT/steam-args" ]
}

@test "--add-to-steam starts Steam detached when it is not running" {
  run bash "$INSTALLER" --gui --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [[ "$output" == *"Steam is starting"* ]]
  [[ "$output" == *"Add a Non-Steam Game"* ]]

  wait_for_steam
  [[ "$(cat "$TEST_ROOT/steam-args")" == steam://addnonsteamgame/* ]]
}

@test "--add-to-steam skips when the shortcut already exists" {
  touch "$TEST_ROOT/steam-running"
  mkdir -p "$HOME/.local/share/Steam/userdata/123/config"
  printf '\0shortcuts\0\1exe\0"%s"\0' "$BIN_DIR/protonup-rsui" \
    > "$HOME/.local/share/Steam/userdata/123/config/shortcuts.vdf"

  run bash "$INSTALLER" --gui --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [[ "$output" == *"already in Steam"* ]]
  [ ! -e "$TEST_ROOT/steam-args" ]
}

@test "--add-to-steam warns and still succeeds when Steam is not installed" {
  export PROTONUP_STEAM_BIN="no-such-steam"
  run bash "$INSTALLER" --gui --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [ -x "$BIN_DIR/protonup-rsui" ]
  [[ "$output" == *"was not found in PATH"* ]]
  [[ "$output" == *"steam://addnonsteamgame/"* ]]
}

@test "--add-to-steam cannot be combined with --cli alone" {
  run bash "$INSTALLER" --cli --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -ne 0 ]
  [[ "$output" == *"needs the GUI"* ]]
}

@test "--add-to-steam cannot be combined with --no-desktop" {
  run bash "$INSTALLER" --add-to-steam --no-desktop --prefix "$BIN_DIR"
  [ "$status" -ne 0 ]
  [[ "$output" == *"--no-desktop"* ]]
}

@test "--uninstall --gui reminds about the Steam shortcut" {
  run bash "$INSTALLER" --uninstall --gui --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [[ "$output" == *"remove it from your Steam library"* ]]
}

@test "fails clearly and installs nothing when the desktop entry is missing" {
  rm "$FIXTURE/$PRE_TAG/protonup-rsui/protonup-rsui.desktop"
  run bash "$INSTALLER" --version "$PRE_TAG" --prefix "$BIN_DIR"
  [ "$status" -ne 0 ]
  [[ "$output" == *"desktop entry/icons not found at '$PRE_TAG'"* ]]
  [ ! -e "$BIN_DIR/protonup-rs" ]
}

# --- Steam artwork -----------------------------------------------------------

GRID_USER_DIR() { printf '%s' "$HOME/.local/share/Steam/userdata/123/config/grid"; }

assert_artwork_installed() {
  local grid
  grid="$(GRID_USER_DIR)"
  [ "$(cat "$grid/2989774456p.png")" = "portrait" ]
  [ "$(cat "$grid/2989774456.png")" = "wide" ]
  [ "$(cat "$grid/2989774456_hero.png")" = "hero" ]
  [ "$(cat "$grid/2989774456_logo.png")" = "logo" ]
  # The unrelated shortcut gets nothing.
  [ ! -e "$grid/67305985p.png" ]
}

@test "--add-to-steam installs artwork named after the new shortcut's app ID" {
  touch "$TEST_ROOT/steam-running"
  make_vdf "$TEST_ROOT/steam-writes.vdf" "$BIN_DIR/protonup-rsui"

  run bash "$INSTALLER" --gui --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [[ "$output" == *"app ID 2989774456"* ]]
  [[ "$output" == *"may need a restart"* ]]
  assert_artwork_installed
}

@test "--add-to-steam waits for Steam to write shortcuts.vdf" {
  export PROTONUP_STEAM_WAIT=5
  make_vdf "$TEST_ROOT/steam-writes.vdf" "$BIN_DIR/protonup-rsui"
  # Steam not running: the fake steam is started detached, like a cold start.
  run bash "$INSTALLER" --gui --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  assert_artwork_installed
}

@test "--add-to-steam installs artwork when the shortcut already exists" {
  touch "$TEST_ROOT/steam-running"
  make_vdf "$HOME/.local/share/Steam/userdata/123/config/shortcuts.vdf" "$BIN_DIR/protonup-rsui"

  run bash "$INSTALLER" --gui --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [[ "$output" == *"already in Steam"* ]]
  [ ! -e "$TEST_ROOT/steam-args" ]
  assert_artwork_installed
}

@test "--add-to-steam matches a shortcut created from the desktop file path" {
  touch "$TEST_ROOT/steam-running"
  make_vdf "$HOME/.local/share/Steam/userdata/123/config/shortcuts.vdf" \
    "$HOME/.local/share/applications/protonup-rsui.desktop"

  run bash "$INSTALLER" --gui --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  assert_artwork_installed
}

@test "--add-to-steam reports when the shortcut never shows up" {
  touch "$TEST_ROOT/steam-running"
  export PROTONUP_STEAM_WAIT=1
  run bash "$INSTALLER" --gui --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [[ "$output" == *"artwork not applied yet"* ]]
  [[ "$output" == *"Re-run this installer"* ]]
  [ ! -d "$(GRID_USER_DIR)" ]
}

@test "--add-to-steam warns and continues when the release has no artwork" {
  rm -r "$FIXTURE/main/protonup-rsui/assets/steam"
  touch "$TEST_ROOT/steam-running"
  make_vdf "$TEST_ROOT/steam-writes.vdf" "$BIN_DIR/protonup-rsui"

  run bash "$INSTALLER" --gui --add-to-steam --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [[ "$output" == *"Steam artwork not found"* ]]
  [[ "$output" == *"Added ProtonUp-RS to Steam."* ]]
  [ ! -d "$(GRID_USER_DIR)" ]
}

@test "artwork is not downloaded without --add-to-steam" {
  rm -r "$FIXTURE/main/protonup-rsui/assets/steam"
  run bash "$INSTALLER" --gui --prefix "$BIN_DIR"
  [ "$status" -eq 0 ]
  [[ "$output" != *"artwork"* ]]
}
