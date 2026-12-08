# iPhone keyboard feel

[Build 38 on the iPhone 15 Plus](iphone-keyboard-build-38.md) includes the filled Delete icon, temporary letter and punctuation slides, and a return to letters after typing an apostrophe. [Watch Apple and Vyrra side by side](evidence/keyboard-feel-38/iphone-15-plus-controls.mp4).

[Build 37 on the iPhone 15 Plus](iphone-keyboard-build-37.md) shows the in-place press and keyboard colors in light and dark. [Watch the recording](evidence/keyboard-feel-37/iphone-15-plus-controls.mp4).

Read the [build 36 control and geometry measurements](iphone-keyboard-build-36.md) and watch the [control presses side by side](evidence/keyboard-feel-36/iphone-control-press-build-36.mp4). Space, Delete, Return and Shift change shade in place by default. The top of every portrait row now aligns on both measured simulators.

Build 34 was compared with Apple’s English (US) keyboard in the same empty UIKit editor. The gesture sequence used a real text view and the installed extension, with no microphone, account or personal typing. [Watch the matched keypress](evidence/iphone-keyboard-comparison.mp4) or [open the still](evidence/iphone-keyboard-comparison.png).

## Build 35 on iPhone 15 Plus

The iPhone 15 Plus changes its landscape key spacing between system versions. In default size, build 35 puts the rows 35.25 points apart on iOS 26 and 40 points apart on iOS 27. Portrait spacing remains 56 points on that phone. The keypress motion from build 34 is unchanged. [Watch a letter press in build 35 alongside Apple’s](evidence/iphone-build-35-keypress.mp4).

A blank UIKit editor compared the installed extension with Apple’s US English keyboard. All three row intervals passed the paired comparison in portrait and landscape on the iPhone 15 Plus at iOS 26.5 and 27.0, and on the iPhone 17 Pro and Pro Max at iOS 26.4. The test allows 0.75 points for independent pixel rounding. On the iPhone 15 Plus at iOS 26.5 in landscape, the visible top and bottom of each of the four rows also lined up to the same screen pixel. The portrait key faces on that device were about one point taller in Vyrra.

[Compare the two keyboards in landscape](evidence/iphone-15-plus-landscape.png). The capture uses the same screen coordinates and scale for both. The app test suites passed 153 XCTest cases and 41 Swift Testing cases on each iPhone 15 Plus simulator. The separate host tests also check accent selection, Shift and number drags, ordinary typing and cancellation. These are simulator results.

Two additional tests passed on a physical iPhone 15 Plus running iOS 26.5.2. The first typed across switches between Apple and Vyrra and verified the editor contained “aasdg”. The second entered “èG1g” independently in each mode using an accent hold, Shift drag, number drag and tap. The device used the isolated comparison app with Vyrra’s production key views and a private blank field. The installed keyboard extension was exercised separately on simulators. These checks verify input and gestures. They do not measure finger-to-display latency or the subjective feel of haptics.

## What happens under your finger

| Gesture | Result |
| --- | --- |
| Touch a letter | The letter and the enlarged head form one opaque key. The stem stays over the pressed face, including at either edge. The underlying letter is covered. |
| Slide to a neighbor, then lift | The preview follows the chosen key. Lifting inserts it once. Sliding out of the typing surface cancels. The preview can linger for 40 ms and then clears in one frame. The visual hold adds no delay to ordinary text insertion. |
| Overlap two thumbs | Letters, Space and Return follow touch-down order. A cancelled touch is omitted. Host-field changes and keyboard dismissal discard pending input. |
| Drag from Shift or 123 | Shift produces a single capital. Dragging from 123 produces one symbol or digit and returns to letters. Tapping 123 keeps the number page open. |
| Hold an accented letter | A local set of common Latin alternates appears. Slide to choose, then lift. The same choices are available as VoiceOver custom actions. |
| Hold Space or Delete | Hold Space to scrub the caret. Hold Delete to repeat deletion. Lifting stops the action. |
| Change feedback | In Vyrra’s keyboard settings, Character Preview starts on and Typing Haptics starts off. Typing Haptics also requires Vyrra’s main Haptic Feedback setting. The keyboard uses the public system input-click API. VoiceOver suppresses the visual popup and the optional Vyrra key impact. Reduce Motion removes the release hold. |

## What was measured

| Same-device check | Apple | Vyrra build 34 |
| --- | --- | --- |
| Row center spacing, iPhone 17 Pro Max, iOS 26.4, portrait | 56 pt | 56 pt (build 33 was 54 pt) |
| Row center spacing, iPhone 17 Pro, iOS 27.0, portrait | 54 pt | 54 pt |
| Row center spacing, same Pro in landscape | 40 pt | 40 pt |
| Top of the enlarged G, Pro Max portrait, measured in the screen recording | y = 650 pt | y = 650 pt (build 33 was 673 pt) |
| Single G tap, last captured frame still showing the cap after the editor changed | about 30 ms | about 30 ms |
| Hold E and slide one key, drag Shift to G, drag 123 to the 1 position, tap G | èG1g | èG1g |

The film shows one recorded press per keyboard at its original speed, aligned at the editor’s first visible change and replayed three times. Video timing is quantized to captured frames. It does not measure finger-to-display latency. XCTest reports Apple’s whole touch region and Vyrra’s visible key face as accessibility frames, so their raw frame widths are not directly comparable. Before build 36, the top row sat roughly 10 points higher on the smaller portrait simulator. The build 36 measurement is linked above. Top-row previews stay inside the extension’s allotted area. The voice button remains at left while typing and the listening wave stays centered.

[Apple’s custom keyboard documentation](https://developer.apple.com/documentation/uikit/creating-a-custom-keyboard) describes the text proxy and the behaviors an extension supplies. Vyrra uses its own fixed key geometry, accent list and optional tactile feedback. Apple’s QuickPath, predictive corrections, language layouts and Taptic response are not reproduced. Hold the iPhone’s globe key and choose Apple’s keyboard when those features are needed.

Run the [host integration tests](../scripts/qa/typing-host/README.md) for real extension behavior. The [standalone comparison app](../scripts/qa/keyboard-compare/README.md) lets someone compare both keysets by hand in a blank field without modifying their installed keyboard list. Automated tests cannot judge physical hand-feel.
