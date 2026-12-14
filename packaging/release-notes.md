Native Toggl Track client for Linux with a refreshed interface, system tray, close-to-tray, and show/hide and timer commands.

## Install
Download and extract the Linux x86_64 .tar.gz archive, open a terminal in the extracted folder, and run:

```sh
sh install.sh
```

Open **Toggl Tracker** from the application menu. Installation is per user and requires no administrator privileges.

Requires a 64-bit x86 Linux desktop with glibc 2.39 or newer (Ubuntu 24.04 or newer). Tray features require a StatusNotifierItem/AppIndicator host. GNOME may require the AppIndicator extension. Desktop shortcut bindings are optional and configured in desktop settings.

The archive includes the executable, launcher, icon, installer, README, and MIT license. SHA256SUMS provides download checksums.

Live Toggl API integration tests require account credentials and were not run for this release.
