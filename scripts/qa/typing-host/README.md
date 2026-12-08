# Test the iPhone keyboard in another app

This disposable app has one blank UIKit editor. It saves no text. The Apple reference launch explicitly disallows third-party keyboards. The extension launch uses the actual installed Vyrra keyboard. A colored square in the editor changes when the text view reports an edit. Screen recordings can use that square to align on the first frame showing the host edit.

Install the Vyrra build on a dedicated simulator and enable its keyboard. Select Vyrra there before running the suite. With XcodeGen installed, copy this folder into a temporary directory and run `xcodegen generate` there. Substitute the simulator's identifier for `$UDID`.

```sh
xcodebuild -project TypingCheck.xcodeproj -scheme TypingCheck \
  -destination "platform=iOS Simulator,id=$UDID" \
  -collect-test-diagnostics never -parallel-testing-enabled NO test
```

A paired test compares all three row spacings against Apple on the same simulator in portrait and landscape, allowing for display pixel rounding. The reference tests press G, Q, P and G and compare the editor with the expected output in portrait and landscape. They attach a still and report the English keys’ accessibility frames. Apple exposes touch regions in those frames. Compare visible key faces from the stills separately. The gesture tests hold E and slide one column, slide from Shift for a capital, and slide from 123 for a single digit. A separate test checks the corner of Space, sliding to a neighbor and cancellation above the keyboard. The test corpus consists entirely of fixed strings. Use the [A/B editor](../keyboard-compare/README.md) for a manual comparison that leaves the device’s enabled keyboards untouched.
