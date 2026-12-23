#!/bin/sh
set -eu
src=$(CDPATH='' cd "$(dirname "$0")" && pwd)
dest="${PREFIX:-$HOME/.local/share/flow-sdk}"
case "${SHELL:-}" in
  */zsh) profile="$HOME/.zshrc";;
  */bash) profile="$HOME/.bashrc";;
  *) profile="$HOME/.profile";;
esac
entry="export PATH=\"$dest/bin:\$PATH\""
if [ "${1:-}" = "--uninstall" ]; then
    rm -rf "$dest"
    if [ -f "$profile" ]; then
        tmp="$profile.flow-uninstall.tmp"
        grep -Fv "$entry" "$profile" > "$tmp" || true
        mv "$tmp" "$profile"
    fi
    echo "Uninstalled Flow SDK from $dest."
    exit 0
fi
mkdir -p "$dest"
if [ "$src" != "$dest" ]; then
    cp -R "$src/." "$dest/"
fi
chmod +x "$dest/bin/flow" "$dest/bin/flowvm" "$dest/bin/flowpkg"
if [ -f "$dest/verify.sh" ]; then
    chmod +x "$dest/verify.sh"
fi
if ! grep -Fxq "$entry" "$profile" 2>/dev/null; then
    printf '\n%s\n' "$entry" >> "$profile"
fi
echo "Installed in $dest. Open a new shell to use flow."
