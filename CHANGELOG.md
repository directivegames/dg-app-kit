# Changelog

## Unreleased

## 0.1.0 (2026-12-11)

- `dg-update`: updates from GitHub releases for Windows (Inno Setup), macOS (disk image, swapped in at restart) and Linux (`install.sh`), with checksums checked on download and again before install, https only, and typed errors. Moved from grit, periscope and model-viewer.
- `dg-dist`: `cargo xtask dist` with staging, Windows signing, Inno Setup, the macOS disk image, Developer ID signing and notarization, the Linux tarball and third-party notices.
- GitHub Actions: `apple-signing`, `inno-setup`, `check-version` and `publish-release`.
