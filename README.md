<img src="assets/hicolor/128.png" width="104" alt="Catcher’s Linen icon with a copper butterfly and an open net">

# Catcher

Catcher is a menu bar and tray app for macOS, Windows and Linux. Dictate into the current text field, draft a prompt for an AI app or edit text without leaving the home row.

| Shortcut | Action |
| --- | --- |
| Ctrl + Space | Start or stop local dictation |
| Option + Space on Mac, Win + Space on Windows, Super + Space on Linux | Open Quick Capture |
| Hold Caps Lock | Use the [editing shortcuts](#keyboard) |
| Tap Caps Lock | Escape |

Quick Capture, Dictation and Caps Lock as Hyper default to **on**. Catcher remembers individual switches across launches. Linux uses the system-wide keyd service for Hyper, which requires administrator access during installation.

[**0.0.5**](https://github.com/apotenza92/catcher/releases/tag/v0.0.5) inserts dictation at the current cursor in more apps and makes Quick Capture faster and more reliable, including when the AI app is closed.

## Install

Download a [release](https://github.com/apotenza92/catcher/releases/latest) for your computer.

- **macOS 14.4 or later** — extract the arm64 (Apple silicon) or x64 (Intel) zip and move Catcher to Applications. Both Mac builds are signed and notarized.
- **Windows 11 x64** — extract the zip and run `catcher.exe`. Dictation needs a processor with AVX2. The Windows package is unsigned.
- **Linux x64** — extract the archive built on Ubuntu 24.04, then run `./install.sh` from the extracted Catcher folder. See the Linux section for desktop dependencies.

Open Settings from the net icon and turn off any shortcuts you don’t want. Catcher downloads a dictation model on first launch if needed. Audio and text history stay on disk until you delete them.

### Homebrew on macOS

```sh
brew tap apotenza92/tap
brew trust --tap apotenza92/tap
brew install --cask apotenza92/tap/catcher
```

Already installed through Homebrew? Quit Catcher and run `brew upgrade --cask apotenza92/tap/catcher`. For manual installs, quit Catcher and replace the app or rerun the Linux installer. Keep your configuration folder to retain history, vocabulary and drafts.

### Mac updates

Starting with 0.0.3, Catcher checks for updates through Sparkle and downloads and installs signed stable updates automatically. Use **Check for Updates…** in the menu bar to check manually, or change **Automatically install updates** in Settings → General. Versions 0.0.1 and 0.0.2 need one manual or Homebrew upgrade first.

Use **Settings → General → Launch at login** to start the Mac app in the menu bar with your saved shortcuts. **Stop all shortcuts** pauses them until the next launch. Toggle individual shortcuts off to disable them permanently.

**Catcher Dev** is a separate local app without Sparkle. It keeps its own settings, drafts and recordings in `~/Library/Application Support/Catcher Dev`. Grant Accessibility and Microphone access separately. Run shortcuts in only one copy at a time.

## Build and run

Install Rust with rustup, CMake and the platform build tools. Use Xcode Command Line Tools and Python 3 on macOS 14.4+, or Visual Studio C++ Build Tools with the Windows SDK on Windows 11.

- On Mac run `./scripts/build-macos.sh release`, then open `target/release/Catcher Dev.app`. The script signs locally and adds no login item. Set `CATCHER_SIGNING_IDENTITY` to an Apple Development identity to keep permissions across rebuilds. Only the [stable packaging process](release/README.md) uses `scripts/build-macos.sh stable`.
- On Windows run `cargo run --locked`. The Windows adapter is experimental.
- The butterfly net icon opens the menu on Mac. On Windows click to capture or right-click for the menu. Close the window to keep the app running. **Stop All Shortcuts** releases Catcher's bindings and cancels recording. Quit exits the app.

## Hotkey HUDs

Option + Space (Win + Space on Windows, Super + Space on Linux) opens the small typing HUD. Start typing immediately. Tab moves forward through destinations. Shift + Tab or a backtick moves back. Use Ctrl + backtick for a literal backtick. Both HUDs grow with the text until they reach the usable screen height. Shift + Return inserts a line break and Return hands the draft to the selected app. Escape or the shortcut hides the HUD and keeps its local draft. Ctrl + Space shows the dictation HUD without taking keyboard focus. The Listening pill shows the microphone level. The live transcript wraps across lines and keeps the newest words visible. These may change as you speak. Press the shortcut again to finish. Escape cancels without pasting or changing the clipboard. The recording stays in local history. Global Escape requires macOS, X11 or the active Windows keyboard hook. Only the final pass updates the clipboard and focused field. The transcript is copied, then inserted at the cursor in the app you’re using when it’s ready. If Catcher can’t insert it, paste from the clipboard.

Drag the dots to move either HUD. While dragging, the HUD snaps near the midpoint of each display edge. Continue dragging to break free. Double-click the dots to reset to bottom centre. Choose **Settings…** from the menu bar or tray. General manages appearance and global shortcuts. Keyboard shows a map of the editing and capture shortcuts. Select a highlighted key to see its action. Dictation shows speech and playback settings. **Auto** follows system appearance. **Light** and **Dark** override it for the app and both HUDs. The appearance choice persists.

## Quick Capture

Quick Capture offers T3 Code, ChatGPT, Claude and Hermes Agent, in that order. Only installed destinations with a supported launch route appear. Restart Catcher after installing or removing an app. Detection checks registration and installation, not account access. To hide a local installation that cannot send, put its absolute path (app bundle, executable or desktop file) on a line in `unavailable-apps` beside Catcher’s `appearance` file. Remove that line and restart Catcher to show it again.

Click an app below the prompt, press Tab to move forward or use Shift + Tab or backtick to move back. When the apps overflow, scroll sideways or use the mouse wheel over the row.

Dictation plays the system alert when recording starts and stops, including cancellation. Writing stays silent. macOS uses the system alert, Windows uses Default Beep, and Linux uses the desktop sound theme’s system bell via `canberra-gtk-play`. Without that utility or an enabled sound event, Linux stays silent.

Command + 1–4 on Mac or Alt + 1–4 on Windows and Linux picks an app by its position in the visible row. If a saved draft’s destination is gone, choose another app before sending. Command + P or Alt + P in the typing HUD resets it to bottom centre. Windows also accepts Ctrl for these shortcuts. These keys are local to Quick Capture.

**Send** (Enter) starts a new conversation in T3 Code, ChatGPT or Claude, opening the app first if it’s closed. On Mac and Windows, the app’s own link opens the new conversation with your prompt in it. ChatGPT always uses Chat mode. T3 Code uses New Thread Without Project. Hermes uses its current chat and never opens a new one. To limit Hermes to a named zone, put its exact name on one line in a file called `hermes-zone` beside Catcher’s `appearance` file. Leave that zone selected and the composer empty. On Mac, keep the Chats sidebar visible for a conversation with its own title so Catcher can verify the active device. The main Hermes chat also works with the sidebar hidden.

Catcher uses macOS Accessibility, Windows UI Automation or Linux AT-SPI to check the prompt and press Send. Keep the destination in focus when sending to Hermes, sending attachments or using Linux. If Catcher can’t confirm a send, it says so, keeps the draft and marks the submission **Unconfirmed** in History. Check the conversation before retrying to avoid sending twice. If Claude already holds an unsent draft of yours, Catcher leaves it alone and asks you to clear it first. English control labels are required.

### Attachments

Paste a screenshot or copied files into the prompt, or drag files onto Quick Capture. Previews appear above the prompt. Scroll sideways through the row and hover over a preview to reveal its × button. Escape keeps the draft. Catcher remembers file paths and stores pasted images locally in `Attachments`. Keep the originals in place. On startup, Catcher clears pasted images older than a day unless they belong to the current draft. History stores prompt text, not file contents.

Catcher pastes the prompt first, then the attachments. It waits up to 45 seconds (30 on Linux) for matching file names and an enabled send button. The destination app determines which file types it accepts. Some apps require text with an attachment.

## Local dictation

The first launch checks the Hugging Face cache and otherwise downloads the pinned English speech model over HTTPS to Catcher's application data folder. The current [Parakeet Unified English 0.6B Q8_0 model](https://huggingface.co/handy-computer/parakeet-unified-en-0.6b-gguf) is about 697 MiB and has its own [NVIDIA Open Model License](https://www.nvidia.com/en-us/agreements/enterprise-software/nvidia-open-model-license/). Downloads can resume. Size and SHA-256 must match before use. The app does not modify Handy's cache.

Press **Ctrl + Space** to start, then press again to stop. Allow microphone access when prompted. Recordings stop after two minutes. Audio is saved locally and processed with Handy's [recorder](https://github.com/handy-computer/handy-recorder) and [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp). No Handy installation or API key is required. Successful dictation always attempts to copy the transcript. Clipboard managers can read it. On Mac and Windows it then pastes at the cursor in the app in front, even if you switched apps while speaking. **Inserted** means Catcher saw the field change. **Pasted** means the app doesn’t let Catcher check. Linux needs a text field it can identify through AT-SPI. Password fields are excluded, and Windows skips insertion while a known game is running. If both copying and insertion fail, Quick Capture keeps the transcript.

Dictation uses automatic local processing.

- Voice activity detection uses Earshot with Handy’s timing. It retains about 450 ms before speech and up to 450 ms after speech for final decoding. Live previews keep longer pauses. Stopping the recording still stops microphone capture immediately.
- The final pass removes English fillers, collapses runs of three or more identical words and normalizes whitespace. Optional custom vocabulary is read from `dictation.json` next to the appearance file on each final pass. For example, `{"words":["Raycast","T3 Code"]}` lets “ray cast” match “Raycast”. Matching compares up to three words by spelling and pronunciation and can occasionally replace a similar word. The manual list starts empty.
- Apple silicon Macs automatically proofread with Apple’s on-device Foundation Models framework when Apple Intelligence is available. After you stop speaking, the HUD updates the transcript as the model corrects it. Only the final result goes to the clipboard and the text field. Windows, Linux and Intel Macs skip this step. Proofreading may change wording. Long transcripts (over 6,000 UTF-8 bytes), errors and timeouts fall back to the ordinary cleaned transcript. There is no network fallback. Without proofreading, punctuation comes from Parakeet.

**Pause media while recording** and **Resume after recording** default to on. Change them independently in Dictation. Catcher waits for microphone audio before pausing and checks the paused session again before resuming. Players that do not report their state or support pause may keep playing.

- macOS uses the active Now Playing session, including compatible browsers. Install [media-control](https://github.com/ungive/media-control) with `brew install media-control` in the standard Homebrew prefix. Only the current system session is addressed.
- Windows checks each active system media session.
- Linux uses `gdbus` to reach MPRIS players on the session bus.

### History

**Settings → History** lists dictations, drafts and submitted Quick Capture prompts, newest first. Each dictation keeps microphone audio from the recorder before voice detection (16 kHz mono float WAV, about 3.8 MB per minute), live speech and proofreading revisions, raw Parakeet text, cleaned text, optional proofreading and final output when those stages succeed. Cancelled, interrupted and failed recordings keep whatever was captured, even if only the audio is available. The final moments of a crash may be lost. A microphone failure before the first frame can leave just a status.

Search across saved text, earlier versions, destinations, dates and statuses. Use **Copy** directly from the list. History updates automatically when you close Quick Capture or finish dictating. **View** shows one saved text version at a time, starting with the newest or the version matching your search. Use **Older**, **Newer** and **Latest** to compare changes. Use **View** to copy a version or open the recording with the default audio player. Choose **Re-transcribe** to run the saved audio through the local model again, including quieter sections excluded by live voice detection. It applies current cleanup and vocabulary, appends timestamped results to the same entry and leaves the clipboard and focused app alone. This only works for entries with recorded audio. **Delete** followed by **Confirm delete** removes that recording and its transcript history. History has no automatic expiry. Audio and text files are stored unencrypted in the local Catcher configuration folder under `History`. They can contain sensitive speech and may be included in system backups. Submitting a nonempty prompt in the HUD saves the exact text, destination and handoff status, including failures. Each retry creates a separate entry. Quick Capture autosaves unsent text and restores the draft and destination on launch. Clearing the field ends recovery for that draft and leaves the last nonempty text in History. Replacing or shortening text can leave earlier versions in the entry. Delete the entry to remove its saved versions. Unrelated typing, search queries and surrounding editor text are excluded. As with audio, an abrupt crash can lose edits that have not yet reached the app or disk.

### Automatic vocabulary

**Settings → Vocabulary** shows the original phrase and replacement. Choose **Forget** to remove a correction. It can be learned again after two fresh corrections.

After a verified external paste, Catcher checks the same focused, non-password control about every 400 ms for up to 12 seconds. It compares the inserted phrase with your edit. On macOS the helper reads the field to verify that the surrounding text stays unchanged and returns just the dictated span. Windows and Linux require a supported field containing only the transcript. Changing focus, starting another recording or leaving the supported range ends observation. The app does not record keystrokes for learning.

Only a stable, similar replacement of up to three words qualifies. Two separate dictations must produce the same correction. This can mistake an automatic edit for your own. Pending changes are stored as fingerprints. Confirmed spellings are stored as local text pairs, which may include personal terms. Neither the app list nor full field contents are saved by the learner. No model is retrained.

Existing installs keep their original `Input Router` data folders. New installs use `Catcher`.

To reset learned corrections, quit Catcher and remove `learned.json` from the app configuration folder (`~/Library/Application Support/Catcher` on Mac, `%APPDATA%\Catcher` on Windows or `$XDG_CONFIG_HOME/Catcher` on Linux, normally `~/.config/Catcher`). Manual vocabulary stays separate.

## Automatic updates

Stable builds check for updates automatically. Use **Settings → General** to turn automatic installation off or the tray menu to check manually. Catcher Dev and ordinary source builds stay local.

Windows and Linux x64 packages check on launch and every six hours. Catcher verifies the signed release manifest, checks both the archive and executable, and starts the new executable in version-only mode before replacing the installed copy. Reopen Catcher to use the update. The previous binary stays alongside the new one with a `.previous-VERSION` suffix. For a manual rollback, quit Catcher and restore that file under the original executable name.

Keep Catcher in a user-writable folder. Windows needs the built-in curl and tar utilities. Linux needs curl and tar. Existing Windows and Linux installations from before 0.0.5 require one manual upgrade. Updates replace the binary and leave system keyboard configuration alone.

## Linux

On Ubuntu, install Rust with rustup and the development and desktop dependencies below. Run the installer as your desktop user.

```sh
sudo apt install build-essential pkg-config cmake clang libasound2-dev libpulse-dev curl libglib2.0-bin python3-gi gir1.2-atspi-2.0 gir1.2-gtk-4.0 xdotool wtype wl-clipboard xdg-utils libgtk-3-bin
scripts/install-linux.sh
~/.local/bin/catcher
```

The app starts with Settings visible so desktops without a tray can still reach it. Super + Space and Ctrl + Space start enabled. Release conflicting input source shortcuts first. X11 uses xdotool for paste. Wayland requires compositor support for global shortcuts and wtype. Where AT-SPI cannot confirm the same editable field or synthetic input is unavailable, paste manually from the clipboard. ChatGPT and Claude fall back to the browser if their desktop entries are unavailable. Automatic submission needs the browser to expose the destination URL and composer through accessibility.

The installer offers to enable Caps Lock as Hyper by default using keyd and systemd. Install keyd first. Existing keyd profiles are left alone. Review `native/linux/catcher.conf` before merging it into an existing configuration. Set `CATCHER_HYPER=0` to skip setup. This system-wide mapping stays active after Catcher exits, including in games. To remove the Catcher profile, delete `/etc/keyd/catcher.conf` and run `sudo keyd reload`.

## Keyboard

See **Settings → Keyboard** for movement and editing keys. To start a Mac session from the command line, launch the closed app with `open -a "Catcher" --args --start-hyper`. Add `--quick --voice` to register both Space shortcuts. For stable local signing set `CATCHER_SIGNING_IDENTITY` to your signing identity when building. The keyboard helper checks for conflicts before changing Caps Lock. It requires Accessibility permission. Release Option + Space in Raycast and Control + Space in Handy before assigning them here.

On macOS, Hyper combines Control, Option and Command. On Windows and Linux, holding Caps Lock activates the editing shortcuts below. Tap Caps Lock alone for Escape.

| Shortcut | Behaviour |
| --- | --- |
| Tap Caps Lock / hold Caps Lock | Escape / Hyper |
| Hyper + H J K L | Left, down, up, right |
| Hyper + I O / semicolon and quote / U P | Line edges / word movement / page movement |
| Hold Shift with movement | Select text |
| Hyper + N M comma period | Delete word backward, character backward, character forward, word forward |
| Hyper + Space / Backspace / Escape | Enter / forward delete / toggle Caps Lock |
| Option + Space or Win + Space | Quick Capture |
| Ctrl + Space | Dictation |

Simple Mac Fixes can still handle window arrangement and remove the slide from the system’s existing Space shortcuts. Catcher handles Hyper, text editing, dictation and Quick Capture.

On Windows, Quick Capture takes priority over the Win + Space language switcher. Turn Quick Capture off to restore language switching. Both Space shortcuts work independently of Hyper. Only Hyper editing is limited to the work applications listed in `src/windows_keys.rs`. The worker removes the hook while a process listed in the Windows GameConfigStore is running. Detection is best effort. Quit before playing games that require all hooks to be absent. Other apps' shortcuts remain independent.

## Development

The [release guide](https://github.com/apotenza92/catcher/blob/main/release/README.md) covers native builds, signing and Homebrew publication. The artwork is checked in. To regenerate it on Mac, run `scripts/export-icons.sh --render` with Blender 5.2 and Inkscape installed. Omit `--render` to reuse the existing Linen render.


- `cargo test --locked` runs the router and headless UI tests. On Mac it also checks native mappings without installing event taps.
- `cargo run --features snapshots -- --snap general.png --scale 1` renders General. Use `--scene keyboard`, `--scene history`, `--scene vocabulary` or `--scene dictation` for the other pages. A debug build with `--preview-hud` shows both overlays without registering shortcuts or recording. Add `--proofread-preview` on Apple silicon to test the local model with a sample sentence.
- For a speech smoke test set `IR_TEST_PCM` to a raw 16 kHz mono little-endian f32 recording containing “quick brown fox” and run `cargo test --bin catcher english -- --ignored`.
- The weekly catalog workflow compares the pin with [Handy's English best pick](https://github.com/cjpais/Handy/blob/main/src-tauri/src/catalog/catalog.json). Run `python3 scripts/sync-model.py` with Python 3.11+ to refresh the build pin and preserve the previous model as an offline fallback. Review model terms and run the smoke test before release. Clients follow the app's verified model pin, without fetching a moving catalog at runtime.

See [third-party notices](THIRD-PARTY.md).
