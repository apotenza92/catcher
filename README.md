# Input Router

A Rust and Rune menu bar app for macOS and Windows. Hold Caps Lock to edit text, draft a prompt in Quick Capture, or dictate locally. This is a development build. System shortcuts start **off** and opt-ins last for the session.

## Build and run

Install Rust with rustup, CMake and the platform build tools. Use Xcode Command Line Tools and Python 3 on macOS 14.4+, or Visual Studio C++ Build Tools with the Windows SDK on Windows 11.

- On Mac run `./scripts/build-macos.sh`, then open `target/debug/Input Router.app`. The script signs locally and adds no login item.
- On Windows run `cargo run --locked`. The Windows adapter is experimental. Numbered desktops use [winvd](https://github.com/ciantic/VirtualDesktopAccessor/tree/rust/) and require Windows 11 24H2 build 26100.2605 or newer.
- The keyboard icon opens the menu on Mac. On Windows click to capture or right-click for the menu. Close the window to keep the app running. **Stop All Shortcuts** releases Input Router's bindings and cancels recording. Quit exits the app.

## Quick Capture

Type or dictate, then choose T3 Code, Codex, ChatGPT, Claude or Clipboard. **Copy & open** writes the draft to your clipboard and launches the destination. Paste when ready. Command + Return or Ctrl + Enter performs the same action. Switching apps keeps the draft in memory. T3 Code can also open a project folder via the local `t3 app` CLI. Creating a remote project, addressing a particular thread and automatically submitting prompts are not supported.

## Local dictation

The first launch checks the Hugging Face cache and otherwise downloads the pinned English speech model over HTTPS to Input Router's application data folder. The current [Parakeet Unified English 0.6B Q8_0 model](https://huggingface.co/handy-computer/parakeet-unified-en-0.6b-gguf) is about 697 MiB and has its own [NVIDIA Open Model License](https://www.nvidia.com/en-us/agreements/enterprise-software/nvidia-open-model-license/). Downloads can resume. Size and SHA-256 must match before use. The app does not modify Handy's cache.

Press **Dictate** to start, then press again to stop. Allow microphone access when prompted. Recordings stop after two minutes. Audio stays in memory and is processed locally with Handy's [recorder](https://github.com/handy-computer/handy-recorder) and [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp). No Handy installation or API key is required. Global dictation tries the original focused text control and falls back to Quick Capture. On Windows direct insertion is limited to native Edit controls. On macOS it requires a writable Accessibility selection. Copying a draft exposes it to the system clipboard and any clipboard managers.

Optional playback control pauses a playing Music or Spotify track on Mac or an active Windows media session. The app tries to resume the same track or session when recording ends. macOS may ask for Automation access.

## Keyboard

Use **Practice** to try the editing layer before enabling it. On macOS, disable competing Hyper and desktop shortcut features in Simple Mac Fixes first. The keyboard helper checks for conflicts before changing Caps Lock. It requires Accessibility permission. Release Option + Space in Raycast and Control + Space in Handy before assigning them here.

| Shortcut | Behaviour |
| --- | --- |
| Tap Caps Lock / hold Caps Lock | Escape / Hyper |
| Hyper + H J K L | Left, down, up, right |
| Hyper + I O / semicolon and quote / U P | Line edges / word movement / page movement |
| Hold Shift with movement | Select text |
| Hyper + N M comma period | Delete word backward, character backward, character forward, word forward |
| Hyper + Space / Backspace / Escape | Enter / forward delete / toggle Caps Lock |
| Hyper + V | Plain paste on macOS, Ctrl + Shift + V on Windows where supported |
| Hyper + 1–9 / Tab / grave | Optional numbered desktops / next / previous, with wraparound |
| Option + Space or Win + Space | Quick Capture |
| Ctrl + Space | Dictation |

On Mac the optional app layer toggles the browser, T3 Code, Terminal, Messages, Messenger, WhatsApp, Signal, Teams and OpenClaw. Hyper + Shift + A forwards the existing Arrange Windows chord. Simple Mac Fixes still owns window placement, system Space animations, Dock, Finder, mouse and hardware controls. Input Router uses a native Swift helper for HID mapping, clipboard restoration, app activation and desktop jumps. Its lifetime is tied to the UI's input pipe.

Windows hooks are limited to the work applications listed in `src/windows_keys.rs`. Unknown foreground apps pass through. The worker removes the hook while a process listed in the Windows GameConfigStore is running. Detection is best effort. Quit before playing games that require all hooks to be absent. Other apps' shortcuts remain independent.

## Development

- `cargo test --locked` runs the router and headless UI tests. On Mac it also checks native mappings without installing event taps.
- `cargo run --features snapshots -- --snap capture.png --scale 1` renders Quick Capture. Add `--scene keyboard` or `--scene practice` for the other pages.
- For a speech smoke test set `IR_TEST_PCM` to a raw 16 kHz mono little-endian f32 recording containing “quick brown fox” and run `cargo test --bin input-router english -- --ignored`.
- The weekly catalog workflow compares the pin with [Handy's English best pick](https://github.com/cjpais/Handy/blob/main/src-tauri/src/catalog/catalog.json). Run `python3 scripts/sync-model.py` with Python 3.11+ to refresh the build pin and preserve the previous model as an offline fallback. Review model terms and run the smoke test before release. Clients follow the app's verified model pin, without fetching a moving catalog at runtime.

See [third-party notices](THIRD-PARTY.md).
