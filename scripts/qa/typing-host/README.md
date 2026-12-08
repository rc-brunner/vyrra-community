# Test the iPhone keyboard in another app

This disposable app has one blank UIKit editor. It saves no text. The Apple reference launch explicitly disallows third-party keyboards. The extension launch uses the actual installed Vyrra keyboard. A colored square in the editor changes when the text view reports an edit. Screen recordings can use that square to align on the first frame showing the host edit.

Install the Vyrra build on a dedicated simulator and enable its keyboard. Select Vyrra there before running the suite. With XcodeGen installed, copy this folder into a temporary directory and run `xcodegen generate` there. Substitute the simulator's identifier for `$UDID`.

```sh
xcodebuild -project TypingCheck.xcodeproj -scheme TypingCheck \
  -destination "platform=iOS Simulator,id=$UDID" \
  -collect-test-diagnostics never -parallel-testing-enabled NO test
```

A paired test compares all three row spacings against Apple on the same simulator in portrait and landscape, allowing for display pixel rounding. The reference tests press G, Q, P and G and compare the editor with the expected output in portrait and landscape. They attach a still and report the English keys’ accessibility frames. Apple exposes touch regions in those frames. Compare visible key faces from the stills separately. The gesture tests hold E and slide one column, slide from Shift for a capital, and slide from 123 for a single digit. A separate test checks the corner of Space, sliding to a neighbor and cancellation above the keyboard. The test corpus consists entirely of fixed strings. Use the [A/B editor](../keyboard-compare/README.md) for a manual comparison that leaves the device’s enabled keyboards untouched.

## Portrait faces and control presses

Use a light, Standard-size English keyboard in both runs. The Controls tests press G, Space, Delete, Return, Shift, 123, 1 and ABC at touch coordinates. They verify edits in the actual host field. The test marker timestamps the actions in a screen recording. ControlTiming records elapsed time and the remaining character count for a fixed sample. Only the throwaway test editor has these markers.

Export the Controls attachments and measure the original screenshot pixels. The verifier requires Pillow. It checks all four row tops and heights. The iOS 27 system keyboard switcher leaves the extension four fewer points at the bottom.

```sh
xcrun xcresulttool export attachments --path Typing.xcresult --output-path portrait-shots
python3 verify-portrait.py portrait-shots --profile 15-plus-26
# For an iPhone 17 Pro running iOS 27 use --profile 17-pro-27.
```

Build 37 also verifies resting face and tray pixels plus Shift, Delete, Return and 123 ink bounds on the 15 Plus. Add `--theme dark` for dark captures. Use `--geometry-only` to read earlier builds without applying the color and icon checks.

## Number, punctuation and quotation keys

On the iPhone 15 Plus portrait simulator, `SymbolInventory` taps all 50 character positions on the two symbol pages in the same editor with Apple and Vyrra. It compares both the inserted text and the page after release. `ControlPages` checks temporary page switches with a drag and attaches screenshots of the two layouts. `QuoteContexts` checks 15 writing contexts, including a contraction, an empty field, explicit straight quotes, and a URL field. All input is synthetic.
