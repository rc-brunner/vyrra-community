# iPhone 15 Plus keyboard comparison

Version 1.0.3 build 37 retains the [portrait geometry and control behavior measured in build 36](iphone-keyboard-build-36.md). It also matches the reference’s resting colors in both appearances, adjusts the sizes of Shift, Delete, Return and the page label, and avoids showing a tinted letter face underneath an enlarged character.

[Watch the control presses in light and dark](evidence/keyboard-feel-37/iphone-15-plus-controls.mp4) · [Compare portrait screenshots](evidence/keyboard-feel-37/iphone-15-plus-portrait.png)

## What the tests check

| Interaction | Expected result on the 15 Plus |
| --- | --- |
| Space and Return | Pressed shade appears in place. A single space or newline appears on release. |
| Delete | A quick tap removes one character. Holding 0.95 s removes five characters in the fixed test. Lifting stops repeat. |
| Sustained Delete | With the 96-character test sample, both keyboards leave 65 characters after a 2.7 s hold. Repeats advance to word groups. |
| Hold Space and drag left 45 pt | The next letter is inserted nine places back in the same sample. No extra space appears. |
| Shift and page switching | A Shift-to-letter slide makes one capital. Sliding 123 to a number inserts one digit. Tapping 123 and ABC changes pages. |
| Portrait geometry | Key faces start 639, 695, 751 and 807 pt from the top of the 430 × 932 pt display. Each face is 45 pt tall. |
| Light and dark appearance | Original screenshots have matching dominant face and tray colors. In dark mode these are RGB 61/61/61 and 23/23/23. At Standard size the tested control glyph dimensions are within one point of Apple’s. |

The geometry and color comparisons use the installed Vyrra extension and Apple’s keyboard in the same blank simulator editor on iOS 26.5. The physical iPhone 15 Plus runs a separate comparison app that embeds the production keyboard and uses Apple’s system keyboard in the same editor. No personal app, text, microphone, keyboard list or installed Vyrra data is used. The video presents paired gestures at their captured speed, aligned to the first visible press. It cannot measure physical touch-to-display latency.

The default on controls is the in-place press. **Enlarge Control Keys** is available in the app’s keyboard appearance settings. The evidence covers the English Standard layout in this editor. Other layouts and host text engines can differ.
