# Portrait typing and control feedback

Build 36 keeps letter previews and gives each control a visible in-place press. The whole key changes shade at touch-down. Releasing or sliding away restores it. An optional **Enlarge Control Keys** setting adds a small symbol above the key. Existing installations keep the in-place style. Keyboard settings never change the spoken label or the action of Space, Delete, Shift, Return or the input-mode switcher.

## Measurements

These are visible faces from full-resolution screenshots of the installed English keyboard in a blank test editor at Standard size. They are measured from the top of the portrait display in points. The result depends on the host, the OS version and the selected size.

| Reference | Four row tops on both keyboards | Apple face heights | Vyrra face heights |
| --- | --- | --- | --- |
| iPhone 15 Plus, iOS 26.5 | 639, 695, 751, 807 | 45, 45, 45, 45 | 45, 45, 45, 45 |
| iPhone 17 Pro, iOS 27.0 simulator | 598, 652, 706, 760 | 43, 43, 43, 43 | 43, 43, 43, 39 |

The last row stops at the keyboard extension’s available bottom edge on iOS 27. The space above its visible face remains usable for touch. Vyrra leaves the operating system’s keyboard switcher and microphone alone.

[Portrait screenshots](evidence/keyboard-feel-36/iphone-portrait-build-36.png) · [Control press frames](evidence/keyboard-feel-36/iphone-control-press-build-36.png) · [Six-second recording](evidence/keyboard-feel-36/iphone-control-press-build-36.mp4)

## Input behavior

- Space and Return commit on release. Holding Space changes the surface into a trackpad and suppresses the space. A horizontal slide uses five points per cursor step.
- Delete gives visual feedback immediately. A tap shorter than 100 ms commits on release. Holding commits the first deletion after approximately 100 ms, repeats after another 500 ms, and then deletes one character every 100 ms. After twenty character repeats it deletes word groups every 350 ms. Lifting, cancelling, leaving the key, changing editors or dismissing the keyboard stops the timers.
- Word deletion uses at most 64 preceding characters from the current editor. It avoids crossing a line boundary during a group and falls back to one ordinary delete when the host withholds context or has a selection.
- Shift shows its selected state immediately. Holding Shift for another letter capitalizes it. Pressing 123 reveals the number page on touch-down. It stays possible to slide to one number and return to letters. A stationary press keeps the same highlight as the page changes.
- The press feedback or symbol never captures touches or changes the text. Pressed state remains independent for overlapping fingers. Normal letters, digits and punctuation retain their character previews. The globe keeps UIKit’s input-mode picker.
- None of these actions start dictation, make network requests or log text. The QA apps use a synthetic editor and fixed samples.

On a physical iPhone 15 Plus, holding Delete for 0.95 s removed five characters on both keyboards. A 45 pt left drag while holding Space put the next letter nine places back on both. The device ran a separate blank comparison app, leaving the installed Vyrra app and enabled keyboards unchanged. The pixel measurements above come from installed-extension simulator captures.

These measurements cover English QWERTY on the stated configurations. Host text wrapping, predictive text, QuickPath and other Apple keyboards are outside this comparison.
