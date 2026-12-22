//! vhand: the Linux side of Veynor Hand. Receives hand joints from the Mac tracker (signed UDP),
//! runs the gestures and drives the desktop through XTest.
//!
//!   vhand                 start paused (fist, or the Gesture Control panel, to resume)
//!   vhand --active        start tracking now
//!   vhand --dry-run       log gestures only; never touch the desktop
//!
//! Key: ~/.config/veynor-hand/link.key (64 hex chars, shared with the Mac, owner-only).
// The status line is one large json! literal.
#![recursion_limit = "256"]
mod camera_link;
mod config;
mod custom;
mod desk_calibration;
mod filter;
mod gestures;
mod hands;
mod holo;
mod poses;
#[cfg(target_os = "linux")]
mod holo_view;
mod input;
mod metrics;
mod status;
mod target_snap;
#[cfg(target_os = "linux")]
mod atspi_targets;
#[cfg(target_os = "linux")]
mod window_gestures;
#[cfg(target_os = "linux")]
mod volume;
#[cfg(target_os = "linux")]
mod media;

use desk_calibration::{Calibration, Progress};
use gestures::{Action, Engine, InputOwner, MOMENTUM_FRAME_GAP_S, TRACKING_GAP_S};
use input::{Feedback, Output, PhysicalActivity, TrackingState};
use hands::Hand;
use std::net::UdpSocket;
use std::time::{Duration, Instant};
use vhand_proto::{decode, decode_camera_state, encode_control, parse_key, random_u64, Control, LinkGuard, Side};

fn physical_handoff(engine: &mut Engine, out: &mut Output, t: f64) -> PhysicalActivity {
    let physical = out.d.physical_activity();
    let owner = physical.owner.or(physical.pointer_down.then_some(InputOwner::Pointer));
    if let Some(owner) = owner {
        if engine.physical_input(owner, t) {
            // Release our synthetic button in place and discard pending previews and scrolls.
            out.release_all();
            out.show_aim(false);
        }
    }
    physical
}

/// Reads control positions for target snapping (AT-SPI, Linux only).
#[cfg(target_os = "linux")]
type TargetReader = atspi_targets::Targets;
#[cfg(not(target_os = "linux"))]
struct TargetReader;
#[cfg(not(target_os = "linux"))]
impl TargetReader {
    fn start() -> Option<Self> { None }
    fn request(&mut self) {}
    fn poll(&mut self) -> Option<Vec<target_snap::Rect>> { None }
    fn discard(&mut self) {}
}

/// How long the status keeps reporting the last cancel reason.
const CANCEL_SHOWN_S: f64 = 5.0;

/// How often control positions are read again while pointing with snapping on.
const SNAP_REFRESH_S: f64 = 0.7;

/// Most recently focused app classes kept for the Gesture Control app list.
const RECENT_APPS: usize = 12;

/// Follow the focused app (X11 WM_CLASS). When that switches the gesture profile, everything an
/// unfinished gesture held is let go here. Returns true if a gesture was canceled.
fn sync_focused_app(engine: &mut Engine, out: &mut Output, recent: &mut Vec<String>) -> bool {
    let raw = out.d.focused_app();
    let canceled = engine.set_focused_app(raw.as_deref()).map(|release| {
        for a in &release {
            out.apply(a);
        }
        out.release_all();
        out.clear_momentum_target();
    }).is_some();
    if let Some(class) = engine.focused_app() {
        if recent.first().map(String::as_str) != Some(class) {
            recent.retain(|c| c != class);
            recent.insert(0, class.to_string());
            recent.truncate(RECENT_APPS);
        }
    }
    canceled
}

/// Carry out a profile cancel caused by a settings change (see Engine::set_app_binding).
fn apply_profile_release(release: Option<Vec<Action>>, out: &mut Output) {
    if let Some(release) = release {
        for a in &release {
            out.apply(a);
        }
        out.release_all();
        out.clear_momentum_target();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let mut settings = config::load();
    if has("--active") {
        settings.start_active = true;
    }
    let key_path = config::dir().join("link.key");
    let key = match std::fs::read_to_string(&key_path).ok().and_then(|t| parse_key(&t)) {
        Some(k) => k,
        None => {
            eprintln!("vhand: no valid link key at {} (copy it from the Mac: mac/link.key)", key_path.display());
            std::process::exit(2);
        }
    };
    let desktop: Box<dyn input::Desktop> = if has("--dry-run") {
        Box::new(input::DryRun)
    } else {
        connect_desktop()
    };
    let sender: std::net::IpAddr = settings.link_sender.parse().unwrap_or([192, 168, 64, 1].into());
    let socket = UdpSocket::bind(&settings.link_listen).unwrap_or_else(|e| {
        eprintln!("vhand: cannot listen on {}: {e}", settings.link_listen);
        std::process::exit(2);
    });
    socket.set_read_timeout(Some(Duration::from_millis(20))).ok();
    let mut out = input::Output::new(desktop);
    out.window_snapping = settings.window_snapping;
    out.feedback_sounds = settings.feedback_sounds;
    let screen = out.d.screen();
    eprintln!("vhand: {} {}x{}, listening on {} for {sender}, {}", out.d.name(), screen.0, screen.1, settings.link_listen,
              if settings.start_active { "tracking" } else { "PAUSED (fist to resume)" });
    let mut engine = Engine::new(settings, screen);
    if engine.settings.relative_pointer {
        engine.sh.cursor = out.d.pointer_position();
    }
    let mut status = status::Status::bind().map_err(|e| eprintln!("vhand: no control socket: {e}")).ok();

    let start = Instant::now();
    let now = || start.elapsed().as_secs_f64();
    // Mac sessions and sequences; see vhand-proto LinkGuard.
    let mut guard = LinkGuard::default();
    let mut buf = [0u8; 2048];
    let (mut last_packet, mut last_status, mut last_log) = (f64::NEG_INFINITY, 0.0, 0.0);
    let (mut frames, mut fps, mut mac_ms, mut vm_ms, mut rejected) = (0u32, 0.0f32, 0.0f32, 0.0f32, 0u32);
    let mut last_hands: Vec<Hand> = vec![];
    let mut message = String::new();
    let mut last_hand_seen = f64::NEG_INFINITY;
    let mut last_tracking = None;
    let mut tracking_notice_until = 0.0;
    let mut shown_feedback = None;
    let mut running = true;
    let mut desk_calibration: Option<Calibration> = None;
    let mut learning: Option<custom::Learn> = None;
    let (mut pose_seq, mut last_pose): (u32, Option<&'static str>) = (0, None);
    let mut recent_apps: Vec<String> = Vec::new();
    let mut snap_reader: Option<TargetReader> = None;
    let mut snap_window: Option<u32> = None;
    let mut snap_read_at = f64::NEG_INFINITY;
    let mut content_moved = false;
    // The last cancel and when it happened, shown for a few seconds.
    let mut last_cancel: Option<(&'static str, f64)> = None;
    // The current or last test run from Gesture Control (counts and timings only).
    let mut run = metrics::Metrics::default();
    // What the first-use lessons wait for (counts only).
    let mut seen = metrics::Seen::default();
    // The Mac camera: off after the idle pause, on lock and on quit; on again only by Resume.
    // This run's random nonce: packets from the Mac count only if they echo it (replay guard).
    let mut camera = camera_link::CameraLink::new(random_u64());

    while running {
        let mut got = None;
        match socket.recv_from(&mut buf) {
            Ok((n, from)) if from.ip() == sender => match decode(&buf[..n], &key) {
                // Signed, but not answering this run's nonce: never acted on. Hand the Mac run
                // our nonce instead.
                Ok(p) if p.vm_nonce != camera.nonce() => {
                    if let Some((to, hello)) = camera.hello(from, p.mac_session, now()) {
                        let _ = socket.send_to(&encode_control(&hello, &key), to);
                    }
                }
                Ok(p) if guard.accept(p.mac_session, p.seq) => {
                    camera.heard_joints(from, p.mac_session, now());
                    got = Some(p);
                }
                Ok(_) => {}
                // The Mac's signed "my camera is off" beacon (same key, same sequence counter).
                Err(_) => match decode_camera_state(&buf[..n], &key) {
                    Ok(b) if b.vm_nonce != camera.nonce() => {
                        if let Some((to, hello)) = camera.hello(from, b.mac_session, now()) {
                            let _ = socket.send_to(&encode_control(&hello, &key), to);
                        }
                    }
                    Ok(b) if b.command == Control::CameraOff && guard.accept(b.mac_session, b.seq) => {
                        if camera.heard_off(from, b.mac_session, now()) && !engine.sh.paused {
                            for a in engine.release_all() {
                                out.apply(&a);
                            }
                            out.release_all();
                            engine.set_paused(true);
                            message = "The Mac camera is off. Press Resume in Gesture Control to turn it on.".into();
                        }
                    }
                    Ok(_) => {}
                    Err(_) => rejected += 1,
                },
            },
            Ok(_) => rejected += 1, // wrong sender address
            Err(_) => {}
        }
        let t = now();
        let received = Instant::now();
        let commands = status.as_mut().map(status::Status::poll).unwrap_or_default();
        // A global pause wins over gesture recognition and any commands in the same batch.
        let canceled = commands.iter().any(|cmd| cmd == "cancel-and-pause");
        if canceled {
            if engine.in_progress() {
                last_cancel = Some(("paused", t));
                run.cancel("paused");
            }
            desk_calibration = None;
            learning = None;
            engine.cancel_and_pause();
            out.release_all();
            out.show_aim(false);
            message = "Gesture canceled. Hand tracking paused.".into();
            if commands.iter().any(|cmd| cmd == "quit") {
                running = false;
            }
        }
        let physical = physical_handoff(&mut engine, &mut out, t);
        if !canceled {
            out.tick();
        }
        if engine.sh.scroll_coasting && (t - last_packet > MOMENTUM_FRAME_GAP_S
            || got.is_some() && !out.momentum_target_valid())
        {
            engine.cancel_scroll_momentum();
            out.clear_momentum_target();
        }
        let step_engine = got.is_some() || t - last_packet > TRACKING_GAP_S;
        let fresh_mac_ms = got.as_ref().map(|p| p.mac_us as f32 / 1000.0);
        if let Some(p) = got {
            last_packet = t;
            frames += 1;
            mac_ms = p.mac_us as f32 / 1000.0;
            last_hands = p.hands.into_iter().map(|h| Hand { pts: h.pts, side: h.side }).collect();
        } else if t - last_packet > TRACKING_GAP_S {
            last_hands.clear(); // tracker silent: same as no hand (freeze, release)
        }
        if engine.primary(&last_hands).is_some() {
            last_hand_seen = last_packet;
        }
        if step_engine && !canceled {
            if let Some(calibration) = desk_calibration.as_mut() {
                let side = calibration.side;
                match calibration.update(t, &last_hands) {
                    Progress::Wait(prompt) => message = prompt.into(),
                    Progress::Saved(profile) => {
                        message = match config::save_desk_profile(side, profile) {
                            Ok(()) => {
                                engine.settings.set_desk_profile(side, profile);
                                if side == Side::Left { "Left hand calibration saved".into() }
                                else { "Right hand calibration saved".into() }
                            }
                            Err(err) => format!("Could not save hand calibration: {err}"),
                        };
                        desk_calibration = None;
                        engine.physical_input(InputOwner::Pointer, t);
                    }
                    Progress::Expired => {
                        message = "Calibration timed out. Try again with your wrist supported in view.".into();
                        desk_calibration = None;
                        engine.physical_input(InputOwner::Pointer, t);
                    }
                }
            } else if let Some(learn) = learning.as_mut() {
                match learn.feed(engine.primary(&last_hands), t, &engine.settings) {
                    custom::LearnProgress::Wait(prompt) => message = prompt.into(),
                    custom::LearnProgress::Done(pose) => {
                        let saved = Some(pose);
                        message = match config::save_custom_pose(&saved) {
                            Ok(()) => {
                                engine.settings.custom_pose = saved;
                                "Custom gesture saved. Hold that shape for half a second to use it.".into()
                            }
                            Err(err) => format!("Could not save custom gesture: {err}"),
                        };
                        learning = None;
                        engine.physical_input(InputOwner::Pointer, t);
                    }
                    custom::LearnProgress::Refused(why) => {
                        message = why.into();
                        learning = None;
                        engine.physical_input(InputOwner::Pointer, t);
                    }
                }
            } else {
                // A profile switch cancels unfinished gestures before this frame is recognized.
                sync_focused_app(&mut engine, &mut out, &mut recent_apps);
                run.focused(t, engine.focused_app());
                engine.resume_after_input(t, &last_hands, physical.pointer_down, || out.d.pointer_position());
                let mut actions = engine.step(t, &last_hands);
                if !actions.is_empty() && !engine.sh.calibrating {
                    // Input can arrive during recognition or an X11 round trip.
                    let latest = physical_handoff(&mut engine, &mut out, now());
                    if latest.owner.is_some() || latest.pointer_down {
                        if engine.sh.paused {
                            out.release_all();
                        }
                        actions.clear();
                    } else if sync_focused_app(&mut engine, &mut out, &mut recent_apps) {
                        // Focus moved to an app with another profile while this frame was
                        // recognized: drop its actions so none land in the newly focused app.
                        actions.clear();
                    }
                }
                let dispatched = actions.clone();
                seen.add(&dispatched);
                for a in actions {
                    if let Action::Pose(gestures::PoseFired(name)) = &a {
                        pose_seq += 1;
                        last_pose = Some(name);
                    }
                    out.apply(&a);
                    if matches!(a, Action::Scroll(..) | Action::MomentumScroll(..)) {
                        content_moved = true;
                    }
                    match &a {
                        Action::Pause => out.release_all(),
                        Action::Resume if engine.settings.relative_pointer => {
                            engine.sh.cursor = out.d.pointer_position().or(engine.sh.cursor);
                        }
                        Action::Calibrated(cal) => {
                            let _ = config::save_calibration(*cal);
                            message = "Calibrated".into();
                        }
                        Action::Info(m) => message = m.clone(),
                        _ => {}
                    }
                }
                run.frame(t, received.elapsed().as_secs_f32() * 1000.0, fresh_mac_ms, &dispatched);
            }
            vm_ms = vm_ms * 0.9 + received.elapsed().as_secs_f32() * 1000.0 * 0.1;
        }

        if !canceled {
            for cmd in commands {
                match cmd.as_str() {
                    "pause" | "resume" | "toggle" => {
                        let pause = cmd == "pause" || (cmd == "toggle" && !engine.sh.paused);
                        if pause {
                            if desk_calibration.take().is_some() {
                                message = "Hand calibration canceled".into();
                            }
                            for a in engine.release_all() {
                                out.apply(&a);
                            }
                            out.release_all();
                        }
                        if !pause && engine.sh.paused && engine.settings.relative_pointer {
                            engine.sh.cursor = out.d.pointer_position().or(engine.sh.cursor);
                        }
                        engine.set_paused(pause);
                        if !pause {
                            camera.turn_on();
                        }
                    }
                    "camera-off" => {
                        // Screen lock (from the desktop launcher): pause and release the camera.
                        for a in engine.release_all() {
                            out.apply(&a);
                        }
                        out.release_all();
                        out.show_aim(false);
                        engine.set_paused(true);
                        camera.turn_off();
                    }
                    "desk-left" | "desk-right" if !engine.sh.calibrating => {
                        let side = if cmd == "desk-left" { Side::Left } else { Side::Right };
                        engine.release_all();
                        out.release_all();
                        out.show_aim(false);
                        engine.physical_input(InputOwner::Pointer, t);
                        desk_calibration = Some(Calibration::new(side, t));
                        message = "Rest your wrist and hold your thumb and index finger comfortably apart.".into();
                    }
                    "desk-cancel" => {
                        if desk_calibration.take().is_some() {
                            message = "Hand calibration canceled".into();
                            engine.physical_input(InputOwner::Pointer, t);
                        }
                    }
                    "calibrate" if desk_calibration.is_none() => {
                        for a in engine.release_all() {
                            out.apply(&a);
                        }
                        out.release_all();
                        engine.sh.calibrating = true;
                        message = "Calibrate: point at the TOP-LEFT corner and pinch".into();
                    }
                    "volume-on" | "volume-off" => {
                        let enabled = cmd == "volume-on";
                        match config::save_volume_gesture(enabled) {
                            Ok(()) => {
                                engine.release_all();
                                out.release_all();
                                engine.physical_input(InputOwner::Pointer, t);
                                engine.settings.volume_gesture = enabled;
                                message = if enabled { "Volume gesture enabled" } else { "Volume gesture off" }.into();
                            }
                            Err(err) => message = format!("Could not save volume setting: {err}"),
                        }
                    }
                    "media-on" | "media-off" => {
                        let enabled = cmd == "media-on";
                        match config::save_media_gestures(enabled) {
                            Ok(()) => {
                                engine.release_all();
                                out.release_all();
                                engine.physical_input(InputOwner::Pointer, t);
                                engine.settings.media_gestures = enabled;
                                message = if enabled { "Media gestures enabled" } else { "Media gestures off" }.into();
                            }
                            Err(err) => message = format!("Could not save media setting: {err}"),
                        }
                    }
                    "holo-on" | "holo-off" => {
                        let enabled = cmd == "holo-on";
                        engine.settings.holo_mode = enabled;
                        message = match config::save_holo_mode(enabled) {
                            Ok(()) => if enabled { "Holo desk on: raise an open palm for 0.6 s to show the panels" } else { "Holo desk off" }.into(),
                            Err(err) => format!("Could not save holo setting: {err}"),
                        };
                    }
                    "hand-left" | "hand-right" | "hand-auto" | "one-hand-on" | "one-hand-off"
                    | "short-reach-on" | "short-reach-off" => {
                        if engine.sh.calibrating || desk_calibration.is_some() || learning.is_some() {
                            message = "Finish calibration or recording before changing hand controls.".into();
                            continue;
                        }
                        let mut next = engine.settings.clone();
                        let saved = if let Some(hand) = cmd.strip_prefix("hand-") {
                            next.hand = hand.into();
                            config::save_preferred_hand(hand)
                        } else if cmd.starts_with("one-hand-") {
                            next.one_hand = cmd == "one-hand-on";
                            config::save_flag("one_hand", next.one_hand)
                        } else {
                            next.short_reach = cmd == "short-reach-on";
                            config::save_flag("short_reach", next.short_reach)
                        };
                        message = match saved {
                            Ok(()) => {
                                engine.release_all();
                                out.release_all();
                                out.show_aim(false);
                                engine.settings = next;
                                engine.physical_input(InputOwner::Pointer, t);
                                "Hand control preference saved".into()
                            }
                            Err(err) => format!("Could not save hand controls: {err}"),
                        };
                    }
                    "sounds-on" | "sounds-off" => {
                        let enabled = cmd == "sounds-on";
                        if !enabled {
                            out.feedback_sounds = false;
                        }
                        message = match config::save_flag("feedback_sounds", enabled) {
                            Ok(()) => {
                                out.feedback_sounds = enabled;
                                if enabled {
                                    out.confirmation_sound();
                                }
                                "Gesture sound setting saved".into()
                            }
                            Err(err) => format!("Could not save gesture sound setting: {err}"),
                        };
                    }
                    "momentum-on" | "momentum-off" => {
                        let enabled = cmd == "momentum-on";
                        if !enabled {
                            engine.settings.momentum_scroll = false;
                            engine.cancel_scroll_momentum();
                            out.clear_momentum_target();
                        }
                        message = match config::save_flag("momentum_scroll", enabled) {
                            Ok(()) => {
                                engine.settings.momentum_scroll = enabled;
                                format!("Momentum scroll {}", if enabled { "on" } else { "off" })
                            }
                            Err(err) => format!("Could not save momentum scroll setting: {err}"),
                        };
                    }
                    "zone-on" | "zone-off" => {
                        let enabled = cmd == "zone-on";
                        engine.settings.zone_scroll = enabled;
                        if !enabled {
                            for a in engine.release_all() {
                                out.apply(&a);
                            }
                        }
                        message = match config::save_flag("zone_scroll", enabled) {
                            Ok(()) => format!("Zone scroll {}", if enabled { "on" } else { "off" }),
                            Err(err) => format!("Could not save setting: {err}"),
                        };
                    }
                    "relative-on" | "relative-off" => {
                        let enabled = cmd == "relative-on";
                        match config::save_relative_pointer(enabled) {
                            Ok(()) => {
                                engine.release_all();
                                out.release_all();
                                engine.physical_input(InputOwner::Pointer, t);
                                engine.settings.relative_pointer = enabled;
                                engine.sh.cursor = out.d.pointer_position().or(engine.sh.cursor);
                                message = if enabled { "Relative pointing enabled" } else { "Relative pointing off" }.into();
                            }
                            Err(err) => message = format!("Could not save pointer mode: {err}"),
                        }
                    }
                    "snap-on" | "snap-off" => {
                        let enabled = cmd == "snap-on";
                        message = match config::save_flag("window_snapping", enabled) {
                            Ok(()) => {
                                engine.release_all();
                                out.release_all();
                                engine.physical_input(InputOwner::Pointer, t);
                                engine.settings.window_snapping = enabled;
                                out.window_snapping = enabled;
                                if enabled { "Window snapping enabled" } else { "Window snapping off" }.into()
                            }
                            Err(err) => format!("Could not save window snapping: {err}"),
                        };
                    }
                    other if other.starts_with("run-start ") => {
                        let gate = &other["run-start ".len()..];
                        message = if run.start(gate, t) {
                            format!("Test run started: {gate}")
                        } else {
                            "Could not start the test run".into()
                        };
                    }
                    "run-stop" => {
                        run.stop(t);
                        message = "Test run stopped".into();
                    }
                    "run-save" => {
                        run.stop(t);
                        message = match run.report(t).map(|r| metrics::save(&r)) {
                            Some(Ok(path)) => format!("Test run saved to {}", path.display()),
                            Some(Err(err)) => format!("Could not save the test run: {err}"),
                            None => "No test run to save".into(),
                        };
                    }
                    other if other.starts_with("mark ") => {
                        if !run.mark(&other["mark ".len()..]) {
                            message = "Start a test run before recording results".into();
                        }
                    }
                    "undo-window" => {
                        for a in engine.release_all() {
                            out.apply(&a);
                        }
                        out.release_all();
                        message = out.d.undo_window();
                    }
                    "target-snap-on" | "target-snap-off" => {
                        let enabled = cmd == "target-snap-on";
                        message = match config::save_flag("target_snapping", enabled) {
                            Ok(()) => {
                                engine.settings.target_snapping = enabled;
                                engine.sh.snap.clear();
                                if let Some(reader) = snap_reader.as_mut() {
                                    reader.discard();
                                }
                                snap_read_at = f64::NEG_INFINITY;
                                if enabled { "Target snapping on" } else { "Target snapping off" }.into()
                            }
                            Err(err) => format!("Could not save target snapping: {err}"),
                        };
                    }
                    "workspace-swipe-on" | "workspace-swipe-off" => {
                        let enabled = cmd == "workspace-swipe-on";
                        message = match config::save_flag("three_finger_workspace", enabled) {
                            Ok(()) => {
                                engine.release_all();
                                out.release_all();
                                engine.physical_input(InputOwner::Pointer, t);
                                engine.settings.three_finger_workspace = enabled;
                                if enabled { "Three-finger workspace swipe enabled" } else { "Three-finger workspace swipe off" }.into()
                            }
                            Err(err) => format!("Could not save workspace swipe: {err}"),
                        };
                    }
                    "quit" => running = false,
                    "learn-cancel" => {
                        if learning.take().is_some() {
                            message = "Recording canceled".into();
                            engine.physical_input(InputOwner::Pointer, t);
                        }
                    }
                    "custom-delete" => {
                        engine.settings.custom_pose = None;
                        message = match config::save_custom_pose(&None) {
                            Ok(()) => "Custom gesture deleted".into(),
                            Err(err) => format!("Could not delete custom gesture: {err}"),
                        };
                    }
                    other if other.starts_with("learn ") && desk_calibration.is_none() && !engine.sh.calibrating => {
                        let action = other.trim_start_matches("learn ");
                        for a in engine.release_all() {
                            out.apply(&a);
                        }
                        out.release_all();
                        engine.physical_input(InputOwner::Pointer, t);
                        learning = Some(custom::Learn::new(action, t));
                        message = "Hold your new hand shape still for 2 seconds…".into();
                    }
                    other if other.starts_with("bind ") => {
                        let mut parts = other.split(' ').skip(1);
                        if let (Some(key), Some(action)) = (parts.next(), parts.next()) {
                            if engine.set_binding(key, action) {
                                message = match config::save_bindings(&engine.settings.bindings) {
                                    Ok(()) => format!("{key} now does: {action}"),
                                    Err(err) => format!("Could not save binding: {err}"),
                                };
                            }
                        }
                    }
                    other if other.starts_with("app-bind ") => {
                        let mut parts = other.split(' ').skip(1);
                        if let (Some(class), Some(key), Some(action)) = (parts.next(), parts.next(), parts.next()) {
                            message = match engine.set_app_binding(class, key, action) {
                                Some(release) => {
                                    apply_profile_release(release, &mut out);
                                    match config::save_app_profiles(&engine.settings.app_profiles) {
                                        Ok(()) => format!("App gestures saved for {class}"),
                                        Err(err) => format!("Could not save app gestures: {err}"),
                                    }
                                }
                                None => format!("Could not save app gestures: at most {} apps", config::MAX_APP_PROFILES),
                            };
                        }
                    }
                    other if other.starts_with("app-clear ") => {
                        if let Some(release) = engine.clear_app_profile(&other["app-clear ".len()..]) {
                            apply_profile_release(release, &mut out);
                            message = match config::save_app_profiles(&engine.settings.app_profiles) {
                                Ok(()) => "App gestures removed; global gestures apply".into(),
                                Err(err) => format!("Could not save app gestures: {err}"),
                            };
                        }
                    }
                    other if other.starts_with("gesture ") => {
                        let mut parts = other.split(' ').skip(1);
                        if let (Some(name), Some(state)) = (parts.next(), parts.next()) {
                            if let Some(release) = engine.set_gesture_enabled(name, state == "on") {
                                for a in release {
                                    out.apply(&a);
                                }
                                out.release_all();
                                message = match config::save_disabled_gestures(&engine.settings.disabled_gestures) {
                                    Ok(()) => format!("{name} {}", if state == "on" { "on" } else { "off" }),
                                    Err(err) => format!("Could not save gesture setting: {err}"),
                                };
                            }
                        }
                    }
                    other => {
                        if let Some(raw) = other.strip_prefix("sensitivity ") {
                            if let Ok(n) = raw.trim().parse::<f32>() {
                                engine.set_sensitivity(n);
                                let _ = config::save_pointer(&engine.settings);
                                if !engine.sh.calibrating {
                                    message = format!("Sensitivity {:.0}%", engine.settings.sensitivity * 100.0);
                                }
                            }
                        }
                    }
                }
            }
        }
        let tracking = if engine.sh.paused {
            TrackingState::Paused
        } else if t - last_packet > TRACKING_GAP_S {
            TrackingState::TrackerLost
        } else if t - last_hand_seen > 0.25 {
            TrackingState::NoHand
        } else {
            TrackingState::Ready
        };
        let setting_up = engine.sh.calibrating || desk_calibration.is_some() || learning.is_some();
        if canceled || last_tracking != Some(tracking) {
            if last_tracking.is_some_and(|prev| prev == TrackingState::Paused || tracking == TrackingState::Paused)
                && !last_hands.is_empty()
            {
                out.confirmation_sound();
            }
            last_tracking = Some(tracking);
            tracking_notice_until = t + 1.3;
        }
        let hold_feedback = engine.sh.hold_feedback.filter(|_| {
            !setting_up && !last_hands.is_empty() && engine.input_owner().is_none()
        });
        let feedback = if setting_up || !running {
            None
        } else {
            hold_feedback.map(Feedback::Hold)
                .or_else(|| (t < tracking_notice_until).then_some(Feedback::Tracking(tracking)))
        };
        if shown_feedback != feedback {
            out.d.gesture_feedback(feedback);
            shown_feedback = feedback;
        }
        if let Some(st) = status.as_mut() {
            if t - last_status >= 1.0 / 15.0 {
                last_status = t;
                let shown_hands = if engine.settings.one_hand && desk_calibration.is_none() {
                    engine.primary(&last_hands).map(std::slice::from_ref).unwrap_or_default()
                } else {
                    &last_hands[..]
                };
                let hands: Vec<_> = shown_hands.iter().map(|h| serde_json::json!({
                    "side": if h.side == vhand_proto::Side::Right { "Right" } else { "Left" },
                    "pts": h.pts.iter().map(|p| [(p[0] * 1000.0).round() / 1000.0, (p[1] * 1000.0).round() / 1000.0]).collect::<Vec<_>>(),
                })).collect();
                let line = serde_json::json!({
                    "paused": engine.sh.paused, "calibrating": engine.sh.calibrating,
                    "trackingState": tracking.status(), "feedbackSounds": out.feedback_sounds,
                    "holdFeedback": hold_feedback.map(|hold| {
                        use gestures::HoldFeedback;
                        let (kind, percent) = match hold {
                            HoldFeedback::Pause(n) => ("pause", n),
                            HoldFeedback::Resume(n) => ("resume", n),
                            HoldFeedback::Scroll(n) => ("scroll", n),
                        };
                        serde_json::json!({ "kind": kind, "percent": percent })
                    }),
                    "inputOwner": engine.input_owner().map(InputOwner::status),
                    "volumeGesture": engine.settings.volume_gesture,
                    "mediaGestures": engine.settings.media_gestures,
                    "deskHand": desk_calibration.as_ref().map(|cal| if cal.side == Side::Left { "left" } else { "right" }),
                    "deskLeftCalibrated": engine.settings.desk_profile(Side::Left).is_some(),
                    "deskRightCalibrated": engine.settings.desk_profile(Side::Right).is_some(),
                    "linked": t - last_packet < 1.0, "macCamera": camera.state(t), "fps": fps, "mac_ms": mac_ms, "vm_ms": vm_ms,
                    "message": message, "calibration": engine.settings.calibration,
                    "sensitivity": engine.settings.sensitivity, "hands": hands,
                    "inputHand": engine.settings.preferred_hand(),
                    "oneHand": engine.settings.one_hand,
                    "shortReach": engine.settings.short_reach,
                    "relativePointer": engine.settings.relative_pointer,
                    "windowSnapping": engine.settings.window_snapping,
                    "targetSnapping": engine.settings.target_snapping,
                    "engaged": !engine.sh.paused && engine.in_progress(),
                    "run": run.report(t),
                    "seen": seen.json(),
                    "waitingForOpenHand": engine.waiting_for_open_hand(),
                    "cancelReason": last_cancel.filter(|(_, at)| t - at < CANCEL_SHOWN_S).map(|(reason, _)| reason),
                    "snapTarget": engine.sh.snap.snapped().is_some(),
                    "threeFingerWorkspace": engine.settings.three_finger_workspace,
                    "holoMode": engine.settings.holo_mode,
                    "bindings": engine.settings.bindings,
                    "appProfiles": engine.settings.app_profiles,
                    "focusedApp": engine.focused_app(),
                    "profileApp": engine.profile_app(),
                    "recentApps": recent_apps,
                    "momentumScroll": engine.settings.momentum_scroll,
                    "zoneScroll": engine.settings.zone_scroll,
                    "customAction": engine.settings.custom_pose.as_ref().map(|p| p.action.clone()),
                    "learning": learning.is_some(),
                    "pose": last_pose.map(|p| serde_json::json!({"name": p, "seq": pose_seq})),
                    "disabledGestures": engine.settings.disabled_gestures,
                });
                st.broadcast(&line.to_string());
            }
        }
        // Every cancel says why: on the gesture bar (engine reasons; the window layer shows its
        // own) and in the status for Gesture Control.
        if let Some(reason) = engine.take_cancel() {
            out.d.window_gesture(gestures::WindowAction::Hint(gestures::cancel_words(reason)));
            last_cancel = Some((reason, t));
            run.cancel(reason);
        }
        if let Some(reason) = out.d.take_cancel() {
            last_cancel = Some((reason, t));
            run.cancel(reason);
        }
        let show_aim = (!engine.sh.paused || engine.sh.calibrating)
            && engine.primary(&last_hands).is_some()
            && !engine.sh.scroll_coasting && !engine.sh.workspace_swiping
            && engine.input_owner().is_none() && desk_calibration.is_none();
        out.show_aim(show_aim);
        // Target snapping: keep the focused window's control positions fresh while pointing.
        if engine.settings.target_snapping {
            if snap_reader.is_none() && snap_read_at == f64::NEG_INFINITY {
                snap_reader = TargetReader::start();
                snap_read_at = f64::MIN; // started (or failed) once; never retried in a loop
            }
            if let Some(reader) = snap_reader.as_mut() {
                let window = out.d.focused_window();
                if window != snap_window || content_moved {
                    // Another window, or the content scrolled: old positions no longer hold.
                    snap_window = window;
                    engine.sh.snap.clear();
                    reader.discard();
                    snap_read_at = f64::MIN;
                }
                if let Some(rects) = reader.poll() {
                    engine.sh.snap.set_targets(rects);
                }
                let pointing = show_aim && !engine.sh.paused && engine.sh.busy.is_none() && !engine.sh.single_pinch;
                if pointing && t - snap_read_at >= SNAP_REFRESH_S {
                    reader.request();
                    snap_read_at = t;
                }
            }
        }
        content_moved = false;
        out.d.snap_outline(engine.sh.snap.snapped().filter(|_| show_aim && engine.settings.target_snapping && !engine.sh.paused));
        if show_aim {
            let xy = if engine.settings.relative_pointer && !engine.sh.calibrating {
                engine.sh.cursor.filter(|_| !last_hands.is_empty())
            } else if engine.sh.paused {
                engine.aim_xy(&last_hands)
            } else {
                engine.sh.cursor_lock.or(engine.sh.pointer).or_else(|| engine.aim_xy(&last_hands))
            };
            if let Some((x, y)) = xy {
                out.aim_at(x, y);
            }
        }
        if engine.take_idle_pause() {
            camera.turn_off();
        } else if !engine.sh.paused && camera.wants_off() {
            camera.turn_on(); // resumed before the camera had stopped
        }
        if let Some((to, signal)) = camera.due(t) {
            let _ = socket.send_to(&encode_control(&signal, &key), to);
        }
        if t - last_log >= 5.0 {
            fps = frames as f32 / (t - last_log) as f32;
            eprintln!("vhand: {fps:.0} fps from Mac, Mac {mac_ms:.0} ms, Linux {vm_ms:.2} ms, rejected {rejected}, {}",
                      if engine.sh.paused { "paused" } else { "tracking" });
            frames = 0;
            last_log = t;
        }
    }
    if let Some((to, signal)) = camera.farewell() {
        let _ = socket.send_to(&encode_control(&signal, &key), to);
    }
    for a in engine.release_all() {
        out.apply(&a);
    }
    out.release_all();
    out.d.gesture_feedback(None);
    out.d.snap_outline(None);
    eprintln!("vhand: stopped");
}

#[cfg(target_os = "linux")]
fn connect_desktop() -> Box<dyn input::Desktop> {
    match input::x11::X11::connect() {
        Ok(x) => Box::new(x),
        Err(e) => {
            eprintln!("vhand: {e}; running dry-run");
            Box::new(input::DryRun)
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn connect_desktop() -> Box<dyn input::Desktop> {
    eprintln!("vhand: desktop input is Linux-only here; running dry-run");
    Box::new(input::DryRun)
}
