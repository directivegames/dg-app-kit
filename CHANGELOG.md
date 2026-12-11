# Changelog

## Unreleased

- `dg-update`: `Updater`, the update offer every app shows the same way. It checks at start and every `recheck` without showing it, says what a check the user asked for found, downloads on Update and installs on Restart to update, and says what each step shows and which buttons it has.
- `dg-ui`, a new crate for the GPUI apps: the shared colour themes (`theme`, with GitHub Dark as the dark theme) and the update offer as a status-bar line (`update`), with a `CheckForUpdates` action for menus.

## 0.1.0 (2026-12-11)

- `dg-update`: updates from GitHub releases for Windows (Inno Setup), macOS (disk image, swapped in at restart) and Linux (`install.sh`), with checksums checked on download and again before install, https only, and typed errors. Moved from grit, periscope and model-viewer.
- `dg-dist`: `cargo xtask dist` with staging, Windows signing, Inno Setup, the macOS disk image, Developer ID signing and notarization, the Linux tarball and third-party notices.
- GitHub Actions: `apple-signing`, `inno-setup`, `check-version` and `publish-release`.
