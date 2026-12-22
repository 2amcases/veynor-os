//! Reads where the buttons and links of the focused window are, from the AT-SPI accessibility
//! bus (D-Bus), for target snapping. It runs on its own thread so a slow app can never stall
//! the hand loop, and every call has a short timeout.
//!
//! Only on-screen bounds and states are read: never names, text, values or window titles.
//! If accessibility is not running, snapping simply finds no targets.
use crate::target_snap::{Rect, MAX_TARGETS};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::Duration;
use zbus::blocking::Connection;
use zbus::zvariant::{DynamicDeserialize, DynamicType, OwnedObjectPath};

type Ref = (String, OwnedObjectPath);

const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COLLECTION: &str = "org.a11y.atspi.Collection";
const COMPONENT: &str = "org.a11y.atspi.Component";
const CALL_TIMEOUT: Duration = Duration::from_millis(300);

// AT-SPI enums (atspi-constants.h).
const STATE_ACTIVE: u32 = 1;
const STATE_SENSITIVE: u32 = 24;
const STATE_SHOWING: u32 = 25;
const STATE_VISIBLE: u32 = 30;
const MATCH_ALL: i32 = 1;
const MATCH_ANY: i32 = 2;
const SORT_CANONICAL: u32 = 1;
const COORDS_SCREEN: u32 = 0;
/// Controls a pinch can press: check box, check menu item, combo box, menu item, page tab,
/// push button, radio button, radio menu item, toggle button, link.
const ROLES: &[u32] = &[7, 8, 11, 35, 37, 43, 44, 45, 62, 88];
const MAX_APPS: usize = 64;
const MAX_WINDOWS: usize = 32;

/// The hand loop's side: ask for a read, pick up the latest result.
pub struct Targets {
    ask: SyncSender<()>,
    results: Receiver<Vec<Rect>>,
    pending: bool,
    /// The read in flight describes a window or scroll position that has since changed.
    stale: bool,
}

impl Targets {
    pub fn start() -> Option<Self> {
        let (ask, asks) = mpsc::sync_channel(1);
        let (send, results) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("vhand-atspi".into())
            .spawn(move || run(asks, send))
            .map_err(|err| eprintln!("vhand: target snapping unavailable: {err}"))
            .ok()?;
        Some(Self { ask, results, pending: false, stale: false })
    }

    /// Ask for a fresh read of the focused window, unless one is already running.
    pub fn request(&mut self) {
        if !self.pending && self.ask.try_send(()).is_ok() {
            self.pending = true;
        }
    }

    /// The newest finished read, if one arrived.
    pub fn poll(&mut self) -> Option<Vec<Rect>> {
        let mut latest = None;
        while let Ok(rects) = self.results.try_recv() {
            self.pending = false;
            if std::mem::take(&mut self.stale) {
                continue;
            }
            latest = Some(rects);
        }
        latest
    }

    /// Ignore any read already asked for: its result would describe the old window or the
    /// content before a scroll.
    pub fn discard(&mut self) {
        let _ = self.poll();
        self.stale = self.pending;
    }
}

fn run(asks: Receiver<()>, send: SyncSender<Vec<Rect>>) {
    let mut bus: Option<Connection> = None;
    let mut frame: Option<Ref> = None;
    let mut warned = false;
    while asks.recv().is_ok() {
        if bus.is_none() {
            bus = connect().map_err(|err| {
                if !warned {
                    eprintln!("vhand: accessibility bus unavailable, target snapping finds nothing: {err}");
                    warned = true;
                }
            }).ok();
        }
        let rects = match bus.as_ref().map(|c| read(c, &mut frame)) {
            Some(Ok(rects)) => rects,
            Some(Err(err)) => {
                if !warned {
                    eprintln!("vhand: could not read control positions: {err}");
                    warned = true;
                }
                bus = None;
                frame = None;
                vec![]
            }
            None => vec![],
        };
        if send.send(rects).is_err() {
            break;
        }
    }
}

fn connect() -> zbus::Result<Connection> {
    let session = Connection::session()?;
    let address: String = session
        .call_method(Some("org.a11y.Bus"), "/org/a11y/bus", Some("org.a11y.Bus"), "GetAddress", &())?
        .body()
        .deserialize()?;
    zbus::blocking::connection::Builder::address(address.as_str())?.method_timeout(CALL_TIMEOUT).build()
}

fn call<B, R>(c: &Connection, dest: &str, path: &str, iface: &str, method: &str, body: &B) -> zbus::Result<R>
where
    B: serde::Serialize + DynamicType,
    R: for<'s> DynamicDeserialize<'s>,
{
    c.call_method(Some(dest), path, Some(iface), method, body)?.body().deserialize()
}

fn bits(values: &[u32], words: usize) -> Vec<i32> {
    let mut out = vec![0u32; words];
    for v in values {
        out[(*v / 32) as usize] |= 1 << (v % 32);
    }
    out.into_iter().map(|w| w as i32).collect()
}

fn is_active(c: &Connection, r: &Ref) -> bool {
    call::<_, Vec<u32>>(c, &r.0, r.1.as_str(), ACCESSIBLE, "GetState", &())
        .is_ok_and(|state| state.first().is_some_and(|w| w & (1 << STATE_ACTIVE) != 0))
}

/// Bounds of the pressable, showing controls in the active window.
fn read(c: &Connection, frame: &mut Option<Ref>) -> zbus::Result<Vec<Rect>> {
    if !frame.as_ref().is_some_and(|f| is_active(c, f)) {
        *frame = None;
        let apps: Vec<Ref> = call(c, REGISTRY, ROOT, ACCESSIBLE, "GetChildren", &())?;
        'apps: for app in apps.iter().take(MAX_APPS) {
            let Ok(windows) = call::<_, Vec<Ref>>(c, &app.0, app.1.as_str(), ACCESSIBLE, "GetChildren", &()) else {
                continue;
            };
            for window in windows.iter().take(MAX_WINDOWS) {
                if is_active(c, window) {
                    *frame = Some(window.clone());
                    break 'apps;
                }
            }
        }
    }
    let Some(f) = frame.as_ref() else { return Ok(vec![]) };
    // MatchRule (aiia{ss}iaiiasib): states, match type, attributes, match type, roles, match
    // type, interfaces, match type, invert.
    let rule = (
        bits(&[STATE_SHOWING, STATE_VISIBLE, STATE_SENSITIVE], 2), MATCH_ALL,
        HashMap::<String, String>::new(), MATCH_ALL,
        bits(ROLES, 4), MATCH_ANY,
        Vec::<String>::new(), MATCH_ALL,
        false,
    );
    let matches: Vec<Ref> = call(c, &f.0, f.1.as_str(), COLLECTION, "GetMatches",
        &(rule, SORT_CANONICAL, MAX_TARGETS as i32, true))?;
    let mut rects = Vec::with_capacity(matches.len());
    for m in matches.iter().take(MAX_TARGETS) {
        if let Ok((x, y, w, h)) = call::<_, (i32, i32, i32, i32)>(c, &m.0, m.1.as_str(), COMPONENT, "GetExtents", &(COORDS_SCREEN,)) {
            rects.push(Rect { x: x as f32, y: y as f32, w: w as f32, h: h as f32 });
        }
    }
    Ok(rects)
}

#[cfg(test)]
mod tests {
    #[test]
    fn role_and_state_bitsets() {
        assert_eq!(super::bits(&[1, 33], 2), vec![2, 2]);
        assert_eq!(super::bits(&[31], 1), vec![i32::MIN], "bit 31 wraps to the sign bit, as D-Bus expects");
    }
}
