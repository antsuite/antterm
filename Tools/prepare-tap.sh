#!/bin/bash
# Prepara una copia local para publicar en antsuite/homebrew-tap.
set -euo pipefail
cd "$(dirname "$0")/.."
dest=build/homebrew-tap
mkdir -p "$dest"
cp -R Tools/tap/. "$dest/"
cp Tools/distribution.py "$dest/"
gh api --paginate --slurp repos/antsuite/antterm/releases |
  python3 "$dest/distribution.py" --cask "$dest/Casks/antterm.rb"
ruby -c "$dest/Casks/antterm.rb"
