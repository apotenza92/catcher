//! Platform-independent routing. The host supplies monotonic time and physical key events.
#![forbid(unsafe_code)]

use std::{collections::BTreeMap, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
}

impl Default for Platform {
    fn default() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Mac
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCode {
    Left,
    Down,
    Up,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    Enter,
    Escape,
}
impl KeyCode {
    fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Down => "Down",
            Self::Up => "Up",
            Self::Right => "Right",
            Self::Home => "Home",
            Self::End => "End",
            Self::PageUp => "Page Up",
            Self::PageDown => "Page Down",
            Self::Backspace => "Backspace",
            Self::Delete => "Delete",
            Self::Enter => "Enter",
            Self::Escape => "Escape",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    Command,
    Ctrl,
    Option,
}
impl Modifier {
    fn label(self) -> &'static str {
        match self {
            Self::Command => "Command",
            Self::Ctrl => "Ctrl",
            Self::Option => "Option",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Stroke {
        key: KeyCode,
        modifier: Option<Modifier>,
        shift: bool,
    },
    PastePlain,
    ToggleCaps,
    Desktop(u8),
    NextDesktop,
    PreviousDesktop,
    Arrange,
}

impl Action {
    pub fn label(self) -> String {
        match self {
            Self::Stroke {
                key,
                modifier,
                shift,
            } => [
                modifier.map(Modifier::label),
                shift.then_some("Shift"),
                Some(key.label()),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" + "),
            Self::PastePlain => "Paste plain text".into(),
            Self::ToggleCaps => "Toggle Caps Lock".into(),
            Self::Desktop(n) => format!("Desktop {n}"),
            Self::NextDesktop => "Next desktop".into(),
            Self::PreviousDesktop => "Previous desktop".into(),
            Self::Arrange => "Arrange windows".into(),
        }
    }
}

// Printable keys use their lowercase US positions. Control characters represent
// Tab, Escape and Backspace. Adapters translate scan codes, not typed text.
pub fn binding(os: Platform, key: char, shift: bool) -> Option<Action> {
    let mac = os == Platform::Mac;
    let word = Some(if mac {
        Modifier::Option
    } else {
        Modifier::Ctrl
    });
    let (key, modifier) = match key {
        'h' => (KeyCode::Left, None),
        'j' => (KeyCode::Down, None),
        'k' => (KeyCode::Up, None),
        'l' => (KeyCode::Right, None),
        ';' => (KeyCode::Left, word),
        '\'' => (KeyCode::Right, word),
        'i' if mac => (KeyCode::Left, Some(Modifier::Command)),
        'o' if mac => (KeyCode::Right, Some(Modifier::Command)),
        'i' => (KeyCode::Home, None),
        'o' => (KeyCode::End, None),
        'u' => (KeyCode::PageUp, None),
        'p' => (KeyCode::PageDown, None),
        'a' if shift => return Some(Action::Arrange),
        _ if shift => return None,
        'n' => (KeyCode::Backspace, word),
        'm' => (KeyCode::Backspace, None),
        ',' | '\x08' => (KeyCode::Delete, None),
        '.' => (KeyCode::Delete, word),
        ' ' => (KeyCode::Enter, None),
        'v' => return Some(Action::PastePlain),
        '\x1b' => return Some(Action::ToggleCaps),
        '1'..='9' => return Some(Action::Desktop(key as u8 - b'0')),
        '\t' => return Some(Action::NextDesktop),
        '`' => return Some(Action::PreviousDesktop),
        _ => return None,
    };
    Some(Action::Stroke {
        key,
        modifier,
        shift,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    HyperDown,
    HyperUp,
    Down(char, bool),
    Repeat(char, bool),
    Up(char),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Pass,
    Consume,
    Press(Action),
    Repeat(Action),
    Release(Action),
    Invoke(Action),
}

#[derive(Default)]
pub struct Router {
    pub platform: Platform,
    pressed_at: Option<Duration>,
    used: bool,
    held: BTreeMap<char, Action>,
    paused: bool,
}

impl Router {
    /// Run before disconnecting a hook, losing focus or changing profiles.
    pub fn reset(&mut self) -> Vec<Output> {
        self.pressed_at = None;
        std::mem::take(&mut self.held)
            .into_values()
            .filter(|a| matches!(a, Action::Stroke { .. }))
            .map(Output::Release)
            .collect()
    }

    pub fn set_paused(&mut self, paused: bool) -> Vec<Output> {
        if self.paused == paused {
            return vec![];
        }
        self.paused = paused;
        self.reset()
    }

    pub fn route(&mut self, event: Event, now: Duration) -> Output {
        use Event::*;
        use Output::{Consume, Invoke, Pass, Press, Release};
        if self.paused {
            return Pass;
        }
        match event {
            HyperDown => {
                if self.pressed_at.is_none() {
                    self.pressed_at = Some(now);
                    self.used = false;
                }
                Consume
            }
            HyperUp => match self.pressed_at.take() {
                None => Pass,
                Some(start) if !self.used && now.saturating_sub(start) < Duration::from_secs(1) => {
                    Invoke(Action::Stroke {
                        key: KeyCode::Escape,
                        modifier: None,
                        shift: false,
                    })
                }
                _ => Consume,
            },
            Down(k, shift) => {
                if self.pressed_at.is_none() {
                    return Pass;
                }
                self.used = true;
                if self.held.contains_key(&k) {
                    return Consume;
                }
                let Some(action) = binding(self.platform, k, shift) else {
                    return Pass;
                };
                self.held.insert(k, action);
                if matches!(action, Action::Stroke { .. }) {
                    Press(action)
                } else {
                    Invoke(action)
                }
            }
            Repeat(k, shift) => match self.held.get_mut(&k) {
                None => Pass,
                Some(action @ Action::Stroke { .. }) => {
                    if let Some(new @ Action::Stroke { .. }) = binding(self.platform, k, shift) {
                        *action = new;
                    }
                    Output::Repeat(*action)
                }
                Some(_) => Consume,
            },
            Up(k) => match self.held.remove(&k) {
                None => Pass,
                Some(a @ Action::Stroke { .. }) => Release(a),
                Some(_) => Consume,
            },
        }
    }
}
