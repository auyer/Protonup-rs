#!/usr/bin/env bash
# Generate the Steam library artwork for ProtonUp-RS from the app logo.
#
# Output (default: protonup-rsui/assets/steam/):
#   portrait.png  600x900    library grid capsule       -> <appid>p.png
#   wide.png      920x430    horizontal capsule         -> <appid>.png
#   hero.png      3840x1240  game page banner, no text  -> <appid>_hero.png
#   logo.png      ~905x675   transparent, drawn on hero -> <appid>_logo.png
#
# Each image is the padded logo with "ProtonUp-RS" below it, set in the
# Kibernetyk Mono typeface (https://github.com/PavloKilko/KibernetykMono,
# SIL Open Font License 1.1). The font is used from the system if fontconfig
# finds it; otherwise the latest release is downloaded into a cache folder.
# The font file is not committed to this repository.
#
# Dependencies (Debian/Ubuntu package names):
#   imagemagick  ImageMagick 7, provides `magick` (Debian trixie+, Ubuntu 25.04+)
#   curl         font download
#   unzip        font download
#   coreutils    sha256sum
#   fontconfig   optional, finds a system-installed Kibernetyk Mono (fc-list)
#
#   sudo apt-get install imagemagick curl unzip fontconfig
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LOGO="$ROOT/protonup-rsui/assets/protonup-rs-logo.png"
OUT_DIR="$ROOT/protonup-rsui/assets/steam"
FONT=""
WEIGHT="Bold"
PRINT_FONT=0

TEXT="ProtonUp-RS"
BG="#1b2838"   # Steam dark blue
FG="#c7d5e0"   # Steam light text

FONT_API="${KIBERNETYK_API_URL:-https://api.github.com/repos/PavloKilko/KibernetykMono/releases/latest}"
CACHE_DIR="${KIBERNETYK_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/protonup-rs/fonts}"
WEIGHTS="Thin ExtraLight Light Regular Medium SemiBold Bold"

info() { printf '%s\n' "$*" >&2; }
err()  { printf 'error: %s\n' "$*" >&2; }

usage() {
  cat <<'EOF'
Usage: generate_steam_artwork.sh [OPTIONS]

Generate the ProtonUp-RS Steam artwork (portrait, wide, hero, logo).

Options:
  -h, --help          Show this help message and exit
      --font PATH     Use this font file instead of looking up Kibernetyk Mono
      --weight NAME   Kibernetyk Mono weight: Thin, ExtraLight, Light, Regular,
                      Medium, SemiBold or Bold. Default: Bold
      --out DIR       Output directory. Default: protonup-rsui/assets/steam
      --print-font    Print the font file that would be used and exit

Environment:
  XDG_CACHE_HOME      The downloaded font is cached in
                      $XDG_CACHE_HOME/protonup-rs/fonts (default ~/.cache)

Dependencies: sudo apt-get install imagemagick curl unzip fontconfig
EOF
}

need_arg() {
  if [ $# -lt 2 ] || [ -z "$2" ]; then
    err "$1 requires a value."
    exit 1
  fi
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help)    usage; exit 0 ;;
    --font)       need_arg "$@"; FONT="$2"; shift 2 ;;
    --weight)     need_arg "$@"; WEIGHT="$2"; shift 2 ;;
    --out)        need_arg "$@"; OUT_DIR="$2"; shift 2 ;;
    --print-font) PRINT_FONT=1; shift ;;
    *)            err "unknown option: $1"; usage >&2; exit 1 ;;
  esac
done

case " $WEIGHTS " in
  *" $WEIGHT "*) ;;
  *) err "unknown weight '$WEIGHT'. Use one of: $WEIGHTS"; exit 1 ;;
esac

# Exit with an install hint if any of the given commands is missing.
require() {
  local missing=() cmd
  for cmd in "$@"; do
    command -v "$cmd" >/dev/null 2>&1 || missing+=("$cmd")
  done
  [ ${#missing[@]} -eq 0 ] && return 0
  err "missing commands: ${missing[*]}"
  info "Install them with: sudo apt-get install imagemagick curl unzip fontconfig"
  exit 1
}

# Print a Kibernetyk Mono file of the chosen weight known to fontconfig.
system_font() {
  command -v fc-list >/dev/null 2>&1 || return 1
  local file
  file="$(fc-list --format '%{file}\t%{family}\t%{style}\n' 2>/dev/null \
    | awk -F '\t' -v w="$WEIGHT" '
        tolower($2) ~ /kibernetyk ?mono/ {
          n = split($3, styles, ",")
          for (i = 1; i <= n; i++) if (styles[i] == w) { print $1; exit }
        }')"
  [ -n "$file" ] && [ -f "$file" ] || return 1
  printf '%s' "$file"
}

# Print the TTF of the chosen weight from an extracted release folder.
font_in_dir() {
  local dir="$1" file
  [ -d "$dir" ] || return 1
  file="$(find "$dir" -type f -iname "*[-_]${WEIGHT}.ttf" | sort | head -n 1)"
  [ -n "$file" ] || return 1
  printf '%s' "$file"
}

# Print a cached font, newest release first.
cached_font() {
  local dir
  [ -d "$CACHE_DIR" ] || return 1
  while IFS= read -r dir; do
    font_in_dir "$dir" && return 0
  done < <(find "$CACHE_DIR" -mindepth 1 -maxdepth 1 -type d | sort -rV)
  return 1
}

# Download the latest release zip, extract it into the cache, print the font.
download_font() {
  require curl unzip sha256sum
  local tmp json tag url zip
  # Runs inside $(resolve_font), so this EXIT trap only covers that subshell.
  tmp="$(mktemp -d)"
  # shellcheck disable=SC2064  # expand $tmp now
  trap "rm -rf '$tmp'" EXIT
  json="$tmp/release.json"

  info "Kibernetyk Mono not found on the system; downloading the latest release..."
  if ! curl -fsSL --connect-timeout 60 -o "$json" "$FONT_API"; then
    err "could not query $FONT_API"
    return 1
  fi
  tag="$(grep -o '"tag_name"[[:space:]]*:[[:space:]]*"[^"]*"' "$json" | head -n 1 | sed 's/.*"\([^"]*\)"$/\1/')"
  url="$(grep -o '"browser_download_url"[[:space:]]*:[[:space:]]*"[^"]*\.zip"' "$json" | head -n 1 | sed 's/.*"\([^"]*\)"$/\1/')"
  if [ -z "$tag" ] || [ -z "$url" ]; then
    err "no font zip found in the latest Kibernetyk Mono release ($FONT_API)"
    return 1
  fi

  zip="$tmp/${url##*/}"
  curl -fsSL --connect-timeout 60 -o "$zip" "$url"
  info "Downloaded $url"
  info "  sha256: $(sha256sum "$zip" | cut -d ' ' -f 1)"

  mkdir -p "$CACHE_DIR/$tag"
  unzip -q -o "$zip" -d "$CACHE_DIR/$tag"
  if ! font_in_dir "$CACHE_DIR/$tag"; then
    err "release $tag has no *-${WEIGHT}.ttf; files found:"
    find "$CACHE_DIR/$tag" -type f -iname '*.ttf' >&2
    return 1
  fi
}

resolve_font() {
  if [ -n "$FONT" ]; then
    [ -f "$FONT" ] || { err "font file not found: $FONT"; return 1; }
    printf '%s' "$FONT"
    return 0
  fi
  system_font || cached_font || download_font
}

FONT_FILE="$(resolve_font)"
if [ "$PRINT_FONT" = "1" ]; then
  printf '%s\n' "$FONT_FILE"
  exit 0
fi

require magick
if ! magick -version 2>/dev/null | head -n 1 | grep -q 'ImageMagick 7'; then
  err "ImageMagick 7 is required (found: $(magick -version 2>/dev/null | head -n 1))"
  exit 1
fi
[ -f "$LOGO" ] || { err "logo not found: $LOGO"; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# Common output flags:
# - 8-bit depth: the source logo is 8-bit, but a Q16 ImageMagick writes 16-bit
#   PNGs by default, which are ~8x larger with no visible gain.
# - zlib level 9 with adaptive filtering (lossless).
# - No metadata or timestamps, so re-runs are byte-identical.
PNG_OUT=(-depth 8 -define png:compression-level=9 -define png:compression-filter=5
  -strip -define "png:exclude-chunks=date,time")

# Logo above the app name, both centered, on a transparent background.
# Args: logo size (px), text point size, max text width (px), output file.
render_group() {
  local size="$1" pt="$2" max_w="$3" out="$4" gap
  gap=$(( size / 10 ))
  # The source logo has transparent margins; trim them so it fills its box.
  # Render the text at the wanted size, then shrink it only if it is too wide.
  magick \
    \( "$LOGO" -trim +repage -background none -resize "${size}x${size}" \
       -gravity north -extent "${size}x$(( size + gap ))" \) \
    \( -background none -fill "$FG" -font "$FONT_FILE" -pointsize "$pt" "label:$TEXT" \
       -trim +repage -resize "${max_w}x>" \) \
    -background none -gravity center -append "$out"
}

# Args: width, height, background ("none" for transparent), output file.
render_card() {
  local w="$1" h="$2" bg="$3" out="$4" short size pt
  short=$(( w < h ? w : h ))
  size=$(( short * 55 / 100 ))
  pt=$(( size * 22 / 100 ))

  render_group "$size" "$pt" "$(( w * 80 / 100 ))" "$work/group.png"
  magick -size "${w}x${h}" "xc:$bg" "$work/group.png" -gravity center -composite \
    "${PNG_OUT[@]}" "$out"
  info "Wrote $out (${w}x${h})"
}

# Logo slot: transparent, trimmed to the content plus a small margin, because
# Steam scales the whole image into its logo area over the hero.
render_logo() {
  local out="$1" size=470 pad=24
  render_group "$size" 110 1200 "$work/group.png"
  magick "$work/group.png" -trim +repage -bordercolor none -border "$pad" \
    "${PNG_OUT[@]}" "$out"
  info "Wrote $out ($(magick identify -format '%wx%h' "$out"))"
}

# Hero: background with a large, faded logo on the right and no text, since
# Steam draws logo.png over it.
render_hero() {
  local w=3840 h=1240 out="$1" size=1100
  magick -size "${w}x${h}" "xc:$BG" \
    \( "$LOGO" -trim +repage -background none -resize "${size}x${size}" \
       -channel A -evaluate multiply 0.18 +channel \) \
    -gravity east -geometry +360+0 -composite \
    "${PNG_OUT[@]}" "$out"
  info "Wrote $out (${w}x${h})"
}

info "Using font: $FONT_FILE"
mkdir -p "$OUT_DIR"
render_card 600 900 "$BG" "$OUT_DIR/portrait.png"
render_card 920 430 "$BG" "$OUT_DIR/wide.png"
render_logo "$OUT_DIR/logo.png"
render_hero "$OUT_DIR/hero.png"
