#!/bin/sh
set -eu
src=$(CDPATH='' cd "$(dirname "$0")" && pwd)
dest="$HOME/.local/share/flow-sdk"
mkdir -p "$dest"
if [ "$src" != "$dest" ]; then
    cp -R "$src/." "$dest/"
fi
chmod +x "$dest/bin/flow" "$dest/bin/flowvm" "$dest/bin/flowpkg"
case "${SHELL:-}" in
  */zsh) profile="$HOME/.zshrc";;
  */bash) profile="$HOME/.bashrc";;
  *) profile="$HOME/.profile";;
esac
entry='export PATH="$HOME/.local/share/flow-sdk/bin:$PATH"'
if ! grep -Fxq "$entry" "$profile" 2>/dev/null; then
    printf '\n%s\n' "$entry" >> "$profile"
fi
echo "Installed in $dest. Open a new shell to use flow."
