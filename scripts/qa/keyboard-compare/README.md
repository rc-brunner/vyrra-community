# Compare two keyboards in one blank editor

This developer app has a switch labeled Apple and Vyrra and a single in-memory text view. Apple displays the iPhone’s keyboard. Vyrra uses the production key views in the app with a text proxy attached only to that editor. It has a separate bundle ID, requests no microphone or Full Access, and does not enable a keyboard in Settings. It does not save the test phrase. The embedded panel is suitable for a human comparison of pressing and dragging. Use the [extension test host](../typing-host/README.md) to measure positions set by iOS in other apps.

With Xcode and XcodeGen, run `./generate.sh` here. Open the printed Xcode project, choose the KeyComparison scheme and run it on a simulator or a development device. When signing for a physical phone, choose your own development team. Its UI tests verify text across switches and compare the same accent, Shift and number gestures in both modes.

The control tests use both keyboards in the same editor and check Space, Return, a single Delete, a held Delete, both pages and a held Space cursor drag. The fixed phrase is held in memory. The comparison preserves the editor’s insertion point when switching modes. A 0.95-second Delete hold and a 45-point cursor slide are compared with the on-device Apple result.
