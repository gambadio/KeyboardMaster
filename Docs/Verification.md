# Verification

The release was built on Debian 13 x86-64 using Rust 1.101. The packaged Linux binary needs glibc 2.39 or newer, a graphical desktop and working OpenGL. For older distributions, rebuild locally from source. Linux global remapping uses X11 and XTEST.

## Automated checks

Run `./script/test.sh`. Linux requires Xvfb and xauth for the separate global input test. It generates synthetic events only inside a disposable X server. Do not run the ignored input test on your normal display.

| Check | Result |
| --- | --- |
| Formatting, Linux Clippy with warnings denied | Passed |
| Standard Rust tests | 23 passed |
| X11 integration using a separate Xvfb session | 1 passed |
| Apple Silicon Rust application and test code | Type-checked and passed strict Clippy |
| Optional Swift model helper | Syntax parsed only |
| macOS app packaging, permission prompts, physical inputs, AI responses, AppleScript | Requires a Mac |
| Camera capture | Requires a webcam and FFmpeg |

The Rust tests cover geometry, all four built-in templates, picking and UV mapping, light and dark image fixtures, phone orientation, metadata stripping, perspective correction, layout editing, duplicate input rejection, saving, restoring, shortcut selection, process validation, child exit status, and timeouts. The X11 test verifies bare keys, held keys, disabled keys, nonrecursive replacement, Ctrl shortcuts, Caps Lock, emergency reset, command failure and rollback after a key-grab conflict.

## Release smoke checks

- Mapped Esc, F1 and F2 through the actual interface. Selected Copy for F1 and saved. A separate X11 client received Control and C. After clicking Revert to standard it received F1.
- Imported a real angled photo of an Apple keyboard. The raw estimate found 24 shapes. After marking four corners, Keyloom fitted its 78-key low-profile template. Verified the projected cap textures, created a second layout using 12 suggested actions, closed the app, then reopened the same keyboard with its photo, layout and three physical bindings. These tests used synthetic physical events.
- Exercised the Linux tray using a simulated StatusNotifier watcher on a private D-Bus session. Hiding the editor kept a live A-to-B mapping. Tray reset restored A while hidden. Open, Quit and automatic recovery after the watcher disappeared all worked. Without a watcher, closing the window quit the application.
- In two three-second samples on the virtual desktop, the hidden release process with a two-key test layout showed about 54 MiB proportional set size and 82 MiB resident memory, including shared libraries. The recorded CPU tick count did not change during either sample. These are short observations on a software-rendered desktop. They do not predict Mac memory usage.

## Implementation references

[egui and eframe](https://github.com/emilk/egui/tree/0.31.1), [ksni](https://docs.rs/ksni/), [x11rb](https://docs.rs/x11rb/), and [Apple platform APIs](Mac.md#api-references) informed the implementation. The application has no network dependency for keyboard detection or mapping. The standalone command runner and user-chosen apps may of course connect to services as instructed by their users.
