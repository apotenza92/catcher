//! Global Space shortcuts and app-specific Hyper editing. Games suspend both.
// Check the foreground HWND again on every event, including during Alt-Tab.
use catcher::{Action, Event, KeyCode, Modifier, Output, Router};
use std::{
    cell::RefCell,
    collections::HashSet,
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, LibraryLoader::GetModuleHandleW},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const WORK: &[&str] = &[
    "catcher.exe",
    "notepad.exe",
    "code.exe",
    "cursor.exe",
    "t3 code.exe",
    "t3 code (nightly).exe",
    "t3code.exe",
    "chatgpt.exe",
    "codex.exe",
    "claude.exe",
    "hermes agent.exe",
    "hermes-agent.exe",
    "windowsterminal.exe",
    "slack.exe",
    "teams.exe",
    "ms-teams.exe",
    "winword.exe",
    "outlook.exe",
    "explorer.exe",
    "obsidian.exe",
    "raycast.exe",
    "ardia.exe",
    "arc.exe",
    "brave.exe",
    "chrome.exe",
    "excel.exe",
    "firefox.exe",
    "msedge.exe",
    "notion.exe",
    "olk.exe",
    "onenote.exe",
    "powerpnt.exe",
    "windsurf.exe",
    "zed.exe",
];
fn games() -> HashSet<String> {
    let mut names = HashSet::new();
    if let Ok(root) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey("System\\GameConfigStore\\Children")
    {
        for key in root.enum_keys().flatten() {
            if let Ok(child) = root.open_subkey(key)
                && let Ok(path) = child.get_value::<String, _>("MatchedExeFullPath")
                && let Some(name) = std::path::Path::new(&path).file_name()
            {
                names.insert(name.to_string_lossy().to_lowercase());
            }
        }
    }
    names
}

fn allowed(games: &HashSet<String>) -> Option<isize> {
    let hwnd = unsafe { GetForegroundWindow() };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    let mut work = false;
    let safe = processes(|id, name| {
        work |= id == pid && WORK.contains(&name);
        !games.contains(name)
    });
    safe.then_some(if work { hwnd as isize } else { 0 })
}

#[cfg(any(feature = "speech", test))]
fn game_running(games: &HashSet<String>) -> bool {
    !processes(|_, name| !games.contains(name))
}

// Visit running processes until one is rejected. False also means the list was unavailable.
fn processes(mut accept: impl FnMut(u32, &str) -> bool) -> bool {
    // SAFETY: the snapshot is owned here and closed on every successful open.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut p = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut valid = Process32FirstW(snapshot, &mut p);
        let mut result = true;
        while valid != 0 && result {
            let end = p
                .szExeFile
                .iter()
                .position(|v| *v == 0)
                .unwrap_or(p.szExeFile.len());
            let name = String::from_utf16_lossy(&p.szExeFile[..end]).to_ascii_lowercase();
            result = accept(p.th32ProcessID, &name);
            valid = Process32NextW(snapshot, &mut p);
        }
        CloseHandle(snapshot);
        result
    }
}
fn key(vk: u16, up: bool) -> INPUT {
    let ext = matches!(
        vk,
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_DELETE
    );
    let flags = if ext { KEYEVENTF_EXTENDEDKEY } else { 0 } | if up { KEYEVENTF_KEYUP } else { 0 };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
// Windows only lets the process behind the latest input bring a window forward.
// The shortcut belongs to the keyboard worker, so send an empty mouse event first.
pub fn allow_foreground() {
    send(&[INPUT {
        r#type: INPUT_MOUSE,
        ..Default::default()
    }]);
}
// Paste at the cursor in the foreground app.
pub fn paste() -> bool {
    // The dictation shortcut may still be held. Other modifiers would change the paste.
    for _ in 0..50 {
        if ![VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(held) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut seq = vec![key(b'V' as u16, false), key(b'V' as u16, true)];
    if !held(VK_CONTROL) {
        seq.insert(0, key(VK_CONTROL, false));
        seq.push(key(VK_CONTROL, true));
    }
    send(&seq)
}
fn send(inputs: &[INPUT]) -> bool {
    // SAFETY: SendInput reads exactly this many initialized INPUT records.
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        ) == inputs.len() as u32
    }
}
fn held(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}
fn chord(k: u16, mods: &[u16]) {
    let missing = mods
        .iter()
        .filter(|m| !held(**m))
        .copied()
        .collect::<Vec<_>>();
    let mut seq = missing.iter().map(|m| key(*m, false)).collect::<Vec<_>>();
    seq.extend([key(k, false), key(k, true)]);
    seq.extend(missing.iter().rev().map(|m| key(*m, true)));
    send(&seq);
}
fn perform(a: Action) {
    match a {
        Action::Stroke { key, modifier, .. } => {
            use KeyCode::*;
            let vk = match key {
                Left => VK_LEFT,
                Right => VK_RIGHT,
                Up => VK_UP,
                Down => VK_DOWN,
                Home => VK_HOME,
                End => VK_END,
                PageUp => VK_PRIOR,
                PageDown => VK_NEXT,
                Delete => VK_DELETE,
                Backspace => VK_BACK,
                Escape => VK_ESCAPE,
                Enter => VK_RETURN,
            };
            chord(
                vk,
                if modifier == Some(Modifier::Ctrl) {
                    &[VK_CONTROL]
                } else {
                    &[]
                },
            );
        }
        Action::ToggleCaps => chord(VK_CAPITAL, &[]),
    }
}
// Keep Escape inside the existing foreground and game safety checks.
static RECORDING: AtomicBool = AtomicBool::new(false);

struct Hook {
    hwnd: isize,
    router: Router,
    down: HashSet<u32>,
    clock: Instant,
    quick: bool,
    voice: bool,
    space_held: bool,
    escape_held: bool,
}
thread_local! {static HOOK:RefCell<Option<Hook>>=const{RefCell::new(None)};}
fn position(scan: u32) -> Option<char> {
    match scan {
        0x01 => Some('\x1b'),
        0x0e => Some('\x08'),
        0x39 => Some(' '),
        0x10..=0x19 => Some(b"qwertyuiop"[scan as usize - 0x10] as char),
        0x1e..=0x28 => Some(b"asdfghjkl;'"[scan as usize - 0x1e] as char),
        0x2c..=0x34 => Some(b"zxcvbnm,."[scan as usize - 0x2c] as char),
        _ => None,
    }
}
fn space_enabled(quick: bool, voice: bool, win: bool, ctrl: bool) -> bool {
    (quick && win && !ctrl) || (voice && ctrl && !win)
}

#[test]
fn reserve_only_enabled_space_chords() {
    for quick in [true, false] {
        for voice in [true, false] {
            assert_eq!(space_enabled(quick, voice, true, false), quick);
            assert_eq!(space_enabled(quick, voice, false, true), voice);
            assert!(!space_enabled(quick, voice, true, true));
            assert!(!space_enabled(quick, voice, false, false));
        }
    }
}

impl Hook {
    fn event(&mut self, e: &KBDLLHOOKSTRUCT) -> bool {
        let up = e.flags & LLKHF_UP != 0;
        let vk = e.vkCode as u16;
        if vk == VK_ESCAPE {
            if self.escape_held {
                self.escape_held = !up;
                return true;
            }
            if !up
                && RECORDING.load(Ordering::Acquire)
                && ![VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
                    .into_iter()
                    .any(held)
            {
                self.escape_held = true;
                println!("cancel");
                return true;
            }
        }
        if vk == VK_SPACE && self.space_held {
            self.space_held = !up;
            return true;
        }
        let win = held(VK_LWIN) || held(VK_RWIN);
        let ctrl = held(VK_CONTROL);
        if vk == VK_SPACE
            && !up
            && !held(VK_SHIFT)
            && !held(VK_MENU)
            && space_enabled(self.quick, self.voice, win, ctrl)
        {
            self.space_held = true;
            if win {
                // Windows opens Start when Win is released without another key.
                send(&[key(0xE8, false), key(0xE8, true)]);
            }
            println!("{}", if win { "capture" } else { "voice" });
            return true;
        }
        // Keep the Space up and repeat events paired with the original down
        // even when opening Quick Capture changes the foreground window.
        if self.hwnd == 0 || self.hwnd != unsafe { GetForegroundWindow() } as isize {
            return false;
        }
        let ev = if vk == VK_CAPITAL {
            if up { Event::HyperUp } else { Event::HyperDown }
        } else {
            let Some(c) = position(e.scanCode) else {
                return false;
            };
            if (ctrl || win || held(VK_MENU)) && !self.down.contains(&e.scanCode) {
                return false;
            }
            if up {
                self.down.remove(&e.scanCode);
                Event::Up(c)
            } else if !self.down.insert(e.scanCode) {
                Event::Repeat(c, held(VK_SHIFT))
            } else {
                Event::Down(c, held(VK_SHIFT))
            }
        };
        match self.router.route(ev, self.clock.elapsed()) {
            Output::Pass => false,
            Output::Invoke(a) | Output::Press(a) | Output::Repeat(a) => {
                perform(a);
                true
            }
            _ => true,
        }
    }
}
unsafe extern "system" fn callback(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: WH_KEYBOARD_LL supplies a KBDLLHOOKSTRUCT for HC_ACTION.
        let e = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if e.flags & LLKHF_INJECTED == 0
            // Another key can arrive while SendInput runs below this frame. Let it through.
            && HOOK.with(|h| {
                h.try_borrow_mut()
                    .is_ok_and(|mut h| h.as_mut().is_some_and(|h| h.event(e)))
            })
        {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, w, l) }
}
pub fn run() {
    static STOP: AtomicBool = AtomicBool::new(false);
    std::thread::spawn(|| {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            RECORDING.store(line == "recording", Ordering::Release);
        }
        STOP.store(true, Ordering::Release);
    });
    let args = std::env::args().collect::<HashSet<_>>();
    let games = games();
    let global = args.contains("--quick") || args.contains("--voice");
    let hyper = args.contains("--hyper");
    let mut renewed = Instant::now();
    let mut hook: HHOOK = null_mut();
    let mut last = None;
    println!("ready");
    while !STOP.load(Ordering::Acquire) {
        if last.is_none_or(|t: Instant| t.elapsed() > Duration::from_millis(200)) {
            last = Some(Instant::now());
            let target = allowed(&games)
                .map(|hwnd| if hyper { hwnd } else { 0 })
                .filter(|hwnd| global || *hwnd != 0);
            if let Some(hwnd) = target {
                HOOK.with(|h| {
                    let mut state = h.borrow_mut();
                    let h = state.get_or_insert_with(|| Hook {
                        hwnd,
                        router: Router::default(),
                        down: HashSet::new(),
                        clock: Instant::now(),
                        quick: args.contains("--quick"),
                        voice: args.contains("--voice"),
                        space_held: false,
                        escape_held: false,
                    });
                    if h.hwnd != hwnd {
                        h.hwnd = hwnd;
                        h.router = Router::default();
                        h.down.clear();
                    }
                });
                // Windows can silently discard a timed-out low-level hook.
                // Install its successor before retiring it, preserving held keys.
                if hook.is_null() || renewed.elapsed() >= Duration::from_secs(10) {
                    let next = unsafe {
                        SetWindowsHookExW(
                            WH_KEYBOARD_LL,
                            Some(callback),
                            GetModuleHandleW(null_mut()),
                            0,
                        )
                    };
                    if !next.is_null() {
                        if !hook.is_null() {
                            unsafe { UnhookWindowsHookEx(hook) };
                        }
                        hook = next;
                        renewed = Instant::now();
                    }
                }
            } else if !hook.is_null() {
                unsafe { UnhookWindowsHookEx(hook) };
                hook = null_mut();
                HOOK.with(|h| *h.borrow_mut() = None);
            }
        }
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    if !hook.is_null() {
        unsafe { UnhookWindowsHookEx(hook) };
    }
}

// Identify a native edit control so later corrections in it can be learned.
// Returns -1 while Catcher's own editor has focus.
#[cfg(any(feature = "speech", test))]
pub fn target() -> isize {
    unsafe {
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(0, &mut gui) == 0 || gui.hwndFocus.is_null() {
            return 0;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(gui.hwndFocus, &mut pid);
        if pid == std::process::id() {
            return -1;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(gui.hwndFocus, class.as_mut_ptr(), 64);
        if n <= 0 {
            return 0;
        }
        let name = String::from_utf16_lossy(&class[..n as usize]).to_ascii_lowercase();
        if !(name=="edit" || name.starts_with("richedit"))
            // ES_PASSWORD or ES_READONLY
            || GetWindowLongW(gui.hwndFocus, GWL_STYLE) & 0x820 != 0
        {
            return 0;
        }
        gui.hwndFocus as isize
    }
}
// Insert at the cursor in use when the transcript is ready. Returns None if
// nothing was pasted, or whether the field was seen to change.
#[cfg(any(feature = "speech", test))]
pub fn insert() -> Option<bool> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() || target() == -1 || game_running(&games()) {
        return None;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == std::process::id() {
        return None;
    }
    let ui = crate::capture_windows::automation().ok()?;
    let field = unsafe { ui.GetFocusedElement() }.ok();
    if let Some(field) = &field
        && unsafe { field.CurrentIsPassword() }.is_ok_and(|v| v.as_bool())
    {
        return None;
    }
    let value = || field.as_ref().and_then(crate::capture_windows::read);
    let before = value();
    if unsafe { GetForegroundWindow() } != hwnd || !paste() {
        return None;
    }
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(30));
        if before.is_some() && value() != before {
            return Some(true);
        }
        if before.is_none() {
            break;
        }
    }
    Some(false)
}

// Only short, whole-field dictations in the same supported native control.
#[cfg(feature = "speech")]
pub fn dictated_field(original: isize) -> Option<String> {
    if original <= 0 || target() != original {
        return None;
    }
    let mut buf = [0u16; 1066];
    let mut len = 0;
    // WM_GETTEXT is marshalled by Windows. Reject truncation and hung controls.
    if unsafe {
        SendMessageTimeoutW(
            original as HWND,
            WM_GETTEXT,
            buf.len(),
            buf.as_mut_ptr() as isize,
            SMTO_ABORTIFHUNG,
            150,
            &mut len,
        )
    } == 0
        || len == 0
        || len >= buf.len() - 1
        || target() != original
    {
        return None;
    }
    String::from_utf16(&buf[..len]).ok()
}

// Focus a field elsewhere during the pause, then check what arrived there.
#[test]
#[ignore]
fn pastes_the_clipboard_at_the_cursor() {
    std::thread::sleep(Duration::from_secs(2));
    println!("insert: {:?}", insert());
}
