#!/bin/bash
set -euo pipefail

if [[ $# -lt 2 || $# -gt 3 || ( $# -eq 3 && -z $3 ) ]]; then
  echo "Usage: $0 <signed Vyrra Desktop.app> <output directory> [notarytool profile]" >&2
  exit 2
fi

app=$1
output_dir=$2
notary_profile=${3:-}
identity="Developer ID Application: Runner Concepts LLC (ZCF5526XB6)"
developer_requirement='anchor apple generic and certificate leaf[subject.OU] = "ZCF5526XB6" and certificate leaf[field.1.2.840.113635.100.6.1.13] exists'
app_requirement="identifier \"com.runnerconcepts.vyrra.desktop\" and $developer_requirement"
name="Vyrra-macOS-Apple-Silicon"
if [[ -z $notary_profile ]]; then
  name="$name-preview"
elif ! /usr/bin/security find-identity -v -p codesigning | /usr/bin/grep -Fq "\"$identity\""; then
  echo "The Runner Concepts Developer ID Application signing identity is required." >&2
  exit 1
fi
destination="$output_dir/$name.dmg"
if [[ -e $destination ]]; then
  echo "An installer already exists at $destination" >&2
  exit 1
fi

/usr/bin/codesign --verify --deep --strict -R "=$app_requirement" "$app"
/usr/bin/xcrun stapler validate "$app"
executable=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")
[[ $(/usr/bin/lipo -archs "$app/Contents/MacOS/$executable") == arm64 ]]

stage=$(/usr/bin/mktemp -d -t vyrra-dmg)
mount="$stage/mounted"
attached=false
cleanup() {
  if $attached; then
    /usr/bin/hdiutil detach -quiet "$mount" || return
  fi
  /bin/rm -rf -- "$stage"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
/bin/mkdir "$stage/source" "$mount"
/usr/bin/ditto "$app" "$stage/source/Vyrra Desktop.app"
/bin/ln -s /Applications "$stage/source/Applications"

dmg="$stage/$name.dmg"
/usr/bin/hdiutil create -quiet -srcfolder "$stage/source" \
  -volname "Vyrra Desktop" -fs HFS+ -format UDZO "$dmg"

if [[ -n $notary_profile ]]; then
  /usr/bin/codesign --sign "$identity" --timestamp --identifier com.runnerconcepts.vyrra.desktop.dmg "$dmg"
  /usr/bin/xcrun notarytool submit "$dmg" --keychain-profile "$notary_profile" --wait
  /usr/bin/xcrun stapler staple "$dmg"
  /usr/bin/xcrun stapler validate "$dmg"
  /usr/bin/codesign --verify --strict -R "=$developer_requirement" "$dmg"
  /usr/sbin/spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
fi

/usr/bin/hdiutil verify -quiet "$dmg"
/usr/bin/hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mount" "$dmg"
attached=true
[[ $(/usr/bin/readlink "$mount/Applications") == /Applications ]]
/usr/bin/codesign --verify --deep --strict -R "=$app_requirement" "$mount/Vyrra Desktop.app"
/usr/bin/xcrun stapler validate "$mount/Vyrra Desktop.app"
/usr/bin/hdiutil detach -quiet "$mount"
attached=false

/bin/mkdir -p "$output_dir"
/bin/mv -n "$dmg" "$destination"
[[ ! -e $dmg ]]
/usr/bin/shasum -a 256 "$destination"
if [[ -z $notary_profile ]]; then
  echo "Local preview. The disk image still needs signing and notarization before publication."
fi
