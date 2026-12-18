# Input Router

Use the same physical shortcuts on macOS and Windows. Type or dictate a prompt once, then choose where it goes.

**Project status** — Design stage. There is no installable build yet.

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
