#!/bin/sh
# Builds target/macos/Hello.app for Apple silicon, signed with
# $SIGN_IDENTITY (default ad hoc). cargo xtask dist runs it with HELLO_DIST.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
cargo build --release --locked -p hello --target aarch64-apple-darwin
app=target/macos/Hello.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp target/aarch64-apple-darwin/release/hello "$app/Contents/MacOS/hello"
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
sed "s/@VERSION@/$version/g" platform/macos/Info.plist > "$app/Contents/Info.plist"
identity="${SIGN_IDENTITY:--}"
codesign --force --options runtime --timestamp=none --sign "$identity" "$app"
