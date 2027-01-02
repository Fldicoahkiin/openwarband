//! Presses keys and mouse buttons as a keyboard and a mouse would, and looks at what arrives.
//!
//! Needs a desktop. It takes the pointer and the keyboard for half a minute, and stops as soon as
//! its own window does not have them.
#![cfg(windows)]

use openwarband_agent::{Access, Opening};
use openwarband_assets::SceneDocument;
use openwarband_mcp::{client, key::Key};
use openwarband_play::{Change, Recording};
use openwarband_site::Visit;
use openwarband_stage::scene::Place;
use openwarband_window::{
    editing::Keep,
    session::Setup,
    window::{self, What},
};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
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
            CURSOR_SHOWING, CURSORINFO, GetCursorInfo, GetCursorPos, GetForegroundWindow,
            GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, PostMessageW, SetCursorPos,
            WM_CLOSE, WindowFromPoint,
        },
    },
};

fn ours(window: HWND) -> bool {
    let mut process = 0;
    // SAFETY: asks about a window that may be gone, which gives 0.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process == std::process::id()
}

fn title(window: HWND) -> String {
    let mut title = [0; 512];
    // SAFETY: only asks.
    let length = unsafe { GetWindowTextW(window, &mut title) } as usize;
    String::from_utf16_lossy(&title[..length])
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
            if title(window).contains("pictures a second") {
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

/// Scan codes of keys.
const W: u16 = 0x11;
const ESCAPE: u16 = 0x01;
const TAB: u16 = 0x0f;
const ENTER: u16 = 0x1c;
const CONTROL: u16 = 0x1d;
const S: u16 = 0x1f;
const F: u16 = 0x21;
const Z: u16 = 0x2c;
/// The letters of "barrel".
const BARREL: [u16; 6] = [0x30, 0x1e, 0x13, 0x13, 0x12, 0x26];

fn run(rate: f64) {
    let folder =
        std::env::temp_dir().join(format!("openwarband-keyboard-{}-{rate}", std::process::id()));
    let plugin = folder.join("listener");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(plugin.join("main.lua"), "plugin.on_step(function() end)").unwrap();
    let record: PathBuf = folder.join("record.json");
    let setup = Setup {
        plugins: vec![folder.clone()],
        only: vec![],
        language: Default::default(),
        settings: None,
        campaign: None,
        visit: None,
        over: None,
        keep: None,
        by_hand: false,
        solid: false,
        still: None,
        replay: None,
        record: Some(record.clone()),
        device: Default::default(),
        visuals: None,
        remaster: vec![],
        size: [800, 450],
        listening: Default::default(),
        performance: None,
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
    window::run(setup, Some(rate), None, Some(listener), None).unwrap();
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
    let rate = std::env::var("OPENWARBAND_RATE").ok().and_then(|r| r.parse().ok()).unwrap_or(60.0);
    run(rate);
}

/// Whatever is on its way needs a moment. Fails after a while.
#[track_caller]
fn until(what: &str, mut is: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is() {
        assert!(start.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn tap(scan: u16) {
    press(scan, true);
    std::thread::sleep(Duration::from_millis(20));
    press(scan, false);
    std::thread::sleep(Duration::from_millis(20));
}

fn with_control(scan: u16) {
    press(CONTROL, true);
    tap(scan);
    press(CONTROL, false);
}

fn pointer_shows() -> bool {
    let mut about = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    // SAFETY: only asks.
    unsafe { GetCursorInfo(&mut about).unwrap() };
    about.flags == CURSOR_SHOWING
}

/// Changes a scene with nothing but keys and the mouse, and gives what was saved.
fn change_by_hand(key_file: &Path, saved: &Path) -> Vec<u8> {
    let window = window();
    let (mut area, mut before) = Default::default();
    // SAFETY: the window is ours and alive.
    unsafe {
        GetWindowRect(window, &mut area).unwrap();
        GetCursorPos(&mut before).unwrap();
    }
    // Below the middle, where there is ground and not the sky or the back of the player.
    let [x, y] = [(area.left + area.right) / 2 + 160, (area.top + area.bottom) / 2 + 190];
    let point = |x: i32, y: i32| {
        // SAFETY: as above.
        unsafe {
            SetCursorPos(x, y).unwrap();
            assert!(ours(WindowFromPoint(POINT { x, y })), "something lies over the window");
        }
        std::thread::sleep(Duration::from_millis(60));
    };
    let button = |down: bool| {
        mouse(if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP }, 0, 0);
        std::thread::sleep(Duration::from_millis(60));
    };
    let says = |text: &str| until(text, || title(window).contains(text));
    // The game has the mouse, and Tab gives it back.
    point(x, y);
    button(true);
    button(false);
    until("the game takes the pointer", || !pointer_shows());
    tap(TAB);
    until("Tab frees the pointer", pointer_shows);
    // The pointer is where it was, without having been moved since.
    tap(F);
    BARREL.into_iter().for_each(tap);
    tap(ENTER);
    says("put spr_barrel");
    button(true);
    (1..=12).for_each(|i| point(x + i * 10, y));
    button(false);
    says("by hand");
    with_control(Z);
    says("put spr_barrel");
    // An agent works on the same scene, until Escape sends it away.
    let key = Key::read(key_file).unwrap();
    let script = json!({ "script": "step what an agent does\nplace spr_cart at 340 200 ground" });
    let params = json!({ "name": "edit", "arguments": script });
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
    let (status, answer) = client::send(&key, &call, None).unwrap().answer().unwrap();
    assert_eq!((status, &answer.unwrap()["result"]["isError"]), (200, &json!(false)));
    says("what an agent does");
    says("an agent plays");
    tap(ESCAPE);
    until("the agent is gone", || Key::read(key_file).is_err());
    with_control(S);
    until("it is saved", || saved.is_file());
    tap(TAB);
    // SAFETY: as above.
    unsafe {
        PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
        let _ = SetCursorPos(before.x, before.y);
    }
    std::fs::read(saved).unwrap()
}

#[test]
#[ignore = "needs a desktop and OPENWARBAND_GAME, and takes the keyboard and the mouse"]
fn a_scene_is_changed_with_the_mouse_and_the_keyboard() {
    const SCENE: &str = "scn_quick_battle_3";
    let folder = std::env::temp_dir().join(format!("openwarband-by-hand-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let named = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
    let key_file = folder.join("agent.json");
    let setup = Setup {
        plugins: vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins")],
        only: vec!["blockman".into()],
        language: Default::default(),
        settings: Some(folder.join("settings.json")),
        campaign: None,
        visit: Some(Visit {
            game: named("OPENWARBAND_GAME"),
            module: "Native".into(),
            place: Place { scene: SCENE.into(), ..Default::default() },
        }),
        over: None,
        keep: Some(Keep::Own(folder.clone())),
        by_hand: true,
        solid: false,
        still: None,
        replay: None,
        record: None,
        device: Default::default(),
        visuals: None,
        remaster: vec![],
        size: [1280, 720],
        listening: Default::default(),
        performance: None,
        agent: Some(Opening {
            access: Access::Editor,
            key_file: key_file.clone(),
            files: folder.join("files"),
            language: Default::default(),
        }),
    };
    let saved = folder.join(format!("scenes/Native/{SCENE}.sco"));
    let (listener, heard) = channel();
    let hand = std::thread::spawn(move || change_by_hand(&key_file, &saved));
    // The window closes by itself if the hand gives up.
    window::run(setup, Some(60.0), Some(90.0), Some(listener), None).unwrap();
    let saved = hand.join().unwrap();
    assert!(heard.iter().any(|(_, what)| what == What::TakeBack));
    // The barrel is where it was put first, and the cart of the agent comes after it.
    let scene = SceneDocument::parse(&saved).unwrap().scene();
    let names: Vec<&str> = scene.objects.iter().rev().take(2).map(|o| o.name.as_str()).collect();
    assert_eq!(names, ["spr_cart", "spr_barrel"]);
    std::fs::remove_dir_all(&folder).unwrap();
}
