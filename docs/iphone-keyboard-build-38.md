# Final iPhone keyboard comparison

Build 38 keeps the [measured 15 Plus key sizing, colors and held-key timing](iphone-keyboard-build-37.md). It finishes the pressed Delete symbol and temporary page-switch gestures. [Watch the paired controls in light and dark mode](evidence/keyboard-feel-38/iphone-15-plus-controls.mp4) or [open the portrait comparison](evidence/keyboard-feel-38/iphone-15-plus-portrait.png).

| Start and gesture | Output in the blank editor | Page after release |
| --- | --- | --- |
| Letters, slide 123 to the first number | `1` | Letters |
| Numbers, slide ABC to Q | `q` | Numbers |
| Numbers, slide #+= to the first alternate symbol | `[` | Numbers |
| Alternate symbols, slide the side page key to the first symbol | `[` | Alternate symbols |

Both keyboards were measured independently in the installed-extension comparison. A stationary tap latches a new page. The visible page change supplies feedback. The [number and alternate-symbol pages](evidence/keyboard-feel-38/iphone-15-plus-symbols.png) align their outside controls with Shift and Delete in the standard portrait layout. Delete changes from an outline to a filled symbol on press, and back to an outline on release or cancellation.

On the English number and symbol pages, tapping the apostrophe inserts it and returns to letters, so a contraction can be finished immediately. Double quotes keep the number page open. Ordinary writing fields get opening or closing quotes according to the previous character. The keyboard keeps quotes straight in fields that request literal input, in URL fields by default, and when Smart Quotes is turned off in Vyrra’s keyboard settings.

Space and Return commit on release. The default pressed appearance stays inside the key. Letters enlarge above it. Enlarged control symbols remain available separately in keyboard appearance settings. The physical 15 Plus comparison uses a separate in-memory editor and does not replace the installed Vyrra app. These tests cover the stated English keyboard, device and host configuration.

The paired simulator test tapped all 50 character positions on the number and alternate-symbol layouts and checked their output and page state. Fifteen additional quote contexts produced the same characters and page state on both keyboards, including the URL field and the host’s straight-quote setting.

The final build passed 163 XCTest cases and 41 Swift Testing cases. Four additional side-by-side tests passed on a physical iPhone 15 Plus running iOS 26.5.2. The movie and portrait screenshots show the installed extension on the iPhone 15 Plus simulator running iOS 26.5. The footage is aligned at the first visible change in each pair. It does not measure finger-to-screen latency on hardware.
