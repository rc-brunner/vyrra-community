#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
core="$root/iphone"
[[ -d "$core/VyrraKeyboard" ]] || core="$root/app/Vyrra"
dest="$(mktemp -d "${TMPDIR:-/tmp}/vyrra-keyboard-ab.XXXXXX")"
mkdir -p "$dest/Core"
cp -R "$here/App" "$here/Tests" "$here/project.yml" "$dest/"
cp "$core"/VyrraKeyboard/*.swift "$dest/Core/"
cp -R "$core/VyrraKeyboard/Assets.xcassets" "$dest/Core/"
for file in KeyboardGeometry KeyboardInputPolicy KeyboardSharedStore VyrraSessionPolicy; do
  cp "$core/Vyrra/Shared/$file.swift" "$dest/Core/"
done
(cd "$dest" && xcodegen generate --quiet)
printf '%s\n' "$dest/KeyComparison.xcodeproj"
