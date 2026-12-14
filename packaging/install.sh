#!/bin/sh
set -eu
package_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
binary="$HOME/.local/bin/toggl-tracker"
install -Dm755 "$package_dir/toggl-tracker" "$binary"
install -Dm644 "$package_dir/icon.png" "$data_dir/icons/hicolor/600x600/apps/toggl-tracker.png"
mkdir -p "$data_dir/applications"
sed "s|^Exec=toggl-tracker|Exec=\"$binary\"|" "$package_dir/toggl-tracker.desktop" > "$data_dir/applications/toggl-tracker.desktop"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$data_dir/applications"
fi
printf 'Installed Toggl Tracker. Open it from your application menu.\n'
