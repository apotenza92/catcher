# Input Router

Use the same physical shortcuts on macOS and Windows. Type or dictate a prompt once, then choose where it goes.

**Early prototype.** The Rust app includes a keyboard practice editor and a shared routing engine. It only changes text inside the practice editor. It installs no global hooks, registers no system shortcuts and requires no Accessibility permission.

## Try it

Install Rust with rustup and the native build tools for your OS (Xcode Command Line Tools on macOS or Visual Studio C++ Build Tools with the Windows SDK on Windows). The repository pins the Rust toolchain and a prerelease [Rune](https://github.com/anomalyco/rune) revision.

```sh
cargo run --locked
```

Input Router starts in the background. On macOS, click the keyboard icon in the menu bar and choose **Open Input Router**. On Windows, click the keyboard icon in the taskbar notification area to open the editor, or right-click for the menu. Closing the editor keeps the app running. Choose **Quit Input Router** to exit.

To build a local macOS app bundle without a Dock icon, run `./scripts/build-macos.sh` and open `target/debug/Input Router.app`. The script signs the bundle locally and does not install a login item.

Click in the sample text. In **Hyper** mode the editor acts as if you are already holding Hyper. Press I to move to the start of the line, hold Shift and press L to select a character, then press M to delete it. The readout shows the corresponding macOS and Windows keys. **Type** switches back to ordinary typing and **Reset** restores the sample. Page keys show the key translation, since a short document may have nowhere to scroll.

Run `cargo test --locked` for the routing and headless editor tests. For a local screenshot, run `cargo run --locked --features snapshots -- --snap practice.png`.

## Migration from Simple Mac Fixes

| Capability | Planned owner |
| --- | --- |
| Caps Lock tap for Escape, hold for Hyper, Hyper + Escape for Caps Lock | Input Router |
| Cursor movement, selection, deletion, Enter and plain-text paste | Input Router |
| Optional app launch and hide shortcuts | Input Router, initially unassigned |
| Numbered desktops and next/previous desktop shortcuts | Input Router |
| Arrange Windows shortcut | Input Router, calling the platform action |
| Instant Space transitions and the Mac window arrangement engine | Simple Mac Fixes |
| Dock, Finder, mouse scrolling, maximise behaviour, volume and brightness controls | Simple Mac Fixes |

The engine recognises desktop, paste, Caps Lock and arrange actions. They have no system effects yet. The initial Arrange mapping preserves Hyper + Shift + A. Quick Capture, dictation integration and automatic game exclusions are new work. Keep existing shortcuts enabled until each replacement is verified, then hand over one binding at a time.

## How it should work

Hold Caps Lock and press H, J, K or L to move the cursor. Add Shift to select text. Tap Caps Lock on its own for Escape. The same fingers should do the same job on either platform, even when the underlying shortcuts differ.

For example, Hyper + I moves to the beginning of a line. On macOS, Input Router would send Command + Left. On Windows, it would send Home.

### Proposed shortcuts

| Action | macOS | Windows |
| --- | --- | --- |
| Open launcher | Command + Space | Alt + Space |
| Search files | Option + Command + Space | Win + Alt + Space |
| Dictate into the focused field | Control + Space | Ctrl + Space |
| Open Quick Capture | Option + Space | Win + Space |
| Switch desktops | Hyper + 1–9 | Hyper + 1–9 |
| Next desktop | Hyper + Tab | Hyper + Tab |
| Previous desktop | Hyper + grave accent | Hyper + grave accent |

These are proposed bindings for a typical keyboard layout. Profiles should let users keep system shortcuts they rely on, such as Win + Space for switching input languages.

### Quick Capture

Open a small text field from anywhere. Type a prompt or use the same dictation shortcut you use in other apps. Choose a destination without losing the draft.

Initial destinations under consideration include T3 Code, Codex, Claude and ChatGPT. For project-aware apps, the goal is to choose a project or thread before sending. Each integration should make clear whether it can open a draft or submit a prompt.

### Game Mode

On Windows, the first release should include a strict mode that removes Input Router's keyboard hooks and unregisters its shortcuts while a recognised game is running. It should also support manual pause and per-app exclusions for games, emulators and remote desktops. Other apps manage their own global shortcuts.

## First milestone

Prove the keyboard layer on both platforms before building Quick Capture.

- Test tap versus hold, continuous movement, Shift selection and key release in different orders.
- Verify word and line navigation in editors, browsers and terminals.
- Check that switching focus or pausing mid-shortcut leaves no stuck modifiers.
- Test game exclusions in windowed, borderless and fullscreen modes, including switching away from a game and back.
