# Vyrra

**Free, open-source dictation and AI meeting notes that run on your device.** Like Wispr Flow and Granola, without the subscription, the word cap or sending your audio to the cloud.

**[Download Vyrra for your device](https://vyrra.ai/download/)** · Mac, Windows, Ubuntu, iPhone, Android and all supported desktop models.

- **Dictate into other apps.** On a Mac, hold a shortcut, speak, and Vyrra types the text at your cursor. Whisper runs on your Mac. When an app can’t take the text, the transcript is there to copy. On Linux, copy transcripts from the library. On iPhone and Android, Vyrra is a voice keyboard.
- **Meeting notes without a bot.** On a Mac, press **Start notes** during a Zoom, Google Meet, Teams or Slack call, or a call in your browser. Vyrra transcribes you and the other people on the call as they speak, and your own notes sit next to the transcript. After **Stop**, an optional on-device writing model writes a summary, decisions and action items when you ask for them, and answers questions about the meeting.
- **No account, no subscription, no word limit.** Apache-2.0.
- **One-click updates** on the Mac from 0.2.0.

| | Vyrra | Wispr Flow | Granola |
| --- | --- | --- | --- |
| Where speech is processed | On your device | In the cloud | In the cloud |
| Free use | No word cap or history limit | 2,000 words a week on desktop, then slower; blocked at 5,000 | 30 days of meeting history |
| Open source | Yes, Apache-2.0 | No | No |

Competitor details checked in December 2026: [Wispr Flow plans](https://docs.wisprflow.ai/articles/9559327591-flow-plans-and-what-s-included), [Wispr Flow security](https://docs.wisprflow.ai/articles/3467817258-security-and-compliance-faq), [Granola pricing](https://www.granola.ai/pricing) and [Granola on privacy](https://www.granola.ai/blog/ai-notetaker-privacy-compliance-soc2-gdpr).

## Downloads

[All installers, model files and first-run instructions](https://vyrra.ai/download/).

| Platform | Public download |
| --- | --- |
| iPhone | [App Store](https://apps.apple.com/app/id6793320385) |
| Android 12 and later | [Google Play](https://play.google.com/store/apps/details?id=com.runnerconcepts.vyrra) or [signed APK preview](https://github.com/rc-brunner/vyrra-community/releases/download/android-v0.1.0-alpha01/Vyrra-Android.apk) |
| Apple silicon Mac, macOS 13 and later | [Notarized Mac download and setup](https://vyrra.ai/download/#mac) |
| Windows, Intel or AMD 64-bit | [Get from Microsoft Store](https://apps.microsoft.com/detail/9NJDX7FRJ1SC) or [standalone EXE and signing information](https://vyrra.ai/download/#windows) |
| Ubuntu 24.04, Intel or AMD 64-bit | [Ubuntu desktop download (.deb)](https://vyrra.ai/download/#ubuntu) |

On iPhone and desktop, install the speech model once to dictate on your device. Android uses the phone’s on-device speech recognizer and needs a supported language pack.

The Mac app updates itself from 0.2.0 on: choose **Update available** in the sidebar when it appears. If you have 0.1, download the current version once. Keep **Vyrra Desktop** in your Applications folder and open it from there, so it can replace itself when it updates. [How desktop updates work](docs/desktop-updates.md). If you install the direct Android APK, use GitHub for updates. The Google Play edition uses a different signing certificate. On Linux, copy transcripts from the library. See the [Ubuntu download and installation instructions](https://vyrra.ai/download/#ubuntu).

## Feedback

[Browse feature requests and vote](https://vyrra.ai/feedback/), [report a bug](https://github.com/rc-brunner/vyrra-community/issues/new?template=bug-report.yml), or email [support@vyrra.ai](mailto:support@vyrra.ai) privately. Use made-up examples in public reports.

## Desktop

The desktop app includes a microphone, push-to-talk and hands-free shortcuts, WAV import, a personal dictionary, spoken snippets, and an editable local transcript library. Allow macOS microphone access for dictation and Accessibility access for insertion into other apps. A transcript remains available to copy when insertion is unavailable.

**Models** in the sidebar offers ten Whisper speech models and the optional Qwen writing model. It is in the Mac app from 0.2.0 and in the source. [Model downloads and desktop controls](docs/desktop-interactions.md).

Read how the Windows app handles audio, saved transcripts, model downloads and optional meeting participants in [Windows privacy](docs/windows-privacy.md).

## Meetings and feedback

On a Mac, choose **Start notes** to take notes on a call, with no bot to invite. Vyrra transcribes your microphone and your Mac’s audio as the call goes, and you type your own notes alongside. Choose **Stop** to finish the transcript. The local writing model drafts AI notes when you ask, or after every note if you turn that on, and answers questions about the meeting. You can also open an accepted calendar call locally, or schedule a named participant on your own Attendee server. Choose a participant picture under **Settings → Meetings**. Core dictation stays free and uncapped. See the setup and platform limits in the [meeting guide](docs/meetings.md).

**Settings → Dictation** offers Studio latch, Classic, Soft click, Felt thud, Porcelain and Off, with a preview of both cues. Desktop panel sounds are optional. The iPhone sound picker is in Style and Profile.

## Build from source

### Desktop

Install Node as specified in `.node-version`, pnpm 10.14.0, the Rust toolchain in `rust-toolchain.toml`, CMake 3.19 or later, Clang, and the platform prerequisites for Tauri 2. From the repository root, run `pnpm install --frozen-lockfile` followed by `pnpm dev`. On first use, choose **Download speech model** or select the verified multilingual Whisper base file. The first download is approximately 148 MB.

### iPhone

Open `iphone/Vyrra.xcodeproj` in Xcode, select the **Vyrra** scheme and run on an iPhone simulator. On a physical device, select your own development team and use bundle and shared App Group identifiers registered to that team across all three targets. The source includes the keyboard extension, Live Activity and tests. The App Store release and this source tree can move at different speeds.

## License

Runner Concepts releases the Vyrra source under Apache-2.0. See LICENSE and NOTICE for details.
