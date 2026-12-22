//! Desktop input. X11 through the XTest extension (x11rb, pure Rust, in-process: no program
//! started per cursor move). Dry-run only logs. Programs are started directly, never via a shell.
use crate::gestures::{Action, HoldFeedback, InputOwner, WindowAction};
use std::collections::HashSet;
use std::process::{Command, Stdio};

#[derive(Default)]
pub struct PhysicalActivity {
    pub owner: Option<InputOwner>,
    pub pointer_down: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ScrollTarget {
    x: i16,
    y: i16,
    window: u32,
    focus: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackingState {
    Ready,
    NoHand,
    TrackerLost,
    Paused,
}

impl TrackingState {
    pub fn status(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::NoHand => "no-hand",
            Self::TrackerLost => "tracker-lost",
            Self::Paused => "paused",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feedback {
    Tracking(TrackingState),
    Hold(HoldFeedback),
}

pub trait Desktop {
    fn name(&self) -> &'static str;
    fn screen(&self) -> (f32, f32);
    fn motion(&mut self, x: f32, y: f32);
    fn button(&mut self, b: u8, down: bool);
    fn keys(&mut self, combo: &str);
    /// Show or hide the blue aim ring. Clicks pass through it.
    fn show_aim(&mut self, _on: bool) {}
    /// Move the ring to a screen point. No-op until show_aim(true).
    fn aim_at(&mut self, _x: f32, _y: f32) {}
    fn gesture_feedback(&mut self, _feedback: Option<Feedback>) {}
    fn confirm_click(&mut self) {}
    fn confirmation_sound(&mut self) {}
    fn window_gesture(&mut self, _action: WindowAction) {}
    /// Show, move or hide the Holo desk panels.
    fn holo(&mut self, _view: &crate::holo::HoloView) {}
    fn tick(&mut self) {}
    fn physical_activity(&mut self) -> PhysicalActivity { PhysicalActivity::default() }
    /// The focused app's raw X11 WM_CLASS (the class part), if any. Never the window title.
    fn focused_app(&mut self) -> Option<String> { None }
    /// The X11 window last reported by focused_app (target snapping reads it again on change).
    fn focused_window(&self) -> Option<u32> { None }
    /// Outline the control the cursor is snapped to, or hide the outline. Clicks pass through.
    fn snap_outline(&mut self, _target: Option<crate::target_snap::Rect>) {}
    /// Undo the last window action made by a gesture. Returns what the status should say.
    fn undo_window(&mut self) -> String { "Nothing to undo".into() }
    /// Why the window layer last canceled a preview, once (see gestures::cancel_words).
    fn take_cancel(&mut self) -> Option<&'static str> { None }
    fn pointer_position(&self) -> Option<(f32, f32)> { None }
    fn scroll_target(&self) -> Option<ScrollTarget> { None }
    fn begin_snap_drag(&mut self, _x: f32, _y: f32) -> bool { false }
    fn finish_snap_drag(&mut self, _x: f32, _y: f32) -> bool { false }
}

pub struct DryRun;

impl Desktop for DryRun {
    fn name(&self) -> &'static str {
        "dry-run"
    }
    fn screen(&self) -> (f32, f32) {
        (1920.0, 1080.0)
    }
    fn motion(&mut self, _x: f32, _y: f32) {}
    fn button(&mut self, b: u8, down: bool) {
        eprintln!("vhand: button {b} {}", if down { "down" } else { "up" });
    }
    fn keys(&mut self, combo: &str) {
        eprintln!("vhand: keys {combo}");
    }
}

/// Whether a raw pointer report means a person moved the mouse.
/// An absolute device (UTM's virtual tablet) can repeat its last position, for example when the
/// guest cursor was moved by us; only a changed position counts. A relative device (a mouse or
/// trackpad) counts when it moved at all. Values are the raw axis values, as (integral, frac).
pub fn real_pointer_motion(absolute: bool, last: Option<&[(i32, u32)]>, now: &[(i32, u32)]) -> bool {
    if absolute {
        last != Some(now)
    } else {
        now.iter().any(|&(i, f)| i != 0 || f != 0)
    }
}

#[cfg(target_os = "linux")]
pub mod x11 {
    use super::{Desktop, Feedback, InputOwner, PhysicalActivity, ScrollTarget, WindowAction};
    use crate::window_gestures::{Hud, WindowGestures};
    use std::time::{Duration, Instant};
    use std::collections::HashSet;
    use x11rb::connection::{Connection, RequestConnection};
    use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
    use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, ChangeWindowAttributesAux, ConfigureWindowAux, CreateWindowAux, EventMask as CoreEventMask, Rectangle, StackMode, Window, WindowClass, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT};
    use x11rb::protocol::xinput::{ConnectionExt as _, Device, DeviceType, EventMask, XIEventMask};
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::protocol::Event;
    use x11rb::rust_connection::RustConnection;

    const MARK: u16 = 48;

    #[derive(Default)]
    struct InputDevices {
        keyboards: HashSet<u16>,
        pointers: HashSet<u16>,
        /// Pointers that report positions (tablets), not movements.
        absolute: HashSet<u16>,
    }

    pub struct X11 {
        conn: RustConnection,
        root: Window,
        screen_index: usize,
        windows: Option<WindowGestures>,
        holo: Option<crate::holo_view::HoloLayer>,
        size: (f32, f32),
        min_keycode: u8,
        per: u8,
        keysyms: Vec<u32>,
        mark: Option<Window>,
        aim_colors: (u32, u32),
        aim_confirmation: Option<Instant>,
        aim_on: bool,
        feedback_hud: Option<Hud>,
        devices: Option<InputDevices>,
        pointer_buttons: HashSet<(u16, u32)>,
        /// Last raw position from each absolute pointer, to ignore repeats.
        last_absolute: std::collections::HashMap<u16, Vec<(i32, u32)>>,
        active_window_atom: Option<Atom>,
        outline: Option<Window>,
        outline_at: Option<(i16, i16, u16, u16)>,
        /// Last focused window and its class, so the class is read only when focus moves.
        focus_cache: Option<(Window, String)>,
    }

    impl X11 {
        pub fn connect() -> Result<Self, String> {
            let (conn, screen) = x11rb::connect(None).map_err(|e| format!("no X display: {e}"))?;
            conn.extension_information(x11rb::protocol::xtest::X11_EXTENSION_NAME)
                .map_err(|e| e.to_string())?
                .ok_or("the X server has no XTEST extension")?;
            let s = &conn.setup().roots[screen];
            let (root, size) = (s.root, (s.width_in_pixels as f32, s.height_in_pixels as f32));
            conn.change_window_attributes(root, &ChangeWindowAttributesAux::new().event_mask(CoreEventMask::PROPERTY_CHANGE))
                .map_err(|err| err.to_string())?.check().map_err(|err| err.to_string())?;
            let (min, max) = (conn.setup().min_keycode, conn.setup().max_keycode);
            let map = conn.get_keyboard_mapping(min, max - min + 1).map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?;
            let devices = match Self::watch_input(&conn, root) {
                Ok(devices) => Some(devices),
                Err(err) => {
                    eprintln!("vhand: physical input handoff unavailable: {err}");
                    None
                }
            };
            let active_window_atom = conn.intern_atom(true, b"_NET_ACTIVE_WINDOW").ok()
                .and_then(|cookie| cookie.reply().ok()).map(|reply| reply.atom).filter(|atom| *atom != 0);
            Ok(Self { conn, root, screen_index: screen, windows: None, holo: None, size, min_keycode: min, per: map.keysyms_per_keycode, keysyms: map.keysyms, mark: None, aim_colors: (0, 0), aim_confirmation: None, aim_on: false, feedback_hud: None, devices, pointer_buttons: HashSet::new(), last_absolute: Default::default(), active_window_atom, focus_cache: None, outline: None, outline_at: None })
        }

        /// The window the window manager calls active, else the X input focus.
        fn active_window(&self) -> Option<Window> {
            if let Some(atom) = self.active_window_atom {
                let reply = self.conn.get_property(false, self.root, atom, AtomEnum::WINDOW, 0, 1).ok()
                    .and_then(|cookie| cookie.reply().ok());
                if let Some(window) = reply.as_ref().and_then(|r| r.value32()).and_then(|mut v| v.next()) {
                    if window != 0 {
                        return Some(window);
                    }
                }
            }
            let focus = self.conn.get_input_focus().ok()?.reply().ok()?.focus;
            (focus > 1 && focus != self.root).then_some(focus) // 0 = none, 1 = pointer root
        }

        /// WM_CLASS of a window or of its nearest parent that has one (the input focus can be a
        /// child window). Returns the class part, or the instance part if the class is empty.
        fn window_class(&self, mut window: Window) -> Option<String> {
            for _ in 0..4 {
                if window == 0 || window == self.root {
                    return None;
                }
                let reply = self.conn.get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 64).ok()?.reply().ok()?;
                if !reply.value.is_empty() {
                    let mut parts = reply.value.split(|b| *b == 0);
                    let instance = parts.next().unwrap_or_default();
                    let class = parts.next().filter(|c| !c.is_empty()).unwrap_or(instance);
                    return std::str::from_utf8(class).ok().map(str::to_owned);
                }
                window = self.conn.query_tree(window).ok()?.reply().ok()?.parent;
            }
            None
        }

        fn ensure_windows(&mut self) {
            if self.windows.is_none() {
                let screen = &self.conn.setup().roots[self.screen_index];
                match WindowGestures::new(&self.conn, screen) {
                    Ok(windows) => self.windows = Some(windows),
                    Err(err) => eprintln!("vhand: window gesture feedback unavailable: {err}"),
                }
            }
        }

        fn watch_input(conn: &RustConnection, root: Window) -> Result<InputDevices, Box<dyn std::error::Error>> {
            let version = conn.xinput_xi_query_version(2, 1)?.reply()?;
            if (version.major_version, version.minor_version) < (2, 1) {
                return Err("XInput 2.1 is required".into());
            }
            conn.xinput_xi_select_events(root, &[
                EventMask {
                    deviceid: Device::ALL_MASTER.into(),
                    mask: vec![XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_MOTION
                        | XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_BUTTON_RELEASE],
                },
                EventMask { deviceid: Device::ALL.into(), mask: vec![XIEventMask::HIERARCHY] },
            ])?.check()?;
            Self::input_devices(conn)
        }

        fn input_devices(conn: &RustConnection) -> Result<InputDevices, Box<dyn std::error::Error>> {
            let mut devices = InputDevices::default();
            for device in conn.xinput_xi_query_device(Device::ALL)?.reply()?.infos {
                if !device.enabled {
                    continue;
                }
                if device.type_ == DeviceType::SLAVE_KEYBOARD && !device.name.ends_with(b"XTEST keyboard") {
                    devices.keyboards.insert(device.deviceid);
                }
                if device.type_ == DeviceType::SLAVE_POINTER && !device.name.ends_with(b"XTEST pointer") {
                    devices.pointers.insert(device.deviceid);
                    let absolute = device.classes.iter().any(|c| matches!(&c.data,
                        x11rb::protocol::xinput::DeviceClassData::Valuator(v) if v.mode == x11rb::protocol::xinput::ValuatorMode::ABSOLUTE));
                    if absolute {
                        devices.absolute.insert(device.deviceid);
                    }
                }
            }
            Ok(devices)
        }

        fn is_physical_pointer(&self, id: u16) -> bool {
            self.devices.as_ref().is_some_and(|devices| devices.pointers.contains(&id))
        }

        /// Blue ring plus a center dot. The middle is a hole, and the input shape is empty,
        /// so the mark shows the aim point without covering clicks.
        fn ensure_mark(&mut self) -> Result<(), String> {
            if self.mark.is_some() {
                return Ok(());
            }
            self.conn.extension_information(x11rb::protocol::shape::X11_EXTENSION_NAME)
                .map_err(|e| e.to_string())?
                .ok_or("no Shape extension")?;
            let screen = &self.conn.setup().roots[self.screen_index];
            let blue = self.conn.alloc_color(screen.default_colormap, 0x2200, 0x66FF, 0xFFFF)
                .map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?.pixel;
            let confirmed = self.conn.alloc_color(screen.default_colormap, 0x86ff, 0xefff, 0xacff)
                .ok().and_then(|reply| reply.reply().ok()).map_or(blue, |reply| reply.pixel);
            self.aim_colors = (blue, confirmed);
            let win = self.conn.generate_id().map_err(|e| e.to_string())?;
            let aux = CreateWindowAux::new()
                .override_redirect(1u32)
                .background_pixel(blue)
                .border_pixel(blue)
                .save_under(1u32);
            self.conn.create_window(0, win, self.root, 0, 0, MARK, MARK, 0, WindowClass::INPUT_OUTPUT, x11rb::COPY_FROM_PARENT, &aux)
                .map_err(|e| e.to_string())?;
            let mut dots = Vec::new();
            let c = (MARK as f32 - 1.0) / 2.0;
            for y in 0..MARK as i16 {
                for x in 0..MARK as i16 {
                    let d = (x as f32 - c).hypot(y as f32 - c);
                    if (16.0..=22.0).contains(&d) || d <= 3.0 {
                        dots.push(Rectangle { x, y, width: 1, height: 1 });
                    }
                }
            }
            self.conn.shape_rectangles(SO::SET, SK::BOUNDING, x11rb::protocol::xproto::ClipOrdering::UNSORTED, win, 0, 0, &dots).map_err(|e| e.to_string())?;
            self.conn.shape_rectangles(SO::SET, SK::INPUT, x11rb::protocol::xproto::ClipOrdering::UNSORTED, win, 0, 0, &[]).map_err(|e| e.to_string())?;
            self.mark = Some(win);
            Ok(())
        }

        /// A 2 px blue frame around the snapped control. Input passes straight through it.
        fn ensure_outline(&mut self) -> Result<Window, String> {
            if let Some(win) = self.outline {
                return Ok(win);
            }
            self.ensure_mark()?; // checks the Shape extension and picks the aim colours
            let win = self.conn.generate_id().map_err(|e| e.to_string())?;
            let aux = CreateWindowAux::new().override_redirect(1u32).background_pixel(self.aim_colors.0);
            self.conn.create_window(0, win, self.root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, x11rb::COPY_FROM_PARENT, &aux)
                .map_err(|e| e.to_string())?;
            self.conn.shape_rectangles(SO::SET, SK::INPUT, x11rb::protocol::xproto::ClipOrdering::UNSORTED, win, 0, 0, &[])
                .map_err(|e| e.to_string())?;
            self.outline = Some(win);
            Ok(win)
        }

        fn place_mark(&mut self, x: f32, y: f32) {
            let Some(win) = self.mark else { return };
            let half = (MARK / 2) as i32;
            let _ = self.conn.configure_window(win, &ConfigureWindowAux::new()
                .x(x as i32 - half)
                .y(y as i32 - half)
                .stack_mode(StackMode::ABOVE));
            let _ = self.conn.map_window(win);
            let _ = self.conn.flush();
        }

        fn paint_aim(&self, pixel: u32) {
            if let Some(win) = self.mark {
                let _ = self.conn.change_window_attributes(win, &ChangeWindowAttributesAux::new().background_pixel(pixel));
                let _ = self.conn.clear_area(false, win, 0, 0, 0, 0);
                let _ = self.conn.flush();
            }
        }

        fn keycode(&self, keysym: u32) -> Option<u8> {
            self.keysyms
                .chunks(self.per.max(1) as usize)
                .position(|codes| codes.contains(&keysym))
                .map(|i| self.min_keycode + i as u8)
        }

        fn fake(&self, kind: u8, detail: u8, x: i16, y: i16) {
            let _ = self.conn.xtest_fake_input(kind, detail, x11rb::CURRENT_TIME, self.root, x, y, 0);
        }
    }

    impl Drop for X11 {
        fn drop(&mut self) {
            if let Some(win) = self.mark.take() {
                let _ = self.conn.destroy_window(win);
                let _ = self.conn.flush();
            }
        }
    }

    impl Desktop for X11 {
        fn name(&self) -> &'static str {
            "x11-xtest"
        }
        fn screen(&self) -> (f32, f32) {
            self.size
        }
        fn motion(&mut self, x: f32, y: f32) {
            self.fake(MOTION_NOTIFY_EVENT, 0, x as i16, y as i16);
            if let Some(windows) = self.windows.as_mut() {
                if let Err(err) = windows.move_snap_drag(&self.conn, (x as i32, y as i32)) {
                    eprintln!("vhand: could not move snapped window: {err}");
                }
            }
            let _ = self.conn.flush();
        }
        fn begin_snap_drag(&mut self, x: f32, y: f32) -> bool {
            self.ensure_windows();
            let Some(windows) = self.windows.as_mut() else { return false };
            windows.begin_snap_drag(&self.conn, (x as i32, y as i32), self.mark)
                .unwrap_or_else(|err| {
                    eprintln!("vhand: title-bar drag unavailable: {err}");
                    false
                })
        }

        fn finish_snap_drag(&mut self, x: f32, y: f32) -> bool {
            let Some(windows) = self.windows.as_mut() else { return false };
            windows.finish_snap_drag(&self.conn, (x as i32, y as i32)).unwrap_or_else(|err| {
                eprintln!("vhand: could not finish tile: {err}");
                true
            })
        }

        fn show_aim(&mut self, on: bool) {
            if on == self.aim_on {
                return;
            }
            if on {
                if let Err(e) = self.ensure_mark() {
                    eprintln!("vhand: blue cursor unavailable: {e}");
                    return;
                }
            } else if let Some(win) = self.mark {
                let _ = self.conn.unmap_window(win);
                let _ = self.conn.flush();
            }
            self.aim_on = on;
        }
        fn aim_at(&mut self, x: f32, y: f32) {
            if self.aim_on {
                self.place_mark(x, y);
            }
        }
        fn gesture_feedback(&mut self, feedback: Option<Feedback>) {
            let screen = &self.conn.setup().roots[self.screen_index];
            if feedback.is_some() && self.feedback_hud.is_none() {
                match Hud::new(&self.conn, screen, 284) {
                    Ok(hud) => self.feedback_hud = Some(hud),
                    Err(err) => eprintln!("vhand: gesture feedback unavailable: {err}"),
                }
            }
            if let Some(hud) = &self.feedback_hud {
                if let Err(err) = hud.feedback(&self.conn, (screen.width_in_pixels, screen.height_in_pixels), feedback) {
                    eprintln!("vhand: gesture feedback: {err}");
                }
            }
        }
        fn confirm_click(&mut self) {
            if self.aim_on {
                self.aim_confirmation = Some(Instant::now() + Duration::from_millis(125));
                self.paint_aim(self.aim_colors.1);
            }
        }
        fn confirmation_sound(&mut self) {
            let _ = self.conn.bell(-45);
            let _ = self.conn.flush();
        }
        fn window_gesture(&mut self, action: WindowAction) {
            if matches!(action, WindowAction::Preview(..) | WindowAction::Hint(_) | WindowAction::Volume(_) | WindowAction::MediaHold(_) | WindowAction::Media(_) | WindowAction::Workspace(_)) {
                self.ensure_windows();
            }
            if let Some(windows) = self.windows.as_mut() {
                if let Err(e) = windows.update(&self.conn, action) {
                    eprintln!("vhand: window gesture: {e}");
                }
            }
        }
        fn undo_window(&mut self) -> String {
            self.ensure_windows();
            let Some(windows) = self.windows.as_mut() else { return "Undo is unavailable".into() };
            windows.undo(&self.conn).unwrap_or_else(|err| {
                eprintln!("vhand: undo: {err}");
                "Could not undo the last window action".into()
            })
        }
        fn take_cancel(&mut self) -> Option<&'static str> {
            self.windows.as_mut().and_then(|w| w.take_cancel())
        }
        fn holo(&mut self, view: &crate::holo::HoloView) {
            if self.holo.is_none() && view.open {
                let screen = &self.conn.setup().roots[self.screen_index];
                match crate::holo_view::HoloLayer::new(&self.conn, screen) {
                    Ok(layer) => self.holo = Some(layer),
                    Err(e) => eprintln!("vhand: holo panels unavailable: {e}"),
                }
            }
            if let Some(layer) = self.holo.as_mut() {
                if let Err(e) = layer.update(&self.conn, view) {
                    eprintln!("vhand: holo panels: {e}");
                }
            }
        }
        fn tick(&mut self) {
            if self.aim_confirmation.is_some_and(|end| Instant::now() >= end) {
                self.aim_confirmation = None;
                self.paint_aim(self.aim_colors.0);
            }
            if let Some(windows) = self.windows.as_mut() {
                if let Err(e) = windows.tick(&self.conn) {
                    eprintln!("vhand: window gesture feedback: {e}");
                }
            }
            if let Some(layer) = self.holo.as_mut() {
                if let Err(e) = layer.tick(&self.conn) {
                    eprintln!("vhand: holo panels: {e}");
                }
            }
        }
        fn physical_activity(&mut self) -> PhysicalActivity {
            let mut owner = None;
            while let Ok(Some(event)) = self.conn.poll_for_event() {
                match event {
                    Event::XinputRawKeyPress(event)
                        if self.devices.as_ref().is_some_and(|d| d.keyboards.contains(&event.sourceid)) =>
                    {
                        // Use only the source device. Never inspect the key code.
                        owner = Some(InputOwner::Keyboard);
                    }
                    Event::XinputRawMotion(event) if self.is_physical_pointer(event.sourceid) => {
                        let now: Vec<(i32, u32)> = event.axisvalues_raw.iter().map(|v| (v.integral, v.frac)).collect();
                        let absolute = self.devices.as_ref().is_some_and(|d| d.absolute.contains(&event.sourceid));
                        let moved = super::real_pointer_motion(absolute, self.last_absolute.get(&event.sourceid).map(|v| v.as_slice()), &now);
                        if absolute {
                            self.last_absolute.insert(event.sourceid, now);
                        }
                        if moved {
                            owner = Some(InputOwner::Pointer);
                        }
                    }
                    Event::XinputRawButtonPress(event) if self.is_physical_pointer(event.sourceid) => {
                        if !(4..=7).contains(&event.detail) {
                            self.pointer_buttons.insert((event.sourceid, event.detail));
                        }
                        owner = Some(InputOwner::Pointer);
                    }
                    Event::XinputRawButtonRelease(event) if self.is_physical_pointer(event.sourceid) => {
                        self.pointer_buttons.remove(&(event.sourceid, event.detail));
                        owner = Some(InputOwner::Pointer);
                    }
                    Event::PropertyNotify(event) if event.window == self.root => {
                        if let Some(windows) = self.windows.as_mut() {
                            if let Err(err) = windows.root_property_changed(&self.conn, event.atom) {
                                eprintln!("vhand: could not update gesture previews: {err}");
                            }
                        }
                    }
                    Event::XinputHierarchy(_) if self.devices.is_some() => {
                        if let Ok(devices) = Self::input_devices(&self.conn) {
                            self.pointer_buttons.retain(|(id, _)| devices.pointers.contains(id));
                            self.devices = Some(devices);
                        }
                    }
                    _ => {}
                }
            }
            PhysicalActivity { owner, pointer_down: !self.pointer_buttons.is_empty() }
        }
        fn focused_window(&self) -> Option<u32> {
            self.focus_cache.as_ref().map(|(window, _)| *window)
        }
        fn snap_outline(&mut self, target: Option<crate::target_snap::Rect>) {
            const PAD: i16 = 3;
            const LINE: u16 = 2;
            let at = target.map(|r| (
                r.x.round() as i16 - PAD,
                r.y.round() as i16 - PAD,
                (r.w.round().max(1.0) as u16).saturating_add(2 * PAD as u16),
                (r.h.round().max(1.0) as u16).saturating_add(2 * PAD as u16),
            ));
            if at == self.outline_at {
                return;
            }
            self.outline_at = at;
            let Some((x, y, w, h)) = at else {
                if let Some(win) = self.outline {
                    let _ = self.conn.unmap_window(win);
                    let _ = self.conn.flush();
                }
                return;
            };
            let win = match self.ensure_outline() {
                Ok(win) => win,
                Err(err) => {
                    eprintln!("vhand: snap outline unavailable: {err}");
                    return;
                }
            };
            let frame = [
                Rectangle { x: 0, y: 0, width: w, height: LINE },
                Rectangle { x: 0, y: h.saturating_sub(LINE) as i16, width: w, height: LINE },
                Rectangle { x: 0, y: 0, width: LINE, height: h },
                Rectangle { x: w.saturating_sub(LINE) as i16, y: 0, width: LINE, height: h },
            ];
            let _ = self.conn.configure_window(win, &ConfigureWindowAux::new()
                .x(i32::from(x)).y(i32::from(y)).width(u32::from(w)).height(u32::from(h)).stack_mode(StackMode::ABOVE));
            let _ = self.conn.shape_rectangles(SO::SET, SK::BOUNDING, x11rb::protocol::xproto::ClipOrdering::UNSORTED, win, 0, 0, &frame);
            let _ = self.conn.map_window(win);
            // Keep the aim ring above the outline.
            if let Some(mark) = self.mark.filter(|_| self.aim_on) {
                let _ = self.conn.configure_window(mark, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
            }
            let _ = self.conn.flush();
        }
        fn focused_app(&mut self) -> Option<String> {
            let window = self.active_window()?;
            if let Some((cached, class)) = &self.focus_cache {
                if *cached == window {
                    return Some(class.clone());
                }
            }
            let class = self.window_class(window)?;
            self.focus_cache = Some((window, class.clone()));
            Some(class)
        }
        fn pointer_position(&self) -> Option<(f32, f32)> {
            let pointer = self.conn.query_pointer(self.root).ok()?.reply().ok()?;
            pointer.same_screen.then_some((f32::from(pointer.root_x), f32::from(pointer.root_y)))
        }

        fn scroll_target(&self) -> Option<ScrollTarget> {
            let pointer = self.conn.query_pointer(self.root).ok()?;
            let focus = self.conn.get_input_focus().ok()?;
            let pointer = pointer.reply().ok()?;
            let focus = focus.reply().ok()?;
            pointer.same_screen.then_some(ScrollTarget {
                x: pointer.root_x,
                y: pointer.root_y,
                window: pointer.child,
                focus: focus.focus,
            })
        }

        fn button(&mut self, b: u8, down: bool) {
            self.fake(if down { BUTTON_PRESS_EVENT } else { BUTTON_RELEASE_EVENT }, b, 0, 0);
            let _ = self.conn.flush();
        }
        fn keys(&mut self, combo: &str) {
            let codes: Vec<u8> = combo.split('+').filter_map(|k| super::keysym(k.trim()).and_then(|s| self.keycode(s))).collect();
            if codes.len() != combo.split('+').count() {
                eprintln!("vhand: unknown key in {combo:?}");
                return;
            }
            for c in &codes {
                self.fake(KEY_PRESS_EVENT, *c, 0, 0);
            }
            for c in codes.iter().rev() {
                self.fake(KEY_RELEASE_EVENT, *c, 0, 0);
            }
            let _ = self.conn.flush();
        }
    }
}

/// X11 keysym for the key names used in settings ("ctrl+alt+Right").
pub fn keysym(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    Some(match lower.as_str() {
        "ctrl" | "control" => 0xffe3,
        "alt" => 0xffe9,
        "shift" => 0xffe1,
        "super" => 0xffeb,
        "left" => 0xff51,
        "up" => 0xff52,
        "right" => 0xff53,
        "down" => 0xff54,
        "enter" | "return" => 0xff0d,
        "esc" | "escape" => 0xff1b,
        "tab" => 0xff09,
        "space" => 0x20,
        "plus" => 0x2b,
        "minus" => 0x2d,
        "equal" => 0x3d,
        _ if name.len() == 1 => name.chars().next()? as u32,
        _ if lower.len() > 1 && lower.starts_with('f') && lower[1..].parse::<u32>().is_ok() => 0xffbd + lower[1..].parse::<u32>().ok()?,
        _ => return None,
    })
}

/// Carries out Actions; remembers held buttons so they can always be released.
pub struct Output {
    pub d: Box<dyn Desktop>,
    held: HashSet<u8>,
    momentum_target: Option<ScrollTarget>,
    pub window_snapping: bool,
    pub feedback_sounds: bool,
}

impl Output {
    pub fn new(d: Box<dyn Desktop>) -> Self {
        Self { d, held: HashSet::new(), momentum_target: None, window_snapping: false, feedback_sounds: false }
    }

    pub fn apply(&mut self, a: &Action) {
        match a {
            Action::Move(x, y) => self.d.motion(*x, *y),
            Action::Click(x, y) => {
                self.d.motion(*x, *y);
                self.d.button(1, true);
                self.d.button(1, false);
                self.d.confirm_click();
                self.confirmation_sound();
                eprintln!("vhand: click {x},{y}");
            }
            Action::Down(x, y) => {
                if self.window_snapping && self.d.begin_snap_drag(*x, *y) {
                    return;
                }
                self.d.motion(*x, *y);
                self.d.button(1, true);
                self.held.insert(1);
            }
            Action::Up(x, y) => {
                if !self.d.finish_snap_drag(*x, *y) && self.held.remove(&1) {
                    self.d.button(1, false);
                }
            }
            Action::Scroll(dx, dy) => self.scroll(*dx, *dy),
            Action::MomentumStart => {
                self.show_aim(false);
                self.momentum_target = self.d.scroll_target();
            }
            Action::MomentumScroll(dx, dy) => {
                if self.momentum_target_valid() {
                    self.scroll(*dx, *dy);
                } else {
                    self.clear_momentum_target();
                }
            }
            Action::MomentumEnd => self.clear_momentum_target(),
            Action::Keys(k, what) => {
                self.d.keys(k);
                eprintln!("vhand: {what} ({k})");
            }
            Action::Run(cmd, what) => {
                if self.d.name() == "dry-run" {
                    eprintln!("vhand: {what} (dry run: not started)");
                } else if let Some((prog, args)) = cmd.split_first() {
                    match Command::new(prog).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                        Ok(_) => {
                            if *what == "Smart Search" {
                                self.confirmation_sound();
                            }
                            eprintln!("vhand: {what}");
                        }
                        Err(e) => eprintln!("vhand: could not start {prog}: {e}"),
                    }
                }
            }
            Action::Pause => eprintln!("vhand: paused"),
            Action::Resume => eprintln!("vhand: tracking"),
            Action::Calibrated(_) => eprintln!("vhand: calibrated"),
            Action::Info(t) => eprintln!("vhand: {t}"),
            Action::Window(action) => self.d.window_gesture(*action),
            Action::Holo(view) => self.d.holo(view),
            Action::Pose(p) => eprintln!("vhand: app pose {}", p.0),
        }
    }

    fn scroll(&mut self, dx: i32, dy: i32) {
        for (ticks, button) in [(dy, if dy > 0 { 5 } else { 4 }), (dx, if dx > 0 { 7 } else { 6 })] {
            for _ in 0..ticks.unsigned_abs() {
                self.d.button(button, true);
                self.d.button(button, false);
            }
        }
    }

    pub fn momentum_target_valid(&self) -> bool {
        self.momentum_target.is_some_and(|target| self.d.scroll_target() == Some(target))
    }

    pub fn clear_momentum_target(&mut self) {
        self.momentum_target = None;
    }

    pub fn release_all(&mut self) {
        self.clear_momentum_target();
        self.d.window_gesture(WindowAction::Cancel);
        for b in self.held.drain().collect::<Vec<_>>() {
            self.d.button(b, false);
        }
    }

    pub fn confirmation_sound(&mut self) {
        if self.feedback_sounds {
            self.d.confirmation_sound();
        }
    }

    pub fn tick(&mut self) {
        self.d.tick();
    }

    pub fn show_aim(&mut self, on: bool) {
        self.d.show_aim(on);
    }

    pub fn aim_at(&mut self, x: f32, y: f32) {
        self.d.aim_at(x, y);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn keysyms() {
        assert_eq!(super::keysym("ctrl"), Some(0xffe3));
        assert_eq!(super::keysym("Right"), Some(0xff53));
        assert_eq!(super::keysym("a"), Some('a' as u32));
        assert_eq!(super::keysym("F5"), Some(0xffc2));
        assert_eq!(super::keysym("nonsense"), None);
    }

    #[test]
    fn a_tablet_repeating_its_position_is_not_a_takeover() {
        use super::real_pointer_motion as real;
        let at = [(500, 0), (300, 0)];
        assert!(real(true, None, &at), "first report from a tablet counts");
        assert!(!real(true, Some(&at), &at), "the same position again is an echo");
        assert!(real(true, Some(&at), &[(501, 0), (300, 0)]), "a moved tablet counts");
        assert!(real(false, None, &[(0, 0), (-2, 0)]), "a mouse that moved counts");
        assert!(!real(false, None, &[(0, 0), (0, 0)]), "a zero move does not");
    }
}
