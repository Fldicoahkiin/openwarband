//! Presses keys and mouse buttons as a keyboard and a mouse would, and looks at what arrives.
//!
//! Needs a desktop. It takes the pointer and the keyboard for half a minute, and stops as soon as
//! its own window does not have them.
#![cfg(windows)]

use std::{
    path::PathBuf,
    sync::mpsc::channel,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
            KEYEVENTF_SCANCODE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
            MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
        },
        WindowsAndMessaging::{
            GetCursorPos, GetForegroundWindow, GetWindowRect, GetWindowTextW,
            GetWindowThreadProcessId, PostMessageW, SetCursorPos, WM_CLOSE, WindowFromPoint,
        },
    },
};
use wse3_play::{Change, Recording};
use wse3_window::{
    session::Setup,
    window::{self, What},
};

fn ours(window: HWND) -> bool {
    let mut process = 0;
    // SAFETY: asks about a window that may be gone, which gives 0.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process == std::process::id()
}

/// The window, as soon as it has the keyboard and the game in it runs. Then its title tells how many
/// pictures there are. The first start after a driver has forgotten its shaders takes a while.
fn window() -> HWND {
    let start = Instant::now();
    let mut found = false;
    while start.elapsed() < Duration::from_secs(60) {
        // SAFETY: only asks.
        let window = unsafe { GetForegroundWindow() };
        if ours(window) {
            found = true;
            let mut title = [0; 64];
            // SAFETY: as above.
            let length = unsafe { GetWindowTextW(window, &mut title) } as usize;
            if String::from_utf16_lossy(&title[..length]).contains("pictures a second") {
                return window;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("{}", if found { "the game does not run" } else { "another window has the keyboard" });
}

/// The moments just before and just after an event was handed to Windows.
type Sent = (Instant, Instant);

fn send(input: INPUT) -> Sent {
    // SAFETY: only asks.
    assert!(ours(unsafe { GetForegroundWindow() }), "another window has the keyboard");
    let at = Instant::now();
    // SAFETY: one whole event.
    let sent = unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    let after = Instant::now();
    assert_eq!(sent, 1, "the event was refused");
    (at, after)
}

fn press(scan: u16, down: bool) -> Sent {
    let up = if down { Default::default() } else { KEYEVENTF_KEYUP };
    let ki = KEYBDINPUT { wScan: scan, dwFlags: KEYEVENTF_SCANCODE | up, ..Default::default() };
    send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } })
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32) -> Sent {
    let mi = MOUSEINPUT { dx, dy, dwFlags: flags, ..Default::default() };
    send(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } })
}

/// The scan code of W.
const W: u16 = 0x11;

fn run(rate: f64) {
    let folder = std::env::temp_dir().join(format!("wse3-keyboard-{}-{rate}", std::process::id()));
    let plugin = folder.join("listener");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(plugin.join("main.lua"), "plugin.on_step(function() end)").unwrap();
    let record: PathBuf = folder.join("record.json");
    let setup = Setup {
        plugins: vec![folder.clone()],
        only: vec![],
        language: Default::default(),
        settings: None,
        visit: None,
        keep: None,
        solid: false,
        still: None,
        replay: None,
        record: Some(record.clone()),
        device: Default::default(),
        size: [800, 450],
        listening: Default::default(),
        agent: None,
    };
    let (listener, heard) = channel();
    let hand = std::thread::spawn(move || {
        let window = window();
        let (mut area, mut before) = Default::default();
        // SAFETY: the window is ours and alive.
        unsafe {
            GetWindowRect(window, &mut area).unwrap();
            GetCursorPos(&mut before).unwrap();
            let middle = POINT { x: (area.left + area.right) / 2, y: (area.top + area.bottom) / 2 };
            SetCursorPos(middle.x, middle.y).unwrap();
            assert!(ours(WindowFromPoint(middle)), "something lies over the window");
        }
        // The first click gives the mouse to the game.
        mouse(MOUSEEVENTF_LEFTDOWN, 0, 0);
        std::thread::sleep(Duration::from_millis(30));
        mouse(MOUSEEVENTF_LEFTUP, 0, 0);
        std::thread::sleep(Duration::from_millis(100));
        let mut sent = vec![];
        for i in 0..150u64 {
            // Taps of 4 ms, at moments that have nothing to do with pictures or steps.
            sent.push((press(W, true), "w", Some(true)));
            std::thread::sleep(Duration::from_millis(4));
            sent.push((press(W, false), "w", Some(false)));
            std::thread::sleep(Duration::from_micros(3_000 + i * 7_919 % 17_000));
            match i % 3 {
                0 => {
                    sent.push((mouse(MOUSEEVENTF_LEFTDOWN, 0, 0), "mouse_left", Some(true)));
                    std::thread::sleep(Duration::from_millis(4));
                    sent.push((mouse(MOUSEEVENTF_LEFTUP, 0, 0), "mouse_left", Some(false)));
                }
                _ => sent.push((mouse(MOUSEEVENTF_MOVE, 3, -2), "mouse", None)),
            }
            std::thread::sleep(Duration::from_micros(2_000 + i * 6_007 % 9_000));
        }
        // A key that is down when the window loses the keyboard or closes.
        std::thread::sleep(Duration::from_millis(200));
        // SAFETY: as above.
        unsafe {
            PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
            let _ = SetCursorPos(before.x, before.y);
        }
        sent
    });
    window::run(setup, Some(rate), None, Some(listener)).unwrap();
    let sent = hand.join().unwrap();

    let heard: Vec<_> = heard
        .iter()
        .filter_map(|(at, what)| match what {
            What::Down(key) => Some((at, key.name(), Some(true))),
            What::Up(key) => Some((at, key.name(), Some(false))),
            What::Move(key, _) => Some((at, key.name(), None)),
            _ => None,
        })
        .collect();
    // The end of the click that caught the pointer comes first.
    let skip = heard.len() - sent.len();
    let mut late: Vec<f64> = vec![];
    // Windows shows an event to other programs that asked for it before it goes to the window. For a
    // real keyboard as well as here, that is over when the call comes back.
    let mut own: Vec<f64> = vec![];
    for (((before, after), key, down), heard) in sent.iter().zip(&heard[skip..]) {
        assert_eq!((*key, *down), (heard.1, heard.2));
        late.push(heard.0.duration_since(*before).as_secs_f64() * 1e3);
        own.push(heard.0.saturating_duration_since(*after).as_secs_f64() * 1e3);
    }
    let of = |list: &mut Vec<f64>| {
        list.sort_by(f64::total_cmp);
        [0.5, 0.99, 1.0].map(|share| list[((list.len() - 1) as f64 * share) as usize])
    };
    let ([a, b, c], [d, e, f]) = (of(&mut late), of(&mut own));
    println!("{rate} pictures a second, {} events, ms: middle, 99 of 100, most", late.len());
    println!("    heard {a:.3} {b:.3} {c:.3} after the press, {d:.3} {e:.3} {f:.3} after Windows");

    // What plugins got: the same events, as far apart as they were sent.
    let recording = Recording::read(&record).unwrap();
    let got: Vec<_> = recording
        .events
        .iter()
        .map(|e| {
            let down = match e.change {
                Change::Down => Some(true),
                Change::Up | Change::Lost => Some(false),
                Change::Move(_) => None,
            };
            (e.time.seconds() * 1e3, e.key.name(), down)
        })
        .collect();
    let got = &got[got.len() - sent.len()..];
    // The clocks differ by when the game began, which is the least of the differences.
    let first = sent[0].0.0;
    let mut behind: Vec<f64> = vec![];
    for (sent, got) in sent.iter().zip(got) {
        assert_eq!((sent.1, sent.2), (got.1, got.2));
        behind.push(got.0 - sent.0.0.duration_since(first).as_secs_f64() * 1e3);
    }
    let least = behind.iter().copied().fold(f64::INFINITY, f64::min);
    behind.iter_mut().for_each(|b| *b -= least);
    let [a, b, c] = of(&mut behind);
    println!("    in the steps they are off by {a:.3} {b:.3} {c:.3} against each other");
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(e < 1.0, "events are heard {e:.3} ms late");
    assert!(b < 5.0, "in the steps they are off by {b:.3} ms");
}

#[test]
#[ignore = "needs a desktop, and takes the keyboard and the mouse"]
fn events_keep_their_moments_at_any_number_of_pictures() {
    // Only one event loop can be made in a process.
    let rate = std::env::var("WSE3_RATE").ok().and_then(|r| r.parse().ok()).unwrap_or(60.0);
    run(rate);
}
