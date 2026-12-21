use catcher::{Action, Event::*, Output, Platform::*, Router, binding};
use std::time::Duration;

const NOW: Duration = Duration::ZERO;

#[test]
fn physical_positions_match_across_platforms() {
    for (key, mac, win) in [
        ('i', "Command + Left", "Home"),
        ('o', "Command + Right", "End"),
        (';', "Option + Left", "Ctrl + Left"),
        ('\'', "Option + Right", "Ctrl + Right"),
        ('n', "Option + Backspace", "Ctrl + Backspace"),
        ('.', "Option + Delete", "Ctrl + Delete"),
    ] {
        assert_eq!(binding(Mac, key, false).unwrap().label(), mac);
        assert_eq!(binding(Windows, key, false).unwrap().label(), win);
        assert_eq!(binding(Linux, key, false).unwrap().label(), win);
    }
}

#[test]
fn tap_but_not_hold_or_chord_sends_escape() {
    let mut r = Router::default();
    r.route(HyperDown, NOW);
    assert!(matches!(
        r.route(HyperUp, Duration::from_millis(90)),
        Output::Invoke(Action::Stroke {
            key: catcher::KeyCode::Escape,
            ..
        })
    ));
    r.route(HyperDown, NOW);
    assert_eq!(r.route(HyperUp, Duration::from_secs(1)), Output::Consume);
    r.route(HyperDown, NOW);
    assert_eq!(r.route(Down('q', false), NOW), Output::Pass);
    assert_eq!(r.route(HyperUp, NOW), Output::Consume);
}

#[test]
fn release_order_and_selection() {
    for os in [Mac, Windows, Linux] {
        for key in "hjkluiop;'".chars() {
            for hyper_first in [false, true] {
                let mut r = Router::default();
                r.platform = os;
                r.route(HyperDown, NOW);
                assert_eq!(
                    r.route(Down(key, false), NOW),
                    Output::Press(binding(os, key, false).unwrap())
                );
                let selected = binding(os, key, true).unwrap();
                assert_eq!(r.route(Repeat(key, true), NOW), Output::Repeat(selected));
                if hyper_first {
                    assert_eq!(r.route(HyperUp, NOW), Output::Consume);
                }
                assert_eq!(r.route(Up(key), NOW), Output::Release(selected));
                if !hyper_first {
                    assert_eq!(r.route(HyperUp, NOW), Output::Consume);
                }
                assert!(r.reset().is_empty());
            }
        }
    }
}

#[test]
fn hyper_v_passes_through_without_pasting() {
    for platform in [Mac, Windows, Linux] {
        assert_eq!(binding(platform, 'v', false), None);
    }
    let mut r = Router::default();
    r.route(HyperDown, NOW);
    for event in [Down('v', false), Repeat('v', false), Up('v')] {
        assert_eq!(r.route(event, NOW), Output::Pass);
    }
    assert_eq!(r.route(HyperUp, NOW), Output::Consume);
}

#[test]
fn toggle_caps_never_repeats() {
    let key = '\x1b';
    let mut r = Router::default();
    r.route(HyperDown, NOW);
    assert!(matches!(r.route(Down(key, false), NOW), Output::Invoke(_)));
    assert_eq!(r.route(Repeat(key, false), NOW), Output::Consume);
    assert_eq!(r.route(Up(key), NOW), Output::Consume);
}

#[test]
fn suspend_releases_all_outputs_and_forgets_hyper() {
    let mut r = Router::default();
    r.route(HyperDown, NOW);
    for k in ['h', 'j', 'v'] {
        r.route(Down(k, false), NOW);
    }
    assert_eq!(r.set_paused(true).len(), 2);
    assert!(r.set_paused(true).is_empty());
    for e in [
        HyperDown,
        Down('i', false),
        Repeat('i', true),
        Up('i'),
        HyperUp,
    ] {
        assert_eq!(r.route(e, NOW), Output::Pass);
    }
    r.set_paused(false);
    assert_eq!(r.route(Down('h', false), NOW), Output::Pass);
    assert_eq!(r.route(HyperUp, NOW), Output::Pass);
}

#[cfg(target_os = "macos")]
#[test]
fn native_mac_rules_without_installing_event_taps() {
    let output = std::process::Command::new(env!("IR_HELPER"))
        .arg("--test")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"ok\n");
}

#[test]
fn no_app_or_desktop_bindings() {
    for platform in [Mac, Windows, Linux] {
        for key in "123456789\t`asdqwert".chars() {
            assert_eq!(binding(platform, key, false), None);
        }
        assert_eq!(binding(platform, 's', true), None);
    }
}
