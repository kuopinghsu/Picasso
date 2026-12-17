#!/usr/bin/env bash
# Takes the pictures of README.md and the English user guide again, in English, into
# docs/images/en, and those of README_zh-TW.md and the Chinese user guide in Traditional
# Chinese, into docs/images/zh-TW:
#
#   scripts/doc-screenshots.sh [PATH/TO/picasso] [NAME...]
#
# NAME is one of library (picasso.png), editor, places, trackedit, travelmap, statistics,
# viewer, quicklook, search, crop, export, rename, settings, help, suggesttrips, trip,
# adjustdate, geotag and story;
# with none, all are taken. trip makes a Trip of the gallery's photos the first time. Run it
# from the project folder after `cargo build --release`, on macOS, Linux, or Windows in Git
# Bash (`make update-snapshots`).
#
# GALLERY is a reference gallery: a folder of photos, with a GPX track for trackedit, that
# Picasso opens in a library of its own, made anew each run, so the pictures show only that
# folder. By default it is samples/Spain, eight photos of a trip and its track, so the pictures
# are the same on every computer. With LIBRARY and no GALLERY, Picasso runs on a copy of a
# library instead, so the library itself is never changed: LIBRARY is the folder holding
# picasso.db and SETTINGS the settings.json to start from, by default the one Picasso uses on
# this computer. Either way the photos stay where they are; Picasso only reads them. Picasso is in English with the light theme and no update
# check, and each picture is taken in English and then in Traditional Chinese. Each picture
# is the window alone, 1600 pixels wide (PICASSO_SCREENSHOT_WIDTH), taken once the view's
# thumbnails, photos and map tiles have loaded; map tiles come from the map's servers.
# trackedit needs a GPS track in the library, and travelmap and places photos with places.
# On Linux without a display, Xvfb is started (install xvfb or xorg-x11-server-Xvfb).
set -euo pipefail

exe=
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) exe=.exe ;;
esac
# The program comes first when it is given; the names follow.
bin=target/release/picasso$exe
if [ $# -gt 0 ] && [ -f "$1" ]; then
  bin=$1
  shift
fi
[ -x "$bin" ] || { echo "no program at $bin: run cargo build --release" >&2; exit 2; }
[ -f src/app/screenshot.rs ] || { echo "run this from the project folder" >&2; exit 2; }
output=${PICASSO_IMAGE_DIR:-docs/images}

# The library and settings Picasso uses here, as the directories crate names them.
case "$(uname -s)" in
  Darwin)
    default_data="$HOME/Library/Application Support/app.Picasso.picasso"
    default_config=$default_data
    ;;
  MINGW* | MSYS* | CYGWIN*)
    default_data="$(cygpath -u "$APPDATA")/Picasso/picasso/data"
    default_config="$(cygpath -u "$APPDATA")/Picasso/picasso/config"
    ;;
  *)
    default_data="${XDG_DATA_HOME:-$HOME/.local/share}/picasso"
    default_config="${XDG_CONFIG_HOME:-$HOME/.config}/picasso"
    ;;
esac
# A leading ~ is the home folder: zsh leaves it as it is in make's GALLERY=~/...
gallery=${GALLERY:-}
gallery=${gallery/#\~/$HOME}
# With neither GALLERY nor LIBRARY, the sample gallery that comes with the source.
if [ -z "$gallery" ] && [ -z "${LIBRARY:-}" ]; then
  gallery=$(cd "$(dirname "$0")/.." && pwd)/samples/Spain
fi
library=${LIBRARY:-$default_data}
library=${library/#\~/$HOME}
settings=${SETTINGS:-$default_config/settings.json}
settings=${settings/#\~/$HOME}
if [ -n "$gallery" ]; then
  [ -d "$gallery" ] || { echo "no folder at GALLERY=$gallery" >&2; exit 2; }
  gallery=$(cd "$gallery" && pwd)
  settings=
elif [ ! -f "$library/picasso.db" ]; then
  echo "no picasso.db in $library: set GALLERY to a folder of photos, or LIBRARY" >&2
  exit 2
fi

# name:view pairs; the name is the picture's file name.
shots=(picasso:library editor:editor places:places trackedit:trackedit travelmap:travelmap
  statistics:statistics viewer:viewer quicklook:quicklook search:search crop:crop export:export
  rename:rename settings:settings help:help suggesttrips:suggesttrips trip:trip
  adjustdate:adjustdate geotag:geotag story:story)
selected=()
for requested in "$@"; do
  found=
  for pair in "${shots[@]}"; do
    if [ "$requested" = "${pair%%:*}" ] || [ "$requested" = "${pair#*:}" ]; then
      selected+=("$pair")
      found=1
    fi
  done
  [ -n "$found" ] || { echo "Unknown picture: $requested" >&2; exit 2; }
done
[ ${#selected[@]} -gt 0 ] || selected=("${shots[@]}")

# A short folder name of its own, as the library's path shows in the help picture.
if [ -n "$exe" ]; then
  work=$(mktemp -d)
else
  # Made new, not reused, so neither another run nor another account's
  # folder of that name is written into.
  work=/tmp/picasso-doc-shots
  if ! mkdir -m 700 "$work" 2>/dev/null; then
    # A run writes its process ID in the folder as it makes it. A folder of this account's
    # whose run has ended, or from before runs wrote one, was left by a run that was
    # killed: it is removed and made again. One another account made is left alone.
    owner=$(cat "$work/owner" 2>/dev/null || true)
    if [ -z "$owner" ] && [ -O "$work" ]; then
      # A run that made it this instant writes its ID right after.
      sleep 1
      owner=$(cat "$work/owner" 2>/dev/null || true)
    fi
    if [ -L "$work" ] || [ ! -O "$work" ]; then
      echo "$work isn't a folder this account made: remove it and try again" >&2
      exit 1
    elif [ -n "$owner" ] && kill -0 "$owner" 2>/dev/null; then
      echo "$work is in use by another run (process $owner): wait for it, or stop it" >&2
      exit 1
    fi
    echo "Removing $work, left by an earlier run that was stopped" >&2
    rm -rf "$work"
    mkdir -m 700 "$work" || { echo "couldn't make $work" >&2; exit 1; }
  fi
  echo $$ >"$work/owner"
fi
xvfb=
pid=
cleanup() {
  # Picasso still taking a picture, and Xvfb, end with the run.
  [ -z "$pid" ] || kill "$pid" 2>/dev/null || true
  [ -z "$xvfb" ] || kill "$xvfb" 2>/dev/null || true
  [ -z "$pid" ] || wait "$pid" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT
# Stopped with Ctrl+C, closed, or killed: exit, so the cleanup above runs.
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

# Headless Linux: a display of its own with software OpenGL.
if [ "$(uname -s)" = Linux ] && [ -z "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ]; then
  command -v Xvfb >/dev/null || {
    echo "no display and no Xvfb: install xvfb or xorg-x11-server-Xvfb" >&2
    exit 2
  }
  Xvfb -displayfd 3 -screen 0 1600x1000x24 -nolisten tcp 3>"$work/display" 2>"$work/xvfb.log" &
  xvfb=$!
  for _ in $(seq 300); do
    [ -s "$work/display" ] && break
    sleep 0.2
  done
  [ -s "$work/display" ] || { echo "Xvfb did not start" >&2; cat "$work/xvfb.log" >&2; exit 1; }
  export DISPLAY=:$(tr -d '[:space:]' <"$work/display")
  export LIBGL_ALWAYS_SOFTWARE=1
fi

# Each language starts from this library and keeps it for all its pictures, so thumbnails
# made for one are there for the next; the trip picture's Trip stays in its language only.
start=$work/start
home=$work/library
mkdir -p "$start/data" "$start/config"
# Picasso opens a copy of the gallery in the work folder, so the folder's path in the pictures
# (the geotag dialog shows it) is that short one, not a path in the home folder. On macOS the
# copy is a clone, which takes no time or space.
if [ -n "$gallery" ]; then
  mkdir -p "$work/Pictures"
  cp -Rc "$gallery" "$work/Pictures/" 2>/dev/null || cp -R "$gallery" "$work/Pictures/"
  gallery=$work/Pictures/$(basename "$gallery")
fi
if [ -z "$gallery" ]; then
  for file in picasso.db picasso.db-wal picasso.db-shm; do
    [ ! -f "$library/$file" ] || cp "$library/$file" "$start/data/"
  done
  [ ! -d "$(dirname "$settings")/themes" ] || cp -R "$(dirname "$settings")/themes" "$start/config/"
fi
native() {
  if [ -n "$exe" ]; then cygpath -am "$1"; else printf '%s\n' "$1"; fi
}

# Exports go to the work folder, so the export picture shows its path, not one in the home
# folder.
python3 - "$settings" "$start/config/settings.json" "$(native "$work/Exports")" <<'PY'
import json, os, sys
source, target, exports = sys.argv[1], sys.argv[2], sys.argv[3]
settings = {}
if source and os.path.exists(source):
    with open(source, encoding="utf-8") as file:
        settings = json.load(file)
settings.update(language="en", theme="light", check_updates=False, kde_colors=False,
                export_folder=exports)
with open(target, "w", encoding="utf-8") as file:
    json.dump(settings, file, indent=2)
PY

# language:folder pairs: the language Picasso shows, and where its pictures go.
languages=("en:$output/en" "zh-Hant:$output/zh-TW")

failed=0
for language in "${languages[@]}"; do
rm -rf "$home"
cp -R "$start" "$home"
python3 - "$home/config/settings.json" "${language%%:*}" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as file:
    settings = json.load(file)
settings["language"] = sys.argv[2]
with open(sys.argv[1], "w", encoding="utf-8") as file:
    json.dump(settings, file, indent=2)
PY
mkdir -p "$work/${language%%:*}"
for pair in "${selected[@]}"; do
  name=${pair%%:*} view=${pair#*:}
  shot=$work/${language%%:*}/$name.png
  log=$work/${language%%:*}-$name.log
  # The gallery is added on the first run only; it is in the library after that.
  open=()
  [ -z "$gallery" ] || [ -f "$home/data/picasso.db" ] || open=("$(native "$gallery")")
  PICASSO_HOME="$(native "$home")" PICASSO_SCREENSHOT="$(native "$shot")" \
    PICASSO_SCREENSHOT_VIEW=$view PICASSO_SCREENSHOT_WIDTH=${PICASSO_SCREENSHOT_WIDTH:-1600} \
    "$bin" "${open[@]+"${open[@]}"}" >"$log" 2>&1 &
  pid=$! deadline=$((SECONDS + 240))
  while kill -0 "$pid" 2>/dev/null && [ "$SECONDS" -lt "$deadline" ]; do
    sleep 0.25
  done
  if kill -0 "$pid" 2>/dev/null; then
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    pid=
    echo "FAILED ${language%%:*} $name: Picasso was still running after 4 minutes" >&2
    cat "$log" >&2
    failed=1
    continue
  fi
  status=0
  wait "$pid" || status=$?
  pid=
  if [ "$status" -ne 0 ] || [ ! -s "$shot" ]; then
    echo "FAILED ${language%%:*} $name (exit $status):" >&2
    cat "$log" >&2
    failed=1
  fi
done
done
[ "$failed" -eq 0 ] || exit 1

# The pictures in docs/images change only once every one asked for was taken.
for language in "${languages[@]}"; do
  folder=${language#*:}
  mkdir -p "$folder"
  for pair in "${selected[@]}"; do
    name=${pair%%:*}
    mv -f "$work/${language%%:*}/$name.png" "$folder/$name.png"
    echo "$folder/$name.png"
  done
done
