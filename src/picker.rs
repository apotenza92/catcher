//! Inline Quick Capture destinations.
use crate::{capture::APPS, *};
use rune::Color;

fn step(apps: &[usize], current: usize, back: bool) -> Option<usize> {
    let n = apps.len();
    if n == 0 {
        return None;
    }
    let Some(position) = apps.iter().position(|i| *i == current) else {
        return if back { apps.last() } else { apps.first() }.copied();
    };
    Some(apps[(position + if back { n - 1 } else { 1 }) % n])
}

pub fn shortcut(e: &KeyEvent) -> Option<char> {
    let m = e.mods;
    if m.shift {
        return None;
    }
    let alt_key = !cfg!(target_os = "macos") && m.alt && !m.ctrl && !m.logo && !m.cmd;
    match &e.key {
        Key::Command(c) if !m.alt => Some(*c),
        Key::Text(t) if alt_key && t.len() == 1 => t.chars().next().map(|c| c.to_ascii_lowercase()),
        _ => None,
    }
}
pub trait Host: Sized + 'static {
    const FIELD: &'static str;
    fn available(&self) -> &[usize];
    fn current(&self) -> usize;
    fn select(&mut self, index: usize);
    fn draft(&mut self) -> &mut TextEdit;
    fn choose(&mut self, index: usize, tx: &mut Tx) {
        self.select(index);
        tx.scroll_into_view(APPS[index]);
        tx.settle();
        tx.request_urgent_frame();
        tx.focus(Self::FIELD, true);
    }
    fn route_key(&mut self, e: &KeyEvent, tx: &mut Tx) -> bool {
        let m = e.mods;
        let plain = !m.ctrl && !m.cmd && !m.alt && !m.logo;
        if let Some(c) = shortcut(e)
            && let Some(i) = c
                .to_digit(10)
                .and_then(|n| n.checked_sub(1))
                .map(|n| n as usize)
            && let Some(&i) = self.available().get(i)
        {
            self.choose(i, tx);
            return true;
        }
        let grave = matches!(&e.key,Key::Text(t) if t=="`");
        let cycle = plain && (e.key == Key::Tab || (grave && !m.shift));
        if cycle {
            if let Some(i) = step(self.available(), self.current(), grave || m.shift) {
                self.choose(i, tx);
            }
            return true;
        }
        if (grave || e.is_command('`')) && m.ctrl && !m.alt && !m.shift && !m.logo {
            self.draft().insert("`");
            return true;
        }
        false
    }
}

pub fn strip<S: Host>(host: &S, fg: Color) -> El {
    if host.available().is_empty() {
        return text("No supported apps found")
            .font(TextStyle::new(12., 450.))
            .color(fg);
    }
    let selected = host.current();
    let (selected_bg, selected_fg) = if fg.luminance() > 0.5 {
        (Color::WHITE, Color::BLACK)
    } else {
        (Color::BLACK, Color::WHITE)
    };
    let mut apps = row()
        .key("app-pill")
        .items_center()
        .gap(1.)
        .h(28.)
        .px(2.)
        .radius(14.)
        .fill(fg.alpha(0.075));
    for &i in host.available() {
        let name = APPS[i];
        let active = i == selected;
        let label = if active { selected_fg } else { fg };
        let icon = if let Some(shape) = app_icons::get(i) {
            let side = app_icons::SIDE as f32;
            rune::canvas(shape.clone()).size(side, side)
        } else {
            el().size(16., 16.)
                .center()
                .radius(5.)
                .fill(label.alpha(0.10))
                .child(
                    text(["T3", "G", "C", "H"][i])
                        .font(TextStyle::new(10., 650.))
                        .color(label),
                )
        };
        apps = apps.child(
            row()
                .key(name)
                .gap(3.)
                .items_center()
                .child(icon)
                .label(name)
                .role("button")
                .h(24.)
                .px(4.)
                .radius(12.)
                .center()
                .fill(if active {
                    selected_bg
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if active { selected_bg } else { fg.alpha(0.12) })
                .child(
                    text(name)
                        .font(TextStyle::new(13., if active { 650. } else { 450. }))
                        .color(label),
                )
                .on_press(move |s: &mut S, tx: &mut Tx| s.choose(i, tx)),
        );
    }
    row()
        .key("destinations")
        .h(28.)
        .shrink()
        .min_w(0.)
        .scroll_x()
        .scroll_x_wheel(true)
        .child(apps)
}
#[cfg(test)]
struct TestHost(TextEdit, usize, Vec<usize>);
#[cfg(test)]
impl Host for TestHost {
    fn available(&self) -> &[usize] {
        &self.2
    }
    const FIELD: &'static str = "entry";
    fn current(&self) -> usize {
        self.1
    }
    fn select(&mut self, index: usize) {
        self.1 = index;
    }
    fn draft(&mut self) -> &mut TextEdit {
        &mut self.0
    }
}
#[test]
fn vertical_wheel_scrolls_overflowing_apps_sideways() {
    use rune::{Env, Runtime, WheelEvent};
    let mut rt = Runtime::new(
        TestHost(TextEdit::new(""), 0, vec![0, 1, 2, 3]),
        |s, _| row().w_full().child(strip::<TestHost>(s, Color::WHITE)),
        (140., 32.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    rt.frame(0.02);
    let before = rt.find("ChatGPT").unwrap();
    rt.wheel_event(WheelEvent::new(0., -60.).at(30., 14.).notch(true));
    for _ in 0..60 {
        rt.frame(1. / 60.);
    }
    let after = rt.find("ChatGPT").unwrap();
    assert!(after.0 < before.0 - 45., "{before:?} -> {after:?}");
    assert_eq!(before.1, after.1);
    assert_eq!(rt.state.1, 0);
}

#[test]
fn cycle_preserves_destination_ids_and_skips_gaps() {
    assert_eq!(step(&[], 0, false), None);
    assert_eq!(step(&[1, 3], 1, false), Some(3));
    assert_eq!(step(&[1, 3], 1, true), Some(3));
    assert_eq!(step(&[1, 3], 3, false), Some(1));
    assert_eq!(step(&[3], 0, true), Some(3));
}
