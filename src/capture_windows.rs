//! Quick Capture handoff on Windows. Each app opens a new chat from a link that
//! carries the prompt. UI Automation then finds that exact prompt and presses Send.
use crate::capture::{BLOCKED, prompt_link, same_prompt, text_before};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
        UI::{
            Accessibility::*,
            Shell::{
                ASSOCF_IS_PROTOCOL, ASSOCSTR_DEFAULTICON, ASSOCSTR_EXECUTABLE, AssocQueryStringW,
                ShellExecuteW,
            },
            WindowsAndMessaging::{
                EnumWindows, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
                IsWindowVisible, SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow,
            },
        },
    },
    core::{BOOL, BSTR, HSTRING, Interface, PWSTR, Result, w},
};

const SEND: [&[&str]; 3] = [
    &["submit message", "send message"],
    &["send", "send prompt", "send message"],
    &["send message", "send"],
];

fn is_app(name: &str, target: usize) -> bool {
    match target {
        0 => name.starts_with("t3 code") || name.starts_with("t3-code") || name == "t3code",
        1 => name == "chatgpt" || name == "codex",
        _ => name == "claude",
    }
}

fn is_composer(label: &str, target: usize) -> bool {
    let label = label.to_lowercase();
    let names: &[&str] = match target {
        0 => &["new thread"],
        1 => &["ask chatgpt", "ask anything", "message chatgpt"],
        _ => &[
            "write your prompt to claude",
            "message claude",
            "how can i help",
            "reply to claude",
        ],
    };
    names.iter().any(|name| label.contains(name))
}

pub fn automation() -> Result<IUIAutomation> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        if let Ok(ui) = ui.cast::<IUIAutomation2>() {
            let _ = ui.SetConnectionTimeout(2000);
            let _ = ui.SetTransactionTimeout(2000);
        }
        Ok(ui)
    }
}

pub fn read(field: &IUIAutomationElement) -> Option<String> {
    unsafe {
        let text = if let Ok(value) =
            field.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        {
            value.CurrentValue().ok()?.to_string()
        } else {
            field
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .ok()?
                .DocumentRange()
                .ok()?
                .GetText(-1)
                .ok()?
                .to_string()
        };
        Some(text.replace("\r\n", "\n").replace('\r', "\n"))
    }
}

fn process_name(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        result.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(Path::new(&path).file_stem()?.to_str()?.to_lowercase())
    }
}

fn windows(target: usize) -> Vec<HWND> {
    unsafe extern "system" fn visit(hwnd: HWND, list: LPARAM) -> BOOL {
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            // SAFETY: EnumWindows returns before the borrowed vector goes out of scope.
            unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(hwnd);
        }
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut all as *mut _ as isize)) };
    all.retain(|&hwnd| process_name(hwnd).is_some_and(|name| is_app(&name, target)));
    all
}

struct Controls {
    files: Vec<String>,
    send: Option<IUIAutomationElement>,
    busy: bool,
}

struct Handoff {
    ui: IUIAutomation,
    target: usize,
}

impl Handoff {
    fn any(&self, kinds: &[UIA_CONTROLTYPE_ID]) -> Result<IUIAutomationCondition> {
        let mut result: Option<IUIAutomationCondition> = None;
        for kind in kinds {
            let next = unsafe {
                self.ui
                    .CreatePropertyCondition(UIA_ControlTypePropertyId, &kind.0.into())?
            };
            result = Some(match result {
                Some(prior) => unsafe { self.ui.CreateOrCondition(&prior, &next)? },
                None => next,
            });
        }
        Ok(result.unwrap())
    }

    fn all(
        &self,
        root: &IUIAutomationElement,
        kinds: &[UIA_CONTROLTYPE_ID],
    ) -> Vec<IUIAutomationElement> {
        let find = || -> Result<Vec<_>> {
            unsafe {
                let found = root.FindAll(TreeScope_Descendants, &self.any(kinds)?)?;
                (0..found.Length()?).map(|i| found.GetElement(i)).collect()
            }
        };
        find().unwrap_or_default()
    }

    fn composer(&self, accept: impl Fn(&str) -> bool) -> Option<(HWND, IUIAutomationElement)> {
        for hwnd in windows(self.target) {
            let Ok(root) = (unsafe { self.ui.ElementFromHandle(hwnd) }) else {
                continue;
            };
            for field in self.all(&root, &[UIA_EditControlTypeId, UIA_DocumentControlTypeId]) {
                let label = unsafe { field.CurrentName() }
                    .unwrap_or_default()
                    .to_string();
                if is_composer(&label, self.target) && read(&field).is_some_and(|v| accept(&v)) {
                    return Some((hwnd, field));
                }
            }
        }
        None
    }

    // Layouts nest Send at different depths as a composer grows. Climb until
    // its button and every expected attachment are in view.
    fn controls(&self, field: &IUIAutomationElement, files: usize) -> Option<Controls> {
        let walker = unsafe { self.ui.ControlViewWalker().ok()? };
        let mut root = field.clone();
        let mut last = None;
        for _ in 0..9 {
            root = unsafe { walker.GetParentElement(&root).ok()? };
            let kind = unsafe { root.CurrentControlType().ok()? };
            if kind == UIA_WindowControlTypeId || kind == UIA_DocumentControlTypeId {
                break;
            }
            let mut found = 0;
            let mut controls = Controls {
                files: vec![],
                send: None,
                busy: false,
            };
            for item in self.all(
                &root,
                &[UIA_ButtonControlTypeId, UIA_ProgressBarControlTypeId],
            ) {
                if unsafe { item.CurrentControlType() }.ok() == Some(UIA_ProgressBarControlTypeId) {
                    controls.busy = true;
                    continue;
                }
                let name = unsafe { item.CurrentName() }
                    .unwrap_or_default()
                    .to_string();
                if let Some(file) = name.strip_prefix("Remove ") {
                    controls.files.push(file.into());
                }
                if SEND[self.target].contains(&name.to_lowercase().as_str()) {
                    found += 1;
                    if unsafe { item.CurrentIsEnabled() }.is_ok_and(|v| v.as_bool()) {
                        controls.send = Some(item);
                    }
                }
            }
            controls.busy |= found > 1;
            let done = found > 0 && controls.files.len() >= files;
            last = Some(controls);
            if done {
                break;
            }
        }
        last
    }

    fn focus(&self, hwnd: HWND, field: &IUIAutomationElement) -> bool {
        for attempt in 0..40 {
            unsafe {
                if GetForegroundWindow() == hwnd
                    && field.CurrentHasKeyboardFocus().is_ok_and(|v| v.as_bool())
                {
                    return true;
                }
                if attempt % 10 == 0 {
                    raise(hwnd);
                    let _ = field.SetFocus();
                }
            }
            pause(50);
        }
        false
    }

    fn deliver(&self, draft: &str, files: &[PathBuf]) -> Option<i32> {
        let names: Vec<String> = files
            .iter()
            .map(|f| Some(f.file_name()?.to_str()?.to_owned()))
            .collect::<Option<_>>()?;
        // Windows limits a link's length. Open with the start, then fill in the rest.
        let whole = if draft.is_empty() { &names[0] } else { draft };
        let mut seed: String = whole.chars().take(1200).collect();
        while prompt_link(&seed, self.target).len() > 1900 {
            let half = seed.chars().count() * 3 / 4;
            seed = seed.chars().take(half).collect();
        }
        let running = !windows(self.target).is_empty();
        open(&prompt_link(&seed, self.target))?;

        let deadline = Instant::now() + Duration::from_secs(if running { 25 } else { 60 });
        let doubled = format!("{seed}{seed}");
        let mut blocked: Option<Instant> = None;
        let mut seen: Option<Instant> = None;
        let mut raised = false;
        let (mut hwnd, mut field) = loop {
            // A failed attempt can leave the same prompt behind. Claude appends to it.
            if let Some(found) =
                self.composer(|v| same_prompt(v, &seed) || same_prompt(v, &doubled))
            {
                break found;
            }
            if let Some((_, other)) = self.composer(|v| text_before(&seed, v).is_some()) {
                if blocked.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(1)
                    && let Some(value) = read(&other)
                    && let Some(before) = text_before(&seed, &value)
                {
                    // Never send or discard someone's draft. Take the new prompt back out.
                    if let Ok(pattern) = unsafe {
                        other.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    } {
                        let _ = unsafe { pattern.SetValue(&BSTR::from(before)) };
                    }
                    pause(100);
                    return Some(BLOCKED);
                }
            } else {
                blocked = None;
            }
            if Instant::now() >= deadline {
                return None;
            }
            // Claude doesn't load its page until its window has been in front.
            if !raised
                && let Some(&hwnd) = windows(self.target).first()
                && seen.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(1)
            {
                raised = true;
                raise(hwnd);
            }
            pause(60);
        };
        if !self.controls(&field, 0)?.files.is_empty() {
            return None;
        }
        if !same_prompt(&read(&field)?, draft) {
            unsafe {
                field
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .ok()?
                    .SetValue(&BSTR::from(draft))
                    .ok()?;
            }
            (hwnd, field) = (0..60).find_map(|_| {
                pause(50);
                self.composer(|v| same_prompt(v, draft))
            })?;
        }
        if !files.is_empty() {
            // Files can only arrive through the clipboard, which needs the composer focused.
            if !self.focus(hwnd, &field) {
                return None;
            }
            let offer = rune::ClipboardOffer::new().files(files.to_vec());
            rune::clipboard::clipboard_write_formats(offer).ok()?;
            if unsafe { GetForegroundWindow() } != hwnd || !crate::windows_keys::paste() {
                return None;
            }
        }
        let buttons = buttons(&names, self.target);
        let limit = Instant::now()
            + Duration::from_secs(match (files.is_empty(), self.target) {
                (true, 1) => 25,
                (true, _) => 8,
                _ => 45,
            });
        // ChatGPT can drop a press while it reconnects, leaving the whole prompt in place.
        let (retries, wait) = match (files.is_empty(), self.target) {
            (_, 1) => (10, 2),
            (true, _) => (0, 8),
            _ => (1, 4),
        };
        let mut stable: Option<Instant> = None;
        let mut presses = 0;
        while Instant::now() < limit {
            let ready = read(&field).and_then(|value| {
                let controls = self.controls(&field, buttons)?;
                let matched = if files.is_empty() {
                    controls.files.is_empty() && same_prompt(&value, draft)
                } else {
                    attached(&controls.files, &names, draft, &value, self.target)
                };
                (!controls.busy && matched)
                    .then_some(controls.send)
                    .flatten()
            });
            let Some(send) = ready else {
                stable = None;
                // The page may have rebuilt the composer. Follow the same prompt.
                if read(&field).is_none()
                    && let Some(found) = self.composer(|v| same_prompt(v, draft))
                {
                    field = found.1;
                }
                pause(50);
                continue;
            };
            let settle = if files.is_empty() { 50 } else { 250 };
            if stable.get_or_insert_with(Instant::now).elapsed() < Duration::from_millis(settle) {
                pause(30);
                continue;
            }
            unsafe {
                send.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .ok()?
                    .Invoke()
                    .ok()?;
            }
            presses += 1;
            // Sent means the prompt and every attachment have left the composer.
            let cleared = || {
                if self
                    .composer(|v| !v.trim().is_empty() && same_prompt(v, draft))
                    .is_some()
                {
                    return false;
                }
                files.is_empty()
                    || self.composer(|_| true).is_none_or(|(_, field)| {
                        self.controls(&field, buttons)
                            .is_some_and(|c| c.files.is_empty())
                    })
            };
            let pressed = Instant::now();
            while pressed.elapsed() < Duration::from_secs(wait) {
                pause(60);
                if cleared() {
                    // A page reload can hide the composer for a moment.
                    pause(100);
                    if cleared() {
                        return Some(0);
                    }
                }
            }
            // An app can also ignore Send while a file finishes uploading. If nothing
            // left the composer, check it from the start before pressing again.
            if presses > retries {
                return None;
            }
            stable = None;
        }
        None
    }
}

fn raise(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        if GetForegroundWindow() != hwnd {
            crate::windows_keys::allow_foreground();
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

// A Store handler exposes an indirect icon resource instead of a filesystem
// executable. Resolve the exact registered package for the current user.
pub fn destination(target: usize, scheme: &str) -> Option<PathBuf> {
    let query = |kind| {
        let mut buf = [0u16; 4096];
        let mut len = buf.len() as u32;
        unsafe {
            AssocQueryStringW(
                ASSOCF_IS_PROTOCOL,
                kind,
                &HSTRING::from(scheme),
                None,
                Some(PWSTR(buf.as_mut_ptr())),
                &mut len,
            )
        }
        .ok()
        .ok()?;
        String::from_utf16(buf.get(..len.checked_sub(1)? as usize)?).ok()
    };
    for kind in [ASSOCSTR_EXECUTABLE, ASSOCSTR_DEFAULTICON] {
        let Some(value) = query(kind) else { continue };
        if let Some((package, _)) = value.strip_prefix("@{").and_then(|s| s.split_once('?')) {
            if package.contains(['/', '\\']) {
                continue;
            }
            let subkey = format!(
                r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages\{package}"
            );
            let root: String = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
                .open_subkey(subkey)
                .ok()?
                .get_value("PackageRootFolder")
                .ok()?;
            let names: &[&str] = match target {
                0 => &["T3 Code.exe", "T3 Code (Nightly).exe"],
                1 => &["ChatGPT.exe", "Codex.exe"],
                _ => &["Claude.exe"],
            };
            for name in names {
                let path = Path::new(&root).join("app").join(name);
                if path.is_file() {
                    return Some(path);
                }
            }
        } else {
            let raw = value
                .rsplit_once(',')
                .filter(|(_, n)| n.trim().parse::<i32>().is_ok())
                .map_or(value.as_str(), |(p, _)| p);
            let path = PathBuf::from(raw.trim_matches('"'));
            if path.is_absolute()
                && path.is_file()
                && path
                    .file_stem()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| is_app(&name.to_lowercase(), target))
            {
                return Some(path);
            }
        }
    }
    None
}

fn open(link: &str) -> Option<()> {
    let scheme = link.split(':').next()?;
    let target = ["t3code", "codex", "claude"]
        .iter()
        .position(|s| *s == scheme)?;
    destination(target, scheme)?;
    unsafe {
        let result = ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(link),
            None,
            None,
            SW_SHOWNORMAL,
        );
        (result.0 as isize > 32).then_some(())
    }
}

// T3 Code only gives images a Remove button. Other files are inline tokens.
fn buttons(files: &[String], target: usize) -> usize {
    files
        .iter()
        .filter(|name| target != 0 || crate::attachments::is_image(Path::new(name)))
        .count()
}

fn attached(
    shown: &[String],
    expected: &[String],
    draft: &str,
    value: &str,
    target: usize,
) -> bool {
    if target == 0
        && let Some(rest) = value.strip_prefix(draft)
    {
        // T3 lists every file on its own line after the prompt, in any order.
        let mut tokens: Vec<_> = rest.lines().map(str::trim).collect();
        tokens.retain(|t| !t.is_empty());
        tokens.sort_unstable();
        let mut names: Vec<_> = expected.iter().map(String::as_str).collect();
        names.sort_unstable();
        if tokens == names {
            return shown.len() == buttons(expected, 0)
                && shown.iter().all(|n| expected.contains(n));
        }
    }
    let mut pending = expected.to_vec();
    shown.len() == expected.len()
        && same_prompt(value, draft)
        && shown.iter().all(|name| {
            let at = pending.iter().position(|file| renamed(name, file, target));
            at.map(|i| pending.remove(i)).is_some()
        })
}

fn renamed(shown: &str, file: &str, target: usize) -> bool {
    if shown == file {
        return true;
    }
    match target {
        1 => {
            // ChatGPT numbers a name it has already received and converts images to WebP.
            let (stem, ext) = shown.rsplit_once('.').unwrap_or((shown, ""));
            let stem = stem
                .strip_suffix(')')
                .and_then(|s| s.rsplit_once('('))
                .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                .map_or(stem, |(s, _)| s);
            let (original, kind) = file.rsplit_once('.').unwrap_or((file, ""));
            stem == original
                && (ext == kind
                    || ext == "webp"
                        && ["png", "jpg", "jpeg"].contains(&kind.to_ascii_lowercase().as_str()))
        }
        2 => shown.split_once('_').is_some_and(|(stamp, name)| {
            stamp.len() >= 10 && stamp.bytes().all(|b| b.is_ascii_digit()) && name == file
        }),
        _ => false,
    }
}

// Returns 0 when sent, 1 when unconfirmed or BLOCKED.
pub fn run(target: usize, draft: &str, files: &[PathBuf]) -> i32 {
    (target < 3 && (!draft.is_empty() || !files.is_empty()))
        .then(automation)
        .and_then(|ui| ui.ok())
        .and_then(|ui| Handoff { ui, target }.deliver(draft, files))
        .unwrap_or(1)
}

#[test]
fn attachments_match_each_app() {
    let s = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let ok = |shown: &[&str], files: &[&str], value: &str, target| {
        attached(&s(shown), &s(files), "Test", value, target)
    };
    assert!(ok(&["net.png"], &["net.png"], "Test \n\nnet.png ", 0));
    assert!(ok(
        &["net.png"],
        &["net.png", "notes.txt"],
        "Test \n\nnotes.txt \n\nnet.png ",
        0
    ));
    assert!(!ok(
        &[],
        &["net.png", "notes.txt"],
        "Test \n\nnotes.txt \n\nnet.png ",
        0
    ));
    assert!(ok(
        &["net(2).webp", "notes(1).txt"],
        &["net.png", "notes.txt"],
        "Test",
        1
    ));
    assert!(ok(&["1797909595289_net.png"], &["net.png"], "Test\n", 2));
    assert!(!ok(&["net.png"], &["net.png"], "Changed", 1));
    assert!(!ok(
        &["net.png", "net.png"],
        &["net.png", "notes.txt"],
        "Test",
        1
    ));
    assert!(!ok(&[], &["net.png"], "Test", 2));
}
