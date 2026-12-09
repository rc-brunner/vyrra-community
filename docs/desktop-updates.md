# Desktop updates

Starting with 0.2.0, Vyrra Desktop for Apple silicon Macs updates itself. When a new version is out, **Update available** appears in the sidebar. One click downloads it, checks its signature, installs it and reopens Vyrra. **Settings → Updates** shows the installed version, the release notes and a **Check now** button.

Vyrra never installs anything without your click. It won't restart while it is taking meeting notes, dictating, writing notes or downloading a model. If one of those starts while an update downloads, the update installs and Vyrra asks you to restart when you're done.

## What the update check sends

While Vyrra is open, it checks about twice a day by downloading one small file from GitHub: [`updates/desktop/latest.json`](https://raw.githubusercontent.com/rc-brunner/vyrra-community/main/updates/desktop/latest.json). The file names the latest version and where to download it. The request has no account, device ID, notes, audio or app version in it. GitHub receives ordinary connection information, such as your IP address and the user agent `tauri-plugin-updater`. When you update, the app is downloaded from the matching [GitHub release](https://github.com/rc-brunner/vyrra-community/releases).

To stop the automatic checks, turn off **Check for updates automatically** in **Settings → Updates**. **Check now** and the Releases page still work.

## How updates are verified

Each update archive is signed with the project's update key. The app holds the matching public key and won't install an archive whose signature doesn't verify. The app inside the archive is signed with the Runner Concepts Developer ID and notarized by Apple, as is the app in the first-install download.

## Upgrading from 0.1

Versions before 0.2.0 can't update themselves. Download the current version once from [Releases](https://github.com/rc-brunner/vyrra-community/releases), quit Vyrra and replace the app in Applications. After that, updates take one click.

## First launch on a Mac

A fresh macOS data folder starts guided setup. The existing speech-model installer downloads or imports and verifies the model after the user chooses an option. Setup opens the system microphone prompt only when requested. Recording starts after the user chooses Dictate. A local marker persists completed or deferred setup across relaunches. Existing workspaces open directly to the app.

Before promoting a release, mount the downloaded disk image on a clean Mac, copy Vyrra to Applications, and run through setup. Check that deferring setup opens Dictate and that an upgrade preserves the previous workspace.

## Other platforms

The Linux and Windows apps don't check for updates. **Settings → Updates** links to the Releases page, where new versions are published.

## Publishing an update

Maintainers publish a macOS update in this order:

1. Bump the version in `apps/desktop/src-tauri/tauri.conf.json`, `apps/desktop/src-tauri/Cargo.toml` and `apps/desktop/package.json`.
2. Build the app, sign it with the Developer ID, then notarize and staple it.
3. Package the stapled app with `scripts/package-macos-dmg.sh "<path>/Vyrra Desktop.app" <output-directory> <notarytool-profile>`. The script creates `Vyrra-macOS-Apple-Silicon.dmg`, signs the image with the Runner Concepts Developer ID, notarizes and staples it, and verifies the mounted app and Applications link. Omitting the profile makes a local test image only.
4. Archive the stapled app with its bundle folder at the top: `COPYFILE_DISABLE=1 tar -czf Vyrra-Desktop-macOS-Apple-Silicon.app.tar.gz -C <folder> "Vyrra Desktop.app"`.
5. Sign the archive with `tauri signer sign` and the update key.
6. Attach the DMG, the archive, its `.sig` file and the SHA-256 checksums to a `macos-v<version>` release. Check the DMG from a signed-out download before linking to it from vyrra.ai.
7. Commit the new `updates/desktop/latest.json` to `main`. Set its version, notes and date, the `darwin-aarch64` download URL, and the contents of the `.sig` file. Apps see the update from then on.

Test the archive with a local build before publishing. An archive that fails to install can strand users on the old version until they download a fixed one by hand.
