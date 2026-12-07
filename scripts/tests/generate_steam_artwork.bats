#!/usr/bin/env bats

# Tests for scripts/generate_steam_artwork.sh.
#
# Font lookup is tested without the network: fake `fc-list` and `curl`
# commands are placed on PATH, and the release API and zip are served from
# file:// fixtures. Rendering tests need ImageMagick 7 and are skipped otherwise.

SCRIPT="$(cd "$(dirname "$BATS_TEST_FILENAME")/.." && pwd)/generate_steam_artwork.sh"

setup() {
  TEST_ROOT="$(mktemp -d)"
  FAKEBIN="$TEST_ROOT/fakebin"
  FIXTURE="$TEST_ROOT/fixture"
  mkdir -p "$FAKEBIN" "$FIXTURE"

  # Fake curl: copies file:// URLs to the -o destination and logs each URL.
  cat > "$FAKEBIN/curl" <<EOF
#!/usr/bin/env bash
out="" url=""
while [ \$# -gt 0 ]; do
  case "\$1" in
    -o) out="\$2"; shift 2 ;;
    --connect-timeout) shift 2 ;;
    -*) shift ;;
    *) url="\$1"; shift ;;
  esac
done
echo "\$url" >> "$TEST_ROOT/curl.log"
src="\${url#file://}"
[ -f "\$src" ] || { echo "fake-curl: no such file: \$src" >&2; exit 22; }
cp "\$src" "\$out"
EOF
  chmod +x "$FAKEBIN/curl"

  # Fake fc-list: prints $TEST_ROOT/fc-list.out if present (no fonts otherwise).
  cat > "$FAKEBIN/fc-list" <<EOF
#!/usr/bin/env bash
[ -f "$TEST_ROOT/fc-list.out" ] && cat "$TEST_ROOT/fc-list.out"
exit 0
EOF
  chmod +x "$FAKEBIN/fc-list"

  export PATH="$FAKEBIN:$PATH"
  export KIBERNETYK_CACHE_DIR="$TEST_ROOT/cache"
  export KIBERNETYK_API_URL="file://$FIXTURE/latest.json"
}

teardown() {
  rm -rf "$TEST_ROOT"
}

# Build a release zip with Bold and SemiBold TTFs, plus the API response.
make_release_fixture() {
  command -v python3 >/dev/null 2>&1 || skip "python3 is needed to build the fixture zip"
  command -v unzip >/dev/null 2>&1 || skip "unzip is not installed"
  mkdir -p "$FIXTURE/zip/fonts/ttf"
  printf 'bold\n' > "$FIXTURE/zip/fonts/ttf/KibernetykMono-Bold.ttf"
  printf 'semibold\n' > "$FIXTURE/zip/fonts/ttf/KibernetykMono-SemiBold.ttf"
  (cd "$FIXTURE/zip" && python3 -m zipfile -c "$FIXTURE/KibernetykMono-v9.9.9.zip" fonts)
  cat > "$FIXTURE/latest.json" <<EOF
{
  "tag_name": "v9.9.9",
  "assets": [
    { "browser_download_url": "file://$FIXTURE/KibernetykMono-v9.9.9.zip" }
  ]
}
EOF
}

@test "prints help and exits 0" {
  run bash "$SCRIPT" --help
  [ "$status" -eq 0 ]
  [[ "$output" == *"--font"* ]]
  [[ "$output" == *"apt-get install imagemagick"* ]]
}

@test "rejects an unknown weight" {
  run bash "$SCRIPT" --weight Heavy --print-font
  [ "$status" -ne 0 ]
  [[ "$output" == *"unknown weight"* ]]
}

@test "--font takes priority over every lookup" {
  printf 'x' > "$TEST_ROOT/custom.ttf"
  printf '/sys/KibernetykMono-Bold.ttf\tKibernetyk Mono\tBold\n' > "$TEST_ROOT/fc-list.out"
  run bash "$SCRIPT" --font "$TEST_ROOT/custom.ttf" --print-font
  [ "$status" -eq 0 ]
  [ "$output" = "$TEST_ROOT/custom.ttf" ]
  [ ! -e "$TEST_ROOT/curl.log" ]
}

@test "--font fails when the file does not exist" {
  run bash "$SCRIPT" --font "$TEST_ROOT/missing.ttf" --print-font
  [ "$status" -ne 0 ]
  [[ "$output" == *"font file not found"* ]]
}

@test "uses a system Kibernetyk Mono of the requested weight" {
  mkdir -p "$TEST_ROOT/sys"
  printf 'x' > "$TEST_ROOT/sys/KibernetykMono-Bold.ttf"
  printf 'x' > "$TEST_ROOT/sys/KibernetykMono-Light.ttf"
  {
    printf '/usr/share/fonts/DejaVuSansMono-Bold.ttf\tDejaVu Sans Mono\tBold\n'
    printf '%s\tKibernetyk Mono\tLight\n' "$TEST_ROOT/sys/KibernetykMono-Light.ttf"
    printf '%s\tKibernetyk Mono,Kibernetyk Mono Bold\tBold,Regular\n' "$TEST_ROOT/sys/KibernetykMono-Bold.ttf"
  } > "$TEST_ROOT/fc-list.out"

  run bash "$SCRIPT" --print-font
  [ "$status" -eq 0 ]
  [ "$output" = "$TEST_ROOT/sys/KibernetykMono-Bold.ttf" ]
  [ ! -e "$TEST_ROOT/curl.log" ]
}

@test "does not mistake another monospace font for Kibernetyk Mono" {
  make_release_fixture
  printf '/usr/share/fonts/DejaVuSansMono-Bold.ttf\tDejaVu Sans Mono\tBold\n' > "$TEST_ROOT/fc-list.out"
  run bash "$SCRIPT" --print-font
  [ "$status" -eq 0 ]
  [ "${lines[-1]}" = "$KIBERNETYK_CACHE_DIR/v9.9.9/fonts/ttf/KibernetykMono-Bold.ttf" ]
}

@test "downloads the latest release and prints its checksum" {
  make_release_fixture
  run bash "$SCRIPT" --print-font
  [ "$status" -eq 0 ]
  [[ "$output" == *"downloading the latest release"* ]]
  [[ "$output" == *"sha256: "* ]]
  [ "${lines[-1]}" = "$KIBERNETYK_CACHE_DIR/v9.9.9/fonts/ttf/KibernetykMono-Bold.ttf" ]
  grep -q 'latest.json' "$TEST_ROOT/curl.log"
}

@test "--weight SemiBold picks SemiBold, and Bold does not match SemiBold" {
  make_release_fixture
  run bash "$SCRIPT" --weight SemiBold --print-font
  [ "$status" -eq 0 ]
  [[ "${lines[-1]}" == *"/KibernetykMono-SemiBold.ttf" ]]

  run bash "$SCRIPT" --weight Bold --print-font
  [ "$status" -eq 0 ]
  [[ "${lines[-1]}" == *"/KibernetykMono-Bold.ttf" ]]
}

@test "reuses the cached font without the network" {
  mkdir -p "$KIBERNETYK_CACHE_DIR/v1.0.3/fonts/ttf"
  printf 'x' > "$KIBERNETYK_CACHE_DIR/v1.0.3/fonts/ttf/KibernetykMono-Bold.ttf"
  run bash "$SCRIPT" --print-font
  [ "$status" -eq 0 ]
  [ "$output" = "$KIBERNETYK_CACHE_DIR/v1.0.3/fonts/ttf/KibernetykMono-Bold.ttf" ]
  [ ! -e "$TEST_ROOT/curl.log" ]
}

@test "fails clearly when the release has no font zip" {
  printf '{ "tag_name": "v1.0.0", "assets": [] }\n' > "$FIXTURE/latest.json"
  command -v unzip >/dev/null 2>&1 || skip "unzip is not installed"
  run bash "$SCRIPT" --print-font
  [ "$status" -ne 0 ]
  [[ "$output" == *"no font zip found"* ]]
}

@test "requires ImageMagick 7" {
  printf 'x' > "$TEST_ROOT/custom.ttf"
  printf '#!/bin/sh\necho "Version: ImageMagick 6.9.11-60 Q16 x86_64"\n' > "$FAKEBIN/magick"
  chmod +x "$FAKEBIN/magick"
  run bash "$SCRIPT" --font "$TEST_ROOT/custom.ttf" --out "$TEST_ROOT/out"
  [ "$status" -ne 0 ]
  [[ "$output" == *"ImageMagick 7 is required"* ]]
}

# --- rendering (real ImageMagick and font) -----------------------------------

@test "renders the four images at Steam's sizes" {
  command -v magick >/dev/null 2>&1 || skip "ImageMagick 7 (magick) is not installed"
  local font="${KIBERNETYK_TEST_FONT:-}"
  if [ -z "$font" ]; then
    # Use the real cache/system lookup, not the test fixtures.
    font="$(PATH="${PATH#"$FAKEBIN:"}" KIBERNETYK_CACHE_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/protonup-rs/fonts" \
      bash "$SCRIPT" --print-font 2>/dev/null | tail -n 1)" || true
  fi
  [ -n "$font" ] && [ -f "$font" ] || skip "Kibernetyk Mono is not available (set KIBERNETYK_TEST_FONT)"

  run bash "$SCRIPT" --font "$font" --out "$TEST_ROOT/out"
  [ "$status" -eq 0 ]

  [ "$(magick identify -format '%wx%h' "$TEST_ROOT/out/portrait.png")" = "600x900" ]
  [ "$(magick identify -format '%wx%h' "$TEST_ROOT/out/wide.png")" = "920x430" ]
  [ "$(magick identify -format '%wx%h' "$TEST_ROOT/out/hero.png")" = "3840x1240" ]
  # logo.png is trimmed to its content, within Steam's 1280x720 logo limit.
  local size lw lh
  size="$(magick identify -format '%w %h' "$TEST_ROOT/out/logo.png")"
  lw="${size% *}" lh="${size#* }"
  [ "$lw" -le 1280 ] && [ "$lh" -le 720 ]
  # logo.png is drawn over the hero, so its corners must be transparent.
  [ "$(magick "$TEST_ROOT/out/logo.png" -format '%[fx:p{0,0}.a]' info:)" = "0" ]
  # The capsules and hero are opaque: no alpha channel, background in the corner.
  [[ "$(magick identify -format '%[channels]' "$TEST_ROOT/out/portrait.png")" == srgb\ * ]]
  [ "$(magick "$TEST_ROOT/out/portrait.png" -depth 8 -format '%[pixel:p{0,0}]' info:)" = "srgb(27,40,56)" ]
  # 8-bit output: a Q16 ImageMagick would otherwise write ~8x larger 16-bit PNGs.
  local f
  for f in portrait wide hero logo; do
    [ "$(magick identify -format '%z' "$TEST_ROOT/out/$f.png")" = "8" ]
  done
}

@test "rendering is reproducible" {
  command -v magick >/dev/null 2>&1 || skip "ImageMagick 7 (magick) is not installed"
  local font="${KIBERNETYK_TEST_FONT:-}"
  [ -n "$font" ] && [ -f "$font" ] || skip "set KIBERNETYK_TEST_FONT to run this test"

  bash "$SCRIPT" --font "$font" --out "$TEST_ROOT/a" 2>/dev/null
  bash "$SCRIPT" --font "$font" --out "$TEST_ROOT/b" 2>/dev/null
  cmp "$TEST_ROOT/a/portrait.png" "$TEST_ROOT/b/portrait.png"
  cmp "$TEST_ROOT/a/hero.png" "$TEST_ROOT/b/hero.png"
}
