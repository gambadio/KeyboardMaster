# Keyloom

Keyloom is a Rust desktop keyboard mapper. Photograph your keyboard, review its keys, then press the matching physical keys to teach Keyloom your layout. Each keyboard can have multiple action layouts.

![Keyloom editor](Docs/Editor.png)

## Get started

**Linux x86-64** — Extract the Linux archive and launch `./keyloom` in a graphical session. The binary requires glibc 2.39 or newer and OpenGL. Global remapping requires X11 with XTEST. Wayland can run the editor. If the desktop has no StatusNotifier tray, minimize the window to keep remapping active. Closing it then quits.

**macOS** — The Rust macOS backend has been checked for Apple Silicon. Its runtime and optional Apple Intelligence component still need testing on a Mac. Install current stable Rust and Xcode command line tools. In the source directory run `./script/build_and_run.sh --verify`. The script builds and locally signs `dist/Keyloom.app`, launches it, and checks the process. Use Xcode 26 or newer to include the on-device model helper. See [Mac setup and verification](Docs/Mac.md).

**Build from source** — Use current stable Rust, Cargo and a native linker. Run `./script/build_and_run.sh` to build and launch, or `./script/build_and_run.sh --build` to build only. Dependencies are locked. No web server, cloud model key or account is needed. Run `./script/test.sh` for checks.

## Make your first layout

1. Choose **+ Add keyboard**. Pick a template, or choose **Take or import a photo**. Photograph the board from above with even light. Image import supports JPEG, PNG and WebP. For live capture, install FFmpeg and allow camera access.
2. Check the outlines. For an angled image, choose **Straighten** and click the outer corners of the key area clockwise starting at the upper left. Exclude the case. Use **Layout** to fit a template if the outlines look wrong. **Edit keys** lets you move, resize, rename and remove keys. **Draw key** adds missing keys.
3. Choose **Save & map keys**. Press each highlighted physical key. Click a different cap to jump, or **Skip** a key the system handles. **Done** stores your progress. To configure just one key, select it and use **Map this key**.
4. Choose a shortcut, app, terminal command, AppleScript on Mac, or **Disable key**. Click **Save action** before switching keys. **+ New layout** can copy existing actions or suggest common F1–F12 shortcuts. Only confirmed keys can trigger actions.
5. Click **Activate layout**. Switch to another app to use it. Remapping pauses inside Keyloom. Switch keyboards or layouts using their menus, then activate the selected layout. Remapping applies to all attached keyboards with matching physical codes. Selection is manual.
6. **Revert to standard** in the editor or tray immediately stops remapping and keeps your work. The emergency shortcut is **Ctrl + Alt + Super + Esc** on Linux or **Control + Option + Command + Esc** on Mac. To permanently remove assignments, use **Restore standard action** for one key or **Reset all actions** in the layout menu.

![A photographed keyboard reopened with a suggested shortcut layout](Docs/Photo.png)

The photographed keycaps use a cropped, straightened and projected version of [Apple wireless keyboard aluminum 2007 by Roadmr](https://commons.wikimedia.org/wiki/File:Apple-wireless-keyboard-aluminum-2007.jpg). The photo demonstration screenshot is distributed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). No sample photograph is preloaded in the app.

## Privacy and limitations

- Photos are processed locally. The crop is saved as a JPEG up to 2048 pixels on its longest side. The board uses a shared texture and projected, beveled 3D key geometry. The tilt control changes the viewing angle.
- Outlines and legends are estimates from geometry and keyboard templates. Review them before saving. Automated detection works best with distinct gaps, good contrast and level rows. The app always asks for physical input to confirm key positions.
- The app saves a local JSON library and the photo for each imported keyboard. On Linux the directory is `$XDG_DATA_HOME/keyloom` or `~/.local/share/keyloom`. On macOS it is under `~/Library/Application Support/app.Keyloom.Keyloom` (see the platform guide). Back up the entire directory. Commands are stored in plain text. Keep secrets out of commands.
- Standard behavior returns on quit. Each launch starts with remapping off. A changed layout needs reactivation. The active service preserves ordinary modifier chords. Modifier and lock keys keep their system behavior. Fn, media keys and system-reserved combinations may never reach the app. Some Mac and Wayland keypad events are indistinguishable from the number row. Preset letters assume US-style physical positions. Record shortcuts on your own keyboard for other layouts.
- Programs launch by absolute path. Shell commands run as your user in the background via `/bin/sh` on Linux or `/bin/zsh` on macOS. AppleScript uses `/usr/bin/osascript` on macOS. Activation requires review of these actions. Only use commands you trust. Commands have a 30-second limit and one active job. Stopping remapping cancels running commands. No interactive terminal is opened.
- [Test results and developer notes](Docs/Verification.md) explain the tested scope and the platform boundaries.

## License

Keyloom’s original source code is available under the [MIT License](LICENSE). Third-party components and assets retain their own terms. See the [Linux distribution notices](Docs/Linux-notices.txt) and the photo credit above.

The app and tray artwork came from Canva. The bundled Open Sans fonts are by Google Corporation, licensed under Apache 2.0. See [notice](Assets/OpenSans-NOTICE.txt) and [license](Assets/OpenSans-LICENSE.txt).
