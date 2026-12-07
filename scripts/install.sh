#!/usr/bin/env bash
set -euo pipefail

REPO="auyer/protonup-rs"
# Base URLs, overridable for testing (e.g. PROTONUP_RELEASES_BASE=file:///tmp/release).
RELEASES_BASE="${PROTONUP_RELEASES_BASE:-https://github.com/${REPO}}"
RAW_BASE="${PROTONUP_RAW_BASE:-https://raw.githubusercontent.com/${REPO}}"
API_BASE="${PROTONUP_API_BASE:-https://api.github.com}"
# Steam integration, overridable for testing.
STEAM_BIN="${PROTONUP_STEAM_BIN:-steam}"
STEAM_SENTINEL="${PROTONUP_STEAM_SENTINEL:-/tmp/addnonsteamgamefile}"

VERSION="latest"
VERSION_SET=0
PRE_RELEASE=0
SYSTEM=0
PREFIX=""
NO_DESKTOP=0
UNINSTALL=0
ONLY_CLI=0
ONLY_GUI=0
ADD_TO_STEAM=0

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[0;33m'
NC='\033[0m'

info() { printf '%s\n' "$*"; }
ok()   { printf '%b%s%b\n' "${GREEN}" "$*" "${NC}"; }
warn() { printf '%b%s%b\n' "${YELLOW}" "$*" "${NC}" >&2; }
err()  { printf '%b%s%b\n' "${RED}" "$*" "${NC}" >&2; }

usage() {
  cat <<'EOF'
Usage: install.sh [OPTIONS]

Install ProtonUp-RS. By default, installs both the CLI (protonup-rs) and the
GUI (protonup-rsui) from the latest stable release.

NOTE: the GUI is currently only published in pre-releases. Use --pre-release
(or --version with a pre-release tag) to install it.

Options:
  -h, --help             Show this help message and exit
  -v, --version VERSION  Release to install. Default: latest
                           stable:      v0.16.0 or 0.16.0
                           pre-release: pre-release-1.0.0-rc4-2026-11-05
                                        or 1.0.0-rc4-2026-11-05
  -p, --pre-release      Install the newest pre-release
      --cli              Install only the CLI (protonup-rs)
      --gui              Install only the GUI (protonup-rsui)
      --system           Install system-wide (requires sudo/root)
      --prefix DIR       Install binaries into DIR instead of the default bin dir
      --no-desktop       Skip installing the GUI desktop entry and icons
      --add-to-steam     Add the GUI to Steam as a non-Steam game
  -u, --uninstall        Remove a previously installed copy

Defaults (user install):
  binaries     -> $HOME/.local/bin/
  desktop file -> $HOME/.local/share/applications/protonup-rsui.desktop
  icons        -> $HOME/.local/share/icons/hicolor/.../apps/protonup-rsui.png
EOF
}

need_arg() {
  if [ $# -lt 2 ] || [ -z "$2" ]; then
    err "error: $1 requires a value."
    exit 1
  fi
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help)        usage; exit 0 ;;
    -v|--version)     need_arg "$@"; VERSION="$2"; VERSION_SET=1; shift 2 ;;
    -p|--pre-release) PRE_RELEASE=1; shift ;;
    --cli)            ONLY_CLI=1; shift ;;
    --gui)            ONLY_GUI=1; shift ;;
    --system)         SYSTEM=1; shift ;;
    --prefix)         need_arg "$@"; PREFIX="$2"; shift 2 ;;
    --no-desktop)     NO_DESKTOP=1; shift ;;
    --add-to-steam)   ADD_TO_STEAM=1; shift ;;
    -u|--uninstall)   UNINSTALL=1; shift ;;
    *)                err "Unknown option: $1"; usage; exit 1 ;;
  esac
done

# Resolve which apps to install (default: both).
if [ "$ONLY_CLI" = "1" ] && [ "$ONLY_GUI" = "1" ]; then
  INSTALL_CLI=1; INSTALL_GUI=1
elif [ "$ONLY_CLI" = "1" ]; then
  INSTALL_CLI=1; INSTALL_GUI=0
elif [ "$ONLY_GUI" = "1" ]; then
  INSTALL_CLI=0; INSTALL_GUI=1
else
  INSTALL_CLI=1; INSTALL_GUI=1
fi

if [ "$PRE_RELEASE" = "1" ] && [ "$VERSION_SET" = "1" ]; then
  err "error: --pre-release and --version cannot be used together."
  exit 1
fi

if [ "$ADD_TO_STEAM" = "1" ] && [ "$UNINSTALL" = "0" ]; then
  if [ "$INSTALL_GUI" = "0" ]; then
    err "error: --add-to-steam needs the GUI; it cannot be used with --cli alone."
    exit 1
  fi
  if [ "$NO_DESKTOP" = "1" ]; then
    err "error: --add-to-steam needs the GUI desktop entry; it cannot be used with --no-desktop."
    exit 1
  fi
fi

detect_arch() {
  case "$(uname -m)" in
    x86_64|amd64)  printf 'amd64' ;;
    aarch64|arm64) printf 'arm64' ;;
    *)             return 1 ;;
  esac
}

download() {
  local url="$1" out="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --connect-timeout 60 -o "$out" "$url"
  elif command -v wget >/dev/null 2>&1; then
    wget -q --timeout=60 -O "$out" "$url"
  else
    err "error: neither curl nor wget is installed."
    exit 1
  fi
}

rewrite_exec() {
  local file="$1" bin="$2"
  local escaped="${bin//&/\\&}"
  sed -i "s|^Exec=.*|Exec=${escaped}|; s|^TryExec=.*|TryExec=${escaped}|" "$file"
}

rewrite_icon() {
  local file="$1" icon="$2"
  local escaped="${icon//&/\\&}"
  sed -i "s|^Icon=.*|Icon=${escaped}|" "$file"
}

add_to_path() {
  local dir="$1"
  case ":$PATH:" in
    *":$dir:"*) return 0 ;;
  esac

  for rc in "$HOME/.bashrc" "$HOME/.zshrc"; do
    if [ -f "$rc" ] && ! grep -qF "$dir" "$rc"; then
      # shellcheck disable=SC2016  # the literal $PATH is intentional (written to the rc file)
      printf '\n# Added by the ProtonUp-RS installer\nexport PATH="$PATH:%s"\n' "$dir" >> "$rc"
    fi
  done
  ok "Added $dir to PATH in shell startup files (re-open your terminal to pick it up)."
}

# Map a user-supplied --version to a release tag.
#   latest                                -> latest
#   v0.16.0, pre-release-1.0.0-rc4-...    -> unchanged
#   1.0.0-rc4-2026-11-05 (ends in a date) -> pre-release-1.0.0-rc4-2026-11-05
#   0.16.0                                -> v0.16.0
resolve_tag() {
  local version="$1"
  case "$version" in
    latest|v*|pre-release-*) printf '%s' "$version" ;;
    *-[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]) printf 'pre-release-%s' "$version" ;;
    *) printf 'v%s' "$version" ;;
  esac
}

# Print the tag of the newest published pre-release. The API lists releases
# newest first; pre-release tags are named "pre-release-<version>-<date>" by
# the release workflow. Draft releases are not visible here.
latest_prerelease_tag() {
  local json="$tmp/releases.json" tag
  if ! download "${API_BASE}/repos/${REPO}/releases?per_page=100" "$json"; then
    err "error: could not query the GitHub API for releases."
    return 1
  fi
  tag="$(grep -o '"tag_name"[[:space:]]*:[[:space:]]*"pre-release-[^"]*"' "$json" \
    | head -n 1 | sed 's/.*"\(pre-release-[^"]*\)"$/\1/')" || true
  if [ -z "$tag" ]; then
    err "error: no published pre-release found for ${REPO}."
    return 1
  fi
  printf '%s' "$tag"
}

app_label() {
  case "$1" in
    protonup-rs)   printf 'CLI' ;;
    protonup-rsui) printf 'GUI' ;;
  esac
}

bin_url() {
  local bin="$1"
  if [ "$TAG" = "latest" ]; then
    printf '%s/releases/latest/download/%s-linux-%s.tar.gz' "$RELEASES_BASE" "$bin" "$ARCH"
  else
    printf '%s/releases/download/%s/%s-linux-%s.tar.gz' "$RELEASES_BASE" "$TAG" "$bin" "$ARCH"
  fi
}

# Download and extract a binary into $tmp. Nothing is installed yet.
fetch_binary() {
  local bin="$1" url
  url="$(bin_url "$bin")"

  info "Downloading $bin ($ARCH) from release '$TAG'..."
  if ! download "$url" "$tmp/$bin.tar.gz"; then
    err "error: $(app_label "$bin") not found in release '$TAG' ($url)."
    exit 1
  fi
  tar -xzf "$tmp/$bin.tar.gz" -C "$tmp"
}

place_binary() {
  local bin="$1"
  info "Installing $bin to $BIN_DIR..."
  $SUDO mkdir -p "$BIN_DIR"
  $SUDO install -m 755 "$tmp/$bin" "$BIN_DIR/$bin"
}

fetch_gui_desktop() {
  local bin="protonup-rsui"
  local raw_base="${RAW_BASE}/${REF}/protonup-rsui"
  local src dst

  info "Downloading desktop entry and icons..."
  for src in "${bin}.desktop:$bin.desktop" \
             "assets/protonup-rs-logo_256.png:icon_256.png" \
             "assets/protonup-rs-logo_512.png:icon_512.png" \
             "assets/protonup-rs-logo.png:icon_full.png"; do
    dst="${src#*:}"
    src="${src%%:*}"
    if ! download "${raw_base}/${src}" "$tmp/$dst"; then
      err "error: GUI desktop entry/icons not found at '$REF' (${raw_base}/${src}). Use --no-desktop to skip them."
      exit 1
    fi
  done

  rewrite_exec "$tmp/$bin.desktop" "$BIN_DIR/$bin"
  if [ "$ADD_TO_STEAM" = "1" ]; then
    # Steam does not reliably resolve icon theme names, so point it at the file.
    rewrite_icon "$tmp/$bin.desktop" "$ICON_DIR/256x256/apps/$bin.png"
    fetch_steam_artwork
  fi
}

# Steam library artwork, made by scripts/generate_steam_artwork.sh.
# Format: <file in assets/steam>:<grid file suffix after the appid>.
STEAM_ARTWORK="portrait.png:p.png wide.png:.png hero.png:_hero.png logo.png:_logo.png"
STEAM_ARTWORK_OK=0

# Optional: older releases have no artwork, so warn instead of failing.
fetch_steam_artwork() {
  local raw_base="${RAW_BASE}/${REF}/protonup-rsui/assets/steam" pair src
  mkdir -p "$tmp/steam"
  for pair in $STEAM_ARTWORK; do
    src="${pair%%:*}"
    if ! download "${raw_base}/${src}" "$tmp/steam/$src" 2>/dev/null; then
      warn "warning: Steam artwork not found at '$REF'; the Steam shortcut will only have an icon."
      return 0
    fi
  done
  STEAM_ARTWORK_OK=1
}

place_gui_desktop() {
  local bin="protonup-rsui"

  info "Installing desktop entry and icons..."
  $SUDO mkdir -p "$APP_DIR" "$ICON_DIR/256x256/apps" "$ICON_DIR/512x512/apps" "$PIXMAP_DIR"
  $SUDO install -m 644 "$tmp/$bin.desktop" "$APP_DIR/$bin.desktop"
  $SUDO install -m 644 "$tmp/icon_256.png" "$ICON_DIR/256x256/apps/$bin.png"
  $SUDO install -m 644 "$tmp/icon_512.png" "$ICON_DIR/512x512/apps/$bin.png"
  $SUDO install -m 644 "$tmp/icon_full.png" "$PIXMAP_DIR/$bin.png"
}

# Percent-encode every byte outside the RFC 3986 unreserved set.
urlencode() {
  local LC_ALL=C s="$1" out="" c i
  for (( i = 0; i < ${#s}; i++ )); do
    c="${s:i:1}"
    case "$c" in
      [A-Za-z0-9._~-]) out+="$c" ;;
      *) out+="$(printf '%%%02X' "'$c")" ;;
    esac
  done
  printf '%s' "$out"
}

steam_manual_instructions() {
  local url="$1"
  info "To add it manually, open Steam and use 'Games > Add a Non-Steam Game to My Library...'"
  info "and pick '$APP_DIR/protonup-rsui.desktop', or open this URL while Steam is running:"
  info "  $url"
}

# Return 0 if any local Steam user already has a shortcut for the GUI.
steam_shortcut_exists() {
  [ -n "$(steam_shortcut_files)" ]
}

# Print each distinct shortcuts.vdf that contains the GUI binary or desktop path.
steam_shortcut_files() {
  local root vdf
  for root in \
    "$HOME/.local/share/Steam/userdata" \
    "$HOME/.steam/steam/userdata" \
    "$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam/userdata"; do
    [ -d "$root" ] || continue
    for vdf in "$root"/*/config/shortcuts.vdf; do
      [ -f "$vdf" ] || continue
      if grep -qaF -e "$BIN_DIR/protonup-rsui" -e "$APP_DIR/protonup-rsui.desktop" "$vdf"; then
        readlink -f "$vdf"
      fi
    done
  done | sort -u
}

# Print "<config dir>\t<appid>" for every shortcut entry pointing at the GUI.
#
# shortcuts.vdf is binary KeyValues. Each entry starts with
# "\x02appid\x00" followed by the app ID as a little-endian uint32, and the
# entry's Exe/StartDir/... strings come after it. So the app ID of a matching
# path is the last "\x02appid" field before the path's byte offset.
steam_shortcut_appids() {
  local vdf path_off id_off appid_off b0 b1 b2 b3
  while IFS= read -r vdf; do
    [ -n "$vdf" ] || continue
    while IFS=: read -r path_off _; do
      appid_off=""
      while IFS=: read -r id_off _; do
        [ "$id_off" -lt "$path_off" ] && appid_off="$id_off"
      done < <(LC_ALL=C grep -obUaF $'\x02appid' "$vdf")
      [ -n "$appid_off" ] || continue
      # Skip "\x02appid\x00" (7 bytes), then read the 4 value bytes.
      read -r b0 b1 b2 b3 < <(od -An -tu1 -j "$(( appid_off + 7 ))" -N 4 "$vdf")
      [ -n "${b3:-}" ] || continue
      printf '%s\t%s\n' "$(dirname "$vdf")" "$(( b0 + (b1 << 8) + (b2 << 16) + (b3 << 24) ))"
    done < <(LC_ALL=C grep -obUaF -e "$BIN_DIR/protonup-rsui" -e "$APP_DIR/protonup-rsui.desktop" "$vdf")
  done < <(steam_shortcut_files) | sort -u
}

# Copy the artwork into grid/ for each user with the shortcut. Steam writes
# shortcuts.vdf right after adding the shortcut, so wait for the entry first.
install_steam_artwork() {
  local wait="$1" entries="" i cfg appid pair
  [ "$STEAM_ARTWORK_OK" = "1" ] || return 0

  for (( i = 0; i <= wait; i++ )); do
    entries="$(steam_shortcut_appids)"
    [ -n "$entries" ] && break
    [ "$i" -lt "$wait" ] && sleep 1
  done
  if [ -z "$entries" ]; then
    warn "warning: Steam artwork not applied yet: the shortcut did not show up in shortcuts.vdf within ${wait}s."
    info "Re-run this installer with --add-to-steam once ProtonUp-RS shows in Steam to apply it."
    return 0
  fi

  while IFS=$'\t' read -r cfg appid; do
    mkdir -p "$cfg/grid"
    for pair in $STEAM_ARTWORK; do
      install -m 644 "$tmp/steam/${pair%%:*}" "$cfg/grid/${appid}${pair#*:}"
    done
    info "Installed Steam artwork to $cfg/grid (app ID $appid)."
  done <<< "$entries"
  info "Steam may need a restart to show the new artwork."
}

# Add the GUI to the Steam library as a non-Steam game.
#
# This uses the same mechanism as GloriousEggroll's steam-add-nonsteam-game
# (https://github.com/GloriousEggroll/steam-add-nonsteam-game), credit to its
# author for documenting it: create the /tmp/addnonsteamgamefile sentinel and
# pass steam://addnonsteamgame/<percent-encoded path> to the Steam client.
# Steam writes shortcuts.vdf itself and does not need a restart.
# No code was copied from that project; this is an independent shell version.
add_to_steam() {
  local desktop="$APP_DIR/protonup-rsui.desktop" url steam
  url="steam://addnonsteamgame/$(urlencode "$desktop")"

  info "Adding ProtonUp-RS to Steam..."

  if [ "$(id -u)" -eq 0 ]; then
    warn "warning: not adding to Steam while running as root (Steam runs as your user)."
    steam_manual_instructions "$url"
    return 0
  fi

  if ! steam="$(command -v "$STEAM_BIN")"; then
    warn "warning: '$STEAM_BIN' was not found in PATH (Flatpak Steam is not supported by --add-to-steam)."
    steam_manual_instructions "$url"
    return 0
  fi

  if steam_shortcut_exists; then
    ok "ProtonUp-RS is already in Steam, skipping."
    install_steam_artwork 0
    return 0
  fi

  # Steam only accepts addnonsteamgame requests while this sentinel exists.
  if ! (umask 077 && touch "$STEAM_SENTINEL"); then
    warn "warning: could not create $STEAM_SENTINEL."
    steam_manual_instructions "$url"
    return 0
  fi

  if pgrep -x steam >/dev/null 2>&1; then
    if "$steam" "$url" >/dev/null 2>&1; then
      ok "Added ProtonUp-RS to Steam."
      install_steam_artwork "${PROTONUP_STEAM_WAIT:-30}"
    else
      warn "warning: Steam did not accept the request."
      steam_manual_instructions "$url"
    fi
  else
    # Without a running client, the launcher becomes Steam itself and would
    # block until Steam exits, so start it detached.
    if command -v setsid >/dev/null 2>&1; then
      setsid "$steam" "$url" </dev/null >/dev/null 2>&1 &
    else
      nohup "$steam" "$url" </dev/null >/dev/null 2>&1 &
    fi
    ok "Steam is starting and will add ProtonUp-RS to your library."
    info "If it does not show up once Steam has started:"
    steam_manual_instructions "$url"
    # A cold Steam start (with updates) takes longer than a running client.
    install_steam_artwork "${PROTONUP_STEAM_WAIT:-120}"
  fi
}

ARCH="$(detect_arch)" || { err "error: unsupported architecture: $(uname -m)"; exit 1; }

if [ "$SYSTEM" = "1" ]; then
  BIN_DIR="${PREFIX:-/usr/local/bin}"
  APP_DIR="/usr/share/applications"
  ICON_DIR="/usr/share/icons/hicolor"
  PIXMAP_DIR="/usr/share/pixmaps"
else
  BIN_DIR="${PREFIX:-$HOME/.local/bin}"
  APP_DIR="$HOME/.local/share/applications"
  ICON_DIR="$HOME/.local/share/icons/hicolor"
  PIXMAP_DIR="$HOME/.local/share/pixmaps"
fi

if [ "$SYSTEM" = "1" ] && [ "$(id -u)" -ne 0 ]; then
  SUDO="sudo"
else
  SUDO=""
fi

if [ "$UNINSTALL" = "1" ]; then
  if [ "$INSTALL_CLI" = "1" ]; then
    ok "Removing protonup-rs..."
    $SUDO rm -f "$BIN_DIR/protonup-rs"
  fi
  if [ "$INSTALL_GUI" = "1" ]; then
    ok "Removing protonup-rsui..."
    $SUDO rm -f \
      "$BIN_DIR/protonup-rsui" \
      "$APP_DIR/protonup-rsui.desktop" \
      "$ICON_DIR/256x256/apps/protonup-rsui.png" \
      "$ICON_DIR/512x512/apps/protonup-rsui.png" \
      "$PIXMAP_DIR/protonup-rsui.png"
    info "If you added ProtonUp-RS to Steam, remove it from your Steam library manually."
  fi
  ok "Done."
  exit 0
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

if [ "$PRE_RELEASE" = "1" ]; then
  TAG="$(latest_prerelease_tag)"
  info "Newest pre-release: $TAG"
else
  TAG="$(resolve_tag "$VERSION")"
fi

# Raw files (desktop entry, icons) come from the same git ref as the release.
if [ "$TAG" = "latest" ]; then
  REF="main"
else
  REF="$TAG"
fi

# Download everything first, so a missing asset leaves nothing half-installed.
if [ "$INSTALL_CLI" = "1" ]; then
  fetch_binary "protonup-rs"
fi
if [ "$INSTALL_GUI" = "1" ]; then
  fetch_binary "protonup-rsui"
  if [ "$NO_DESKTOP" = "0" ]; then
    fetch_gui_desktop
  fi
fi

if [ "$INSTALL_CLI" = "1" ]; then
  place_binary "protonup-rs"
fi
if [ "$INSTALL_GUI" = "1" ]; then
  place_binary "protonup-rsui"
  if [ "$NO_DESKTOP" = "0" ]; then
    place_gui_desktop
  fi
fi

if [ "$SYSTEM" = "0" ] && [ -z "$PREFIX" ]; then
  add_to_path "$BIN_DIR"
fi

if [ "$INSTALL_CLI" = "1" ] && [ "$INSTALL_GUI" = "1" ]; then
  ok "ProtonUp-RS installed successfully. Run 'protonup-rs' in a terminal or launch 'protonup-rsui' from your application menu."
elif [ "$INSTALL_CLI" = "1" ]; then
  ok "ProtonUp-RS CLI installed successfully. Run 'protonup-rs' in a terminal."
else
  ok "ProtonUp-RS GUI installed successfully. Launch 'protonup-rsui' from your application menu."
fi

if [ "$ADD_TO_STEAM" = "1" ]; then
  add_to_steam
fi
