# Changelog

## 0.8.0 (2026-12-22)

- `dg-ui`: the update offer for egui apps (`egui_update`), the same as in the GPUI apps. `UpdateStatus` holds the updater, draws the line and does what its buttons say; the app only handles Restart to update. `update_line` draws a line alone, for an app that keeps the `Updater` itself or has a web version. When the bar is too narrow the text is cut short and the buttons stay.
- `dg-ui`: in egui apps the quieter text (`Colors::muted`) is a little stronger, as it was too faint to read in some themes, such as Nord.
- `dg-ui`: the `egui` feature now brings `dg-update`, so an egui app that uses both moves them to this version together.

## 0.7.0 (2026-12-22)

- `dg-ui`: the themes and the theme button for egui apps (`egui_theme` and `egui_theme_button`), with the same 20 themes, the same list and keys, and the same `theme.json` as the GPUI apps. Turn on the `egui` feature and leave out the default ones, which now hold everything for GPUI: `dg-ui = { version = "0.7", default-features = false, features = ["egui"] }`. GPUI apps change nothing. An egui app that has no light theme saved shows GitHub Light.

## 0.6.0 (2026-12-14)

- `dg-ui`: `window`, where the main window opens, the same in every GPUI app: where it was when the app last closed, at that size, and maximized if it was. A place no longer on any screen opens in the middle of the main screen, at its size. `window::bounds` gives the window's options from `window.json` in the app's data folder (it takes what the app saved before, to carry it over), and `window::keep` saves the place once the window stops moving, and when the app quits.
- `inno-setup` action: builds with Inno Setup 6.7.4 or later, downloaded from Inno Setup's GitHub release and checked by its SHA-256, since Chocolatey's package stops at 6.7.1. It replaces an older copy on the runner. `version` is now the lowest version to accept, and sets `ISCC`. Before 6.7.4, an admin Setup passed Windows' RedirectionGuard on to the app it started after an update, so the app could not follow links or junctions the user made.

## 0.5.0 (2026-12-12)

- `dg-ui`: `zoom`, the size of the whole UI, the same in every GPUI app: Ctrl (Cmd on macOS) with +, = or Shift+= makes it larger, with − smaller, and with 0 puts it back to 100%, in 10% steps from 60% to 200%. `zoom::init` binds the keys and handles them in every window, and keeps the size in `zoom.json` in the app's data folder (it takes what the app saved before, to carry it over). `zoom::upx` sizes an app's own fixed lengths with it.
- `dg-ui`: `StatusBar` shows the UI size before the theme button when it is not 100%, as a button that puts it back.

## 0.4.0 (2026-12-12)

- `dg-ui`: `status_bar::StatusBar`, the status bar every GPUI app lays out the same: the update offer at the left, the app's own items after it, and the theme button at the right, in the theme's status-bar colours.
- `dg-ui`: `ThemeButton::in_status_bar` sizes the button for the bar and opens its list upwards.

## 0.3.0 (2026-12-12)

- `dg-ui`: `theme_button::ThemeButton`, the palette button and its list of themes from grit, now in every GPUI app: Match the system, then every light and dark theme, which the arrow keys show as they reach it. An app can add sections of its own (grit's skins).
- `dg-ui`: the user's theme choice is kept by dg-ui, in `theme.json` in the app's data folder. `theme::init` replaces `theme::register`; it takes the file and what the app saved before, to carry it over.
- `dg-ui`: a theme change keeps the font sizes, so an app's UI scale stays.

## 0.2.0 (2026-12-11)

- `dg-update`: `Updater`, the update offer every app shows the same way. It checks at start and every `recheck` without showing it, says what a check the user asked for found, downloads on Update and installs on Restart to update, and says what each step shows and which buttons it has.
- `dg-ui`, a new crate for the GPUI apps: the shared colour themes (`theme`, with GitHub Dark as the dark theme) and the update offer as a status-bar line (`update`), with a `CheckForUpdates` action for menus.

## 0.1.0 (2026-12-11)

- `dg-update`: updates from GitHub releases for Windows (Inno Setup), macOS (disk image, swapped in at restart) and Linux (`install.sh`), with checksums checked on download and again before install, https only, and typed errors. Moved from grit, periscope and model-viewer.
- `dg-dist`: `cargo xtask dist` with staging, Windows signing, Inno Setup, the macOS disk image, Developer ID signing and notarization, the Linux tarball and third-party notices.
- GitHub Actions: `apple-signing`, `inno-setup`, `check-version` and `publish-release`.
