#!/bin/sh
# Installs hello into <prefix>/lib/hello (default ~/.local, or /usr/local as
# root), with uninstall.sh beside it: how dg-update tells an installed copy.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
if [ "$(id -u)" = 0 ]; then prefix=/usr/local; else prefix="$HOME/.local"; fi
if [ "${1:-}" = --prefix ]; then prefix="$2"; fi
dir="$prefix/lib/hello"
mkdir -p "$dir" "$prefix/bin"
cp "$here/hello" "$dir/hello.new"
mv "$dir/hello.new" "$dir/hello"
cat > "$dir/uninstall.sh" <<UNINSTALL
#!/bin/sh
rm -rf "$dir" "$prefix/bin/hello"
UNINSTALL
chmod +x "$dir/hello" "$dir/uninstall.sh"
ln -sf "$dir/hello" "$prefix/bin/hello"
echo "installed hello in $dir"
