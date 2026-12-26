# Running on a Mac

The GUI, keyboard geometry, persistence, image detector, tray integration and remapper are Rust. One small optional Swift executable calls Apple's Foundation Models framework. It starts on demand, accepts a key label and a fixed list of shortcut names, and exits after ranking them. Rust discards names outside the allowlist. It cannot supply scripts. Disabling Apple Intelligence leaves built-in shortcuts available.

## Build and verify locally

Use macOS 14 or newer, stable Rust and the Xcode command line tools. For Apple Intelligence, use Xcode 26 or newer, macOS 26 or newer and eligible hardware with Apple Intelligence enabled. Select the correct Xcode installation before building. Run these commands from the extracted source directory.

```sh
./script/test.sh
./script/build_and_run.sh --verify
```

The build creates a development bundle at `dist/Keyloom.app`. It uses an ad hoc signature. It has no Developer ID signature or notarization. No Apple developer account is required for the local build. A different signature or installation path can require granting permission again. Use the same bundle path when testing.

1. In the editor, select F1 and click **Map this key**. Press a regular function key, using Fn if necessary. Choose **Copy**, then **Save action**.
2. Click **Activate layout**. Allow Keyloom under **System Settings → Privacy & Security → Accessibility**. Check **Input Monitoring** if prompted. Relaunch and activate again. Allow Automation only for user-authored AppleScripts that need to control another app.
3. Select text in TextEdit. Verify that the remapped key copies and that normal Command shortcuts still work. Close Keyloom's window, verify its menu bar icon remains, then test **Revert to Standard**. The key should immediately regain its normal behavior.
4. On an eligible Mac, select **Suggest with Apple Intelligence** and confirm the suggested names match available shortcuts. The helper can be tested independently with `dist/Keyloom.app/Contents/MacOS/KeyloomSuggestions F1 "Copy, Paste, Undo, Save, Find, Print"`. An unavailable model falls back to local rules.
5. Try opening a .app bundle, a short harmless command, and a simple AppleScript. Verify that the activation review lists the correct actions. Confirm the emergency shortcut resets remapping. Quit and reopen to verify persistence and standard startup.
6. Test file import first. Live capture requires an FFmpeg installation with AVFoundation and camera access. Keyloom requests a single frame from the default camera. If the device or format is unsupported, import a JPEG from your phone.

## Platform files

- `src/remap/macos.rs` manages the session event tap, key suppression, marked replacement events and process execution. The tap is attached only for an activated layout outside the editor.
- `src/keyboard.rs` translates the internal evdev-based key positions to macOS virtual key codes. The editor uses egui's physical key events on the Mac. Future hardware-specific support could distinguish more keypad or vendor keys here.
- `src/tray.rs` owns the macOS menu bar icon. `src/studio.rs` manages hide, show, activation and reset behavior.
- `src/photo/camera.rs` requests one image. `src/photo/straighten.rs` handles perspective correction.
- `macos/Info.plist` declares accessory mode and permission explanations. `macos/KeyloomSuggestions.swift` contains the model bridge. Both belong to the generated bundle when built with the macOS 26 SDK.

## API references

- [Apple Quartz event taps](https://developer.apple.com/documentation/coregraphics/cgevent/tapcreate(tap:place:options:eventsofinterest:callback:userinfo:)) and [event tap callbacks](https://developer.apple.com/documentation/coregraphics/cgeventtapcallback)
- [Apple model availability and generation](https://developer.apple.com/documentation/foundationmodels/generating-content-and-performing-tasks-with-foundation-models) and [guided generation](https://developer.apple.com/documentation/foundationmodels/generable)
- [eframe](https://docs.rs/eframe/0.31.1/eframe/) and [tray-icon](https://docs.rs/tray-icon/0.21.3/tray_icon/)
