# Toggl Linux Client

A native Linux desktop client for Toggl Track, built with Rust and Iced. This fork adds a refreshed timer interface, system tray controls, close-to-tray, and desktop launcher support.

## Download and install

Download the Linux x86_64 archive from [GitHub Releases](https://github.com/florinmindrut/toggl-linux-client/releases/latest), extract it, and run this command inside the extracted folder:

```sh
sh install.sh
```

Open **Toggl Tracker** from your application menu. The installer places the executable in `~/.local/bin` and the launcher and icon in your user application directories. Administrator access is unnecessary.

Requires glibc 2.39 or newer, such as Ubuntu 24.04+, on x86_64. The release includes SHA256 checksums. For older Linux distributions, build from source.

## Features

- Sign in with Toggl email and password.
- Start, stop, edit, duplicate, and delete time entries.
- Select profiles, workspaces, and default projects.
- Readable timer card, activity history, weekly total, and light/dark themes.
- Minimize to tray, restore from tray or launcher, and quit from the tray menu.
- Optional desktop commands for timer and window control.

## Linux desktop integration

On desktops with a StatusNotifierItem tray (such as KDE Plasma or GNOME with an AppIndicator extension), **Minimize to tray** and the window close button keep Toggl Tracker running in the background. Use the tray icon or launch Toggl Tracker again to restore it. The tray menu also has timer controls and a **Quit** action. If the tray is unavailable, the window close button exits the app.

### Application launcher

Build the app and install the executable, icon, and launcher under your user account:

```sh
cargo build --release --locked
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 target/release/toggl-tracker "$HOME/.local/bin/toggl-tracker"
install -Dm644 assets/icon.png "$data_dir/icons/hicolor/600x600/apps/toggl-tracker.png"
install -Dm644 assets/toggl-tracker.desktop "$data_dir/applications/toggl-tracker.desktop"
```

Your desktop session needs `$HOME/.local/bin` on its `PATH` for the application-menu launcher. If needed, log out and back in after enabling this directory. Desktop menus that support launcher actions can also show the window and timer commands.

### Global keyboard shortcuts

Choose the key combinations in your desktop's custom shortcut settings. This works on both X11 and Wayland because the desktop owns the shortcuts. On GNOME, open **Settings → Keyboard → View and Customize Shortcuts → Custom Shortcuts**. On Plasma, open **System Settings → Keyboard → Shortcuts** and add a command or script.

| Action | Command after installing the app | Suggested binding |
| --- | --- | --- |
| Start or stop the timer | `toggl-tracker toggle-timer` | `Ctrl+Alt+Shift+S` |
| Show or hide the window | `toggl-tracker toggle-window` | `Ctrl+Alt+Shift+T` |

For a local build, use the absolute path to the executable in each command. The timer shortcut uses the open profile, selected workspace, default project, and the current timer draft. It works while the main tracker screen is visible or hidden. If sign-in or an editor is open, it brings up the app before changing any timer. Running the show/hide command before opening the tracker launches it.

## Build from source

Install the Rust stable toolchain and your distribution's C build tools, pkg-config, X11, Wayland, and xkbcommon development packages.

```sh
git clone https://github.com/florinmindrut/toggl-linux-client.git
cd toggl-linux-client
cargo build --release --locked
./target/release/toggl-tracker
```

## Validation

The Linux development build and 10 tests passed locally. Tray and launcher behavior was checked on GNOME Wayland and window-close behavior on X11. Live API tests require TEST_EMAIL and TEST_PASSWORD.

## Credits and license

Forked from [sterliakov/toggl](https://github.com/sterliakov/toggl), retaining the original project history and MIT license. This is an independent client with no affiliation with Toggl OÜ.
