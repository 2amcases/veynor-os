//! Native XFCE window gestures. Preview windows never take keyboard or pointer input.
use crate::gestures::{WindowAction, WindowGesture, WorkspaceDirection, MINIMIZE_COMMIT_PX};
use crate::gestures::HoldFeedback;
use crate::input::{Feedback, TrackingState};
use crate::media::Media;
use crate::volume::{Level, Volume};
use std::error::Error;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ClipOrdering, ConfigureWindowAux, ConnectionExt as _,
    CreateGCAux, CreateWindowAux, EventMask, Gcontext, MapState, Pixmap, Rectangle, Screen,
    StackMode, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        UTF8_STRING,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST_STACKING,
        _NET_CURRENT_DESKTOP,
        _NET_NUMBER_OF_DESKTOPS,
        _NET_WM_DESKTOP,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WM_STATE,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_ALLOWED_ACTIONS,
        _NET_WM_ACTION_MINIMIZE,
        _NET_WM_ACTION_MOVE,
        _NET_WM_ACTION_RESIZE,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_STATE_FULLSCREEN,
        _NET_FRAME_EXTENTS,
        _NET_WORKAREA,
        _NET_SUPPORTED,
        _NET_MOVERESIZE_WINDOW,
        _NET_WM_NAME,
        WM_CHANGE_STATE,
    }
}

#[path = "snapping.rs"]
mod snapping;
use snapping::SnapDrag;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const STRIP_HEIGHT: u16 = 96;
const CARD_STEP: i32 = 156;
const STICKY_DESKTOP: u32 = u32::MAX;
/// How long the last window action can be undone.
pub const UNDO_WINDOW: Duration = Duration::from_secs(10);

/// How to put back the last window action made by a gesture.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Undo {
    /// Bring this window back to the front (after a switch or a minimize).
    Activate(Window, &'static str),
    /// Return to this workspace.
    Desktop(u32),
    /// Put a tiled window back where it was (client position and size).
    Geometry { window: Window, x: i32, y: i32, w: u32, h: u32 },
}

impl Undo {
    fn label(self) -> &'static str {
        match self {
            Self::Activate(_, label) => label,
            Self::Desktop(_) => "workspace switch",
            Self::Geometry { .. } => "tile",
        }
    }
}

struct Client {
    id: Window,
    title: Vec<u8>,
}

enum Preview {
    Strip(Vec<Client>),
    Shrink(Rectangle),
}

struct Drag {
    preview: Preview,
    desktop: u32,
    active: Window,
    drawn_delta: Option<i32>,
}

pub(super) struct Hud {
    window: Window,
    buffer: Pixmap,
    fill: Gcontext,
    card: Gcontext,
    accent: Gcontext,
    outline: Gcontext,
    text: Gcontext,
    card_text: Gcontext,
    width: u16,
}

pub struct WindowGestures {
    atoms: Atoms,
    hud: Hud,
    root: Window,
    screen: (u16, u16),
    drag: Option<Drag>,
    rejected: bool,
    hide_at: Option<Instant>,
    volume: Volume,
    media: Media,
    snapping: Option<SnapDrag>,
    workspace_pending: Option<(u32, Instant)>,
    undo: Option<(Undo, Instant)>,
    /// Why the last window preview ended without an action (see gestures::cancel_words).
    cancel: Option<&'static str>,
}

impl WindowGestures {
    pub fn new(conn: &RustConnection, screen: &Screen) -> Result<Self> {
        let atoms = Atoms::new(conn)?.reply()?;
        let hud = Hud::new(conn, screen, 584)?;
        Ok(Self {
            atoms,
            hud,
            root: screen.root,
            screen: (screen.width_in_pixels, screen.height_in_pixels),
            drag: None,
            rejected: false,
            hide_at: None,
            volume: Volume::default(),
            media: Media::default(),
            snapping: None,
            workspace_pending: None,
            undo: None,
            cancel: None,
        })
    }

    pub fn update(&mut self, conn: &RustConnection, action: WindowAction) -> Result<()> {
        match action {
            WindowAction::Preview(kind, delta) => {
                if self.rejected {
                    return Ok(());
                }
                if self.drag.is_none() {
                    self.drag = self.start(conn, kind)?;
                    if self.drag.is_none() {
                        self.rejected = true;
                        return self.hint(
                            conn,
                            match kind {
                                WindowGesture::Switch => {
                                    "Open two windows on this workspace to switch"
                                }
                                WindowGesture::Minimize => "No front window can be minimized",
                            },
                        );
                    }
                    self.hide_at = None;
                }
                let Some(drag) = self.drag.as_mut() else {
                    return Ok(());
                };
                let pixel = delta.round() as i32;
                if drag.drawn_delta == Some(pixel) {
                    return Ok(());
                }
                match &drag.preview {
                    Preview::Strip(clients) => self.hud.strip(conn, self.screen, clients, pixel)?,
                    Preview::Shrink(bounds) => self.hud.shrink(conn, *bounds, pixel as f32)?,
                }
                drag.drawn_delta = Some(pixel);
            }
            WindowAction::Finish(delta) => {
                let drag = self.drag.take();
                let rejected = std::mem::take(&mut self.rejected);
                if !rejected {
                    self.hide(conn)?;
                }
                match (drag, delta) {
                    (Some(drag), Some(delta)) => self.commit(conn, drag, delta)?,
                    (Some(_), None) => self.canceled(conn, "moved-back")?,
                    _ => {}
                }
            }
            WindowAction::Cancel => {
                self.snapping = None;
                self.workspace_pending = None;
                self.volume.stop();
                self.media.cancel();
                self.drag = None;
                self.rejected = false;
                self.hide(conn)?;
            }
            WindowAction::CancelSnap => {
                if self.snapping.take().is_some() {
                    self.hide(conn)?;
                }
            }
            WindowAction::Hint(message) => self.hint(conn, message)?,
            WindowAction::Volume(steps) => self.volume.move_to(steps),
            WindowAction::VolumeEnd => {
                self.volume.stop();
                self.hide(conn)?;
            }
            WindowAction::MediaHold(progress) => {
                self.hide_at = None;
                self.hud.meter(
                    conn,
                    self.screen,
                    "Hold for play / pause",
                    u32::from(progress),
                    false,
                )?;
            }
            WindowAction::MediaHoldEnd => self.hide(conn)?,
            WindowAction::Media(command) => self.media.request(command),
            WindowAction::Workspace(direction) => self.switch_workspace(conn, direction)?,
        }
        conn.flush()?;
        Ok(())
    }

    pub fn root_property_changed(&mut self, conn: &RustConnection, property: Atom) -> Result<()> {
        self.snap_context_changed(conn, property)?;
        if property == self.atoms._NET_CURRENT_DESKTOP {
            self.report_workspace(conn)?;
        }
        Ok(())
    }

    fn report_workspace(&mut self, conn: &RustConnection) -> Result<()> {
        let Some((target, _)) = self.workspace_pending else { return Ok(()) };
        if self.workspace_property(conn, self.atoms._NET_CURRENT_DESKTOP)? == Some(target) {
            self.workspace_pending = None;
            if self.drag.is_none() && self.snapping.is_none() && !self.volume.active() {
                self.hint(conn, &format!("Workspace {}", target + 1))?;
            }
        }
        Ok(())
    }

    pub fn tick(&mut self, conn: &RustConnection) -> Result<()> {
        if self.workspace_pending.is_some_and(|(_, deadline)| Instant::now() >= deadline) {
            self.report_workspace(conn)?;
            self.workspace_pending = None;
        }
        if let Some(result) = self.media.tick() {
            if self.drag.is_none() && self.snapping.is_none() && !self.volume.active() {
                self.hint(conn, result.unwrap_or_else(|reason| reason))?;
            }
        }
        if let Some(result) = self.volume.tick() {
            match result {
                Ok(level) => {
                    self.hide_at = None;
                    self.hud.volume(conn, self.screen, level)?;
                    conn.flush()?;
                }
                Err(reason) => self.hint(conn, reason)?,
            }
        }
        if self.hide_at.is_some_and(|end| Instant::now() >= end) {
            self.hide(conn)?;
            conn.flush()?;
        }
        Ok(())
    }

    fn hide(&mut self, conn: &RustConnection) -> Result<()> {
        self.hide_at = None;
        conn.unmap_window(self.hud.window)?;
        Ok(())
    }

    fn hint(&mut self, conn: &RustConnection, message: &str) -> Result<()> {
        self.hud.hint(conn, self.screen, message)?;
        self.hide_at = Some(Instant::now() + Duration::from_millis(1300));
        conn.flush()?;
        Ok(())
    }

    fn workspace_property(&self, conn: &RustConnection, property: Atom) -> Result<Option<u32>> {
        let reply = conn
            .get_property(false, self.root, property, AtomEnum::CARDINAL, 0, 1)?
            .reply()?;
        Ok(reply.value32().and_then(|mut values| values.next()))
    }

    fn switch_workspace(
        &mut self,
        conn: &RustConnection,
        direction: WorkspaceDirection,
    ) -> Result<()> {
        let active = self.workspace_property(conn, self.atoms._NET_CURRENT_DESKTOP)?;
        let count = self.workspace_property(conn, self.atoms._NET_NUMBER_OF_DESKTOPS)?;
        let (Some(active), Some(count)) = (active, count) else {
            return self.hint(conn, "Workspace switching unavailable");
        };
        if count <= 1 || active >= count {
            return self.hint(conn, "Only one workspace is available");
        }
        let target = match direction {
            WorkspaceDirection::Previous => active.checked_sub(1),
            WorkspaceDirection::Next => active.checked_add(1).filter(|&next| next < count),
        };
        let Some(target) = target else {
            return self.hint(conn, "Already at the edge of the workspace list");
        };
        send(
            conn,
            self.root,
            self.root,
            self.atoms._NET_CURRENT_DESKTOP,
            [target, x11rb::CURRENT_TIME, 0, 0, 0],
        )?;
        self.workspace_pending = Some((target, Instant::now() + Duration::from_millis(420)));
        self.remember(Undo::Desktop(active));
        Ok(())
    }

    fn context(&self, conn: &RustConnection) -> Result<(Option<u32>, Window, Vec<Window>)> {
        let desktop = conn.get_property(
            false,
            self.root,
            self.atoms._NET_CURRENT_DESKTOP,
            AtomEnum::CARDINAL,
            0,
            1,
        )?;
        let active = conn.get_property(
            false,
            self.root,
            self.atoms._NET_ACTIVE_WINDOW,
            AtomEnum::WINDOW,
            0,
            1,
        )?;
        let stack = conn.get_property(
            false,
            self.root,
            self.atoms._NET_CLIENT_LIST_STACKING,
            AtomEnum::WINDOW,
            0,
            4096,
        )?;
        let desktop = desktop
            .reply()?
            .value32()
            .and_then(|mut values| values.next());
        let active = active
            .reply()?
            .value32()
            .and_then(|mut values| values.next())
            .unwrap_or(x11rb::NONE);
        let stack = stack.reply()?.value32().into_iter().flatten().collect();
        Ok((desktop, active, stack))
    }

    fn start(&self, conn: &RustConnection, kind: WindowGesture) -> Result<Option<Drag>> {
        let (desktop, active, mut stack) = self.context(conn)?;
        let Some(desktop) = desktop else {
            return Ok(None);
        };
        let preview = match kind {
            WindowGesture::Switch => {
                stack.reverse();
                if let Some(index) = stack.iter().position(|&id| id == active) {
                    stack.swap(0, index);
                }
                let mut clients = Vec::new();
                for id in stack {
                    if self.eligible(conn, id, desktop, false) {
                        clients.push(Client {
                            id,
                            title: self.title(conn, id),
                        });
                    }
                }
                if clients.len() < 2 {
                    return Ok(None);
                }
                Preview::Strip(clients)
            }
            WindowGesture::Minimize => {
                if !stack.contains(&active) || !self.eligible(conn, active, desktop, true) {
                    return Ok(None);
                }
                let geometry = conn.get_geometry(active)?;
                let position = conn.translate_coordinates(active, self.root, 0, 0)?;
                let (Ok(g), Ok(p)) = (geometry.reply(), position.reply()) else {
                    return Ok(None);
                };
                Preview::Shrink(Rectangle {
                    x: p.dst_x,
                    y: p.dst_y,
                    width: g.width,
                    height: g.height,
                })
            }
        };
        Ok(Some(Drag {
            preview,
            desktop,
            active,
            drawn_delta: None,
        }))
    }

    fn eligible(
        &self,
        conn: &RustConnection,
        window: Window,
        desktop: u32,
        minimizing: bool,
    ) -> bool {
        let Ok(attrs) = conn.get_window_attributes(window) else {
            return false;
        };
        let at = &self.atoms;
        let ws = conn.get_property(false, window, at._NET_WM_DESKTOP, AtomEnum::CARDINAL, 0, 1);
        let ty = conn.get_property(false, window, at._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, 0, 16);
        let property = if minimizing {
            at._NET_WM_ALLOWED_ACTIONS
        } else {
            at._NET_WM_STATE
        };
        let permissions = conn.get_property(false, window, property, AtomEnum::ATOM, 0, 64);
        let (Ok(ws), Ok(ty), Ok(permissions)) = (ws, ty, permissions) else {
            return false;
        };
        let (Ok(attrs), Ok(ws), Ok(ty), Ok(permissions)) =
            (attrs.reply(), ws.reply(), ty.reply(), permissions.reply())
        else {
            return false;
        };
        let on_desktop = ws
            .value32()
            .and_then(|mut items| items.next())
            .is_some_and(|id| id == desktop || id == STICKY_DESKTOP);
        let regular = ty
            .value32()
            .and_then(|mut types| types.next())
            .map_or(true, |ty| {
                ty == at._NET_WM_WINDOW_TYPE_NORMAL || ty == at._NET_WM_WINDOW_TYPE_DIALOG
            });
        let permitted = permissions.value32().map_or(!minimizing, |mut values| {
            if minimizing {
                values.any(|value| value == at._NET_WM_ACTION_MINIMIZE)
            } else {
                !values.any(|value| value == at._NET_WM_STATE_SKIP_TASKBAR)
            }
        });
        !attrs.override_redirect
            && attrs.map_state == MapState::VIEWABLE
            && on_desktop
            && regular
            && permitted
    }

    fn title(&self, conn: &RustConnection, window: Window) -> Vec<u8> {
        let title = conn
            .get_property(
                false,
                window,
                self.atoms._NET_WM_NAME,
                self.atoms.UTF8_STRING,
                0,
                64,
            )
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.value);
        let title = title.filter(|value| !value.is_empty()).or_else(|| {
            conn.get_property(false, window, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 64)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .map(|reply| reply.value)
        });
        let title = title.unwrap_or_default();
        let title = String::from_utf8_lossy(&title);
        let label: Vec<u8> = title
            .trim()
            .chars()
            .take(20)
            .map(|c| {
                if c.is_ascii_graphic() || c == ' ' {
                    c as u8
                } else {
                    b'?'
                }
            })
            .collect();
        if label.is_empty() {
            b"Window".to_vec()
        } else {
            label
        }
    }

    fn commit(&mut self, conn: &RustConnection, drag: Drag, delta: f32) -> Result<()> {
        let (desktop, active, stack) = self.context(conn)?;
        if desktop != Some(drag.desktop) || active != drag.active {
            return self.canceled(conn, "front-changed");
        }

        let (target, kind, data, minimizing) = match drag.preview {
            Preview::Strip(clients) => {
                let index = selected_step(delta.round(), clients.len());
                if index == 0 {
                    return self.canceled(conn, "moved-back");
                }
                let id = clients[index.rem_euclid(clients.len() as i32) as usize].id;
                (
                    id,
                    self.atoms._NET_ACTIVE_WINDOW,
                    [2, x11rb::CURRENT_TIME, 0, 0, 0],
                    false,
                )
            }
            // ICCCM IconicState: minimize through the window manager.
            Preview::Shrink(_) => (
                drag.active,
                self.atoms.WM_CHANGE_STATE,
                [3, 0, 0, 0, 0],
                true,
            ),
        };
        if !stack.contains(&target) || !self.eligible(conn, target, drag.desktop, minimizing) {
            return self.canceled(conn, "window-gone");
        }
        send(conn, self.root, target, kind, data)?;
        self.remember(Undo::Activate(drag.active, if minimizing { "minimize" } else { "window switch" }));
        Ok(())
    }

    /// A preview ended with nothing done: say why, on the bar and in the status.
    fn canceled(&mut self, conn: &RustConnection, reason: &'static str) -> Result<()> {
        self.cancel = Some(reason);
        self.hint(conn, crate::gestures::cancel_words(reason))
    }

    /// The reason for the last cancel, once.
    pub fn take_cancel(&mut self) -> Option<&'static str> {
        self.cancel.take()
    }

    fn remember(&mut self, undo: Undo) {
        self.undo = Some((undo, Instant::now()));
    }

    /// Undo the last window action made by a gesture, within UNDO_WINDOW. Returns what the
    /// status line should say. Only a gesture's own action is ever undone, and only once.
    pub fn undo(&mut self, conn: &RustConnection) -> Result<String> {
        let Some((undo, at)) = self.undo.take() else {
            self.hint(conn, "Nothing to undo")?;
            return Ok("Nothing to undo".into());
        };
        if at.elapsed() > UNDO_WINDOW {
            self.hint(conn, "Too late to undo")?;
            return Ok("Too late to undo: window actions can be undone for 10 seconds".into());
        }
        let (_, _, stack) = self.context(conn)?;
        let done = match undo {
            Undo::Activate(window, _) if stack.contains(&window) => {
                send(conn, self.root, window, self.atoms._NET_ACTIVE_WINDOW, [2, x11rb::CURRENT_TIME, 0, 0, 0])?;
                true
            }
            Undo::Desktop(desktop) => {
                let count = self.workspace_property(conn, self.atoms._NET_NUMBER_OF_DESKTOPS)?;
                if count.is_some_and(|count| desktop < count) {
                    send(conn, self.root, self.root, self.atoms._NET_CURRENT_DESKTOP, [desktop, x11rb::CURRENT_TIME, 0, 0, 0])?;
                    true
                } else {
                    false
                }
            }
            Undo::Geometry { window, x, y, w, h } if stack.contains(&window) => {
                self.restore_geometry(conn, window, (x, y, w, h))?;
                true
            }
            _ => false,
        };
        let message = if done {
            format!("Undid the {}", undo.label())
        } else {
            format!("Could not undo the {}: that window or workspace is gone", undo.label())
        };
        self.hint(conn, &message)?;
        conn.flush()?;
        Ok(message)
    }
}

fn send(
    conn: &RustConnection,
    root: Window,
    target: Window,
    kind: Atom,
    data: [u32; 5],
) -> Result<()> {
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
        ClientMessageEvent::new(32, target, kind, data),
    )?;
    Ok(())
}

fn selected_step(delta: f32, count: usize) -> i32 {
    let max = count as i32 - 1;
    (-(delta / CARD_STEP as f32).round() as i32).clamp(-max, max)
}

impl Hud {
    pub(super) fn new(conn: &RustConnection, screen: &Screen, max_width: u16) -> Result<Self> {
        let window = conn.generate_id()?;
        let buffer = conn.generate_id()?;
        let fill = conn.generate_id()?;
        let card = conn.generate_id()?;
        let accent = conn.generate_id()?;
        let outline = conn.generate_id()?;
        let text = conn.generate_id()?;
        let card_text = conn.generate_id()?;
        let font = conn.generate_id()?;
        let width = screen.width_in_pixels.min(max_width);

        let pixel = |r, g, b| -> Result<u32> {
            Ok(conn
                .alloc_color(screen.default_colormap, r, g, b)?
                .reply()?
                .pixel)
        };
        let background = pixel(0x1010, 0x1818, 0x2a2a)?;
        let card_bg = pixel(0x2424, 0x3333, 0x4c4c)?;
        let blue = pixel(0x5454, 0xa3a3, 0xffff)?;
        let muted = pixel(0x8595, 0x9393, 0xb3b3)?;
        let white = screen.white_pixel;
        conn.create_window(
            screen.root_depth,
            window,
            screen.root,
            0,
            0,
            width,
            STRIP_HEIGHT,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .override_redirect(1)
                .background_pixel(background),
        )?
        .check()?;
        conn.shape_rectangles(
            SO::SET,
            SK::INPUT,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            &[],
        )?
        .check()?;
        conn.create_pixmap(screen.root_depth, buffer, window, width, STRIP_HEIGHT)?;
        conn.create_gc(
            fill,
            buffer,
            &CreateGCAux::new()
                .foreground(background)
                .graphics_exposures(0),
        )?;
        conn.create_gc(card, buffer, &CreateGCAux::new().foreground(card_bg))?;
        conn.create_gc(accent, buffer, &CreateGCAux::new().foreground(blue))?;
        conn.create_gc(outline, buffer, &CreateGCAux::new().foreground(muted))?;
        conn.open_font(font, b"fixed")?;
        conn.create_gc(
            text,
            buffer,
            &CreateGCAux::new()
                .foreground(white)
                .background(background)
                .font(font),
        )?;
        conn.create_gc(
            card_text,
            buffer,
            &CreateGCAux::new()
                .foreground(white)
                .background(card_bg)
                .font(font),
        )?;
        conn.close_font(font)?;
        Ok(Self {
            window,
            buffer,
            fill,
            card,
            accent,
            outline,
            text,
            card_text,
            width,
        })
    }

    fn strip(
        &self,
        conn: &RustConnection,
        screen: (u16, u16),
        clients: &[Client],
        delta: i32,
    ) -> Result<()> {
        let width = i32::from(self.width);
        let center = width / 2;
        let selected = selected_step(delta as f32, clients.len());
        let end = clients.len() as i32 - 1;
        let offset = delta.clamp(-end * CARD_STEP, end * CARD_STEP);
        self.fill(
            conn,
            self.buffer,
            self.fill,
            rect(0, 0, width, STRIP_HEIGHT.into()),
        )?;
        conn.image_text8(
            self.buffer,
            self.text,
            14,
            19,
            b"Switch windows   -   Release to select",
        )?;
        // Draw only the visible slots. Both directions cycle the same stack.
        let around = -offset / CARD_STEP;
        for step in (around - 3).max(-end)..=(around + 3).min(end) {
            let x = center + step * CARD_STEP + offset - 72;
            let client = &clients[step.rem_euclid(clients.len() as i32) as usize];
            self.fill(conn, self.buffer, self.card, rect(x, 30, 144, 44))?;
            if step == selected {
                self.fill(conn, self.buffer, self.accent, rect(x, 71, 144, 3))?;
            }
            conn.image_text8(
                self.buffer,
                self.card_text,
                (x + 10) as i16,
                56,
                &client.title,
            )?;
        }
        self.fill(conn, self.buffer, self.accent, rect(center - 2, 81, 4, 7))?;
        self.banner(conn, screen, STRIP_HEIGHT)
    }

    fn shrink(&self, conn: &RustConnection, bounds: Rectangle, delta: f32) -> Result<()> {
        let progress = (delta / 176.0).clamp(0.0, 1.0);
        let scale = 1.0 - progress * 0.62;
        let w = (f32::from(bounds.width) * scale).round().max(16.0) as i32;
        let h = (f32::from(bounds.height) * scale).round().max(16.0) as i32;
        let x = i32::from(bounds.x) + (i32::from(bounds.width) - w) / 2;
        let y = i32::from(bounds.y)
            + (i32::from(bounds.height) - h) / 2
            + (delta.min(176.0) / 2.0) as i32;
        self.place(
            conn,
            x,
            y,
            w,
            h,
            &[
                rect(0, 0, w, 4),
                rect(0, h - 4, w, 4),
                rect(0, 4, 4, h - 8),
                rect(w - 4, 4, 4, h - 8),
            ],
        )?;
        let border = if delta >= MINIMIZE_COMMIT_PX {
            self.accent
        } else {
            self.outline
        };
        self.fill(conn, self.window, border, rect(0, 0, w, h))
    }

    fn volume(&self, conn: &RustConnection, screen: (u16, u16), level: Level) -> Result<()> {
        let text = if level.muted {
            format!("Volume {}%  (muted)", level.percent)
        } else {
            format!("Volume {}%", level.percent)
        };
        self.meter(conn, screen, &text, level.percent, level.muted)
    }

    fn meter(
        &self,
        conn: &RustConnection,
        screen: (u16, u16),
        text: &str,
        percent: u32,
        muted: bool,
    ) -> Result<()> {
        const HEIGHT: u16 = 58;
        let width = i32::from(self.width);
        let track_width = (width - 32).max(1);
        self.fill(
            conn,
            self.buffer,
            self.fill,
            rect(0, 0, width, HEIGHT.into()),
        )?;
        self.fill(conn, self.buffer, self.card, rect(16, 36, track_width, 8))?;
        let progress = track_width * percent.min(100) as i32 / 100;
        if progress > 0 {
            let color = if muted { self.outline } else { self.accent };
            self.fill(conn, self.buffer, color, rect(16, 36, progress, 8))?;
        }
        conn.image_text8(self.buffer, self.text, 16, 24, text.as_bytes())?;
        self.banner(conn, screen, HEIGHT)
    }

    fn hint(&self, conn: &RustConnection, screen: (u16, u16), message: &str) -> Result<()> {
        let width = i32::from(self.width);
        self.fill(conn, self.buffer, self.fill, rect(0, 0, width, 40))?;
        self.fill(conn, self.buffer, self.accent, rect(0, 0, 4, 40))?;
        conn.image_text8(self.buffer, self.text, 16, 25, message.as_bytes())?;
        self.banner(conn, screen, 40)
    }

    pub(super) fn feedback(
        &self,
        conn: &RustConnection,
        screen: (u16, u16),
        feedback: Option<Feedback>,
    ) -> Result<()> {
        let (label, progress) = match feedback {
            Some(Feedback::Hold(HoldFeedback::Pause(n))) => ("Hold fist to pause", Some(n)),
            Some(Feedback::Hold(HoldFeedback::Resume(n))) => ("Hold fist to resume", Some(n)),
            Some(Feedback::Hold(HoldFeedback::Scroll(n))) => ("Hold pinch to scroll", Some(n)),
            Some(Feedback::Tracking(state)) => (
                match state {
                    TrackingState::Ready => "Hand tracking ready",
                    TrackingState::NoHand => "Hand not in view",
                    TrackingState::TrackerLost => "Waiting for hand tracker",
                    TrackingState::Paused => "Hand tracking paused",
                },
                None,
            ),
            None => {
                conn.unmap_window(self.window)?;
                conn.flush()?;
                return Ok(());
            }
        };
        let width = i32::from(self.width);
        let height = if progress.is_some() { 52 } else { 40 };
        self.fill(conn, self.buffer, self.fill, rect(0, 0, width, height))?;
        self.fill(conn, self.buffer, self.accent, rect(0, 0, 4, height))?;
        conn.image_text8(self.buffer, self.text, 16, 25, label.as_bytes())?;
        if let Some(percent) = progress {
            let track = (width - 32).max(1);
            self.fill(conn, self.buffer, self.card, rect(16, 35, track, 6))?;
            let filled = track * i32::from(percent) / 100;
            if filled > 0 {
                self.fill(conn, self.buffer, self.accent, rect(16, 35, filled, 6))?;
            }
        }
        let x = i32::from(screen.0.saturating_sub(self.width) / 2);
        let y = i32::from(screen.1.saturating_sub(height as u16).min(56));
        self.place(conn, x, y, width, height, &[rect(0, 0, width, height)])?;
        conn.copy_area(self.buffer, self.window, self.fill, 0, 0, 0, 0, self.width, height as u16)?;
        conn.flush()?;
        Ok(())
    }

    fn banner(&self, conn: &RustConnection, screen: (u16, u16), height: u16) -> Result<()> {
        let x = i32::from(screen.0.saturating_sub(self.width) / 2);
        let y = i32::from(screen.1.saturating_sub(height + 64));
        let (w, h) = (i32::from(self.width), i32::from(height));
        self.place(conn, x, y, w, h, &[rect(0, 0, w, h)])?;
        conn.copy_area(
            self.buffer,
            self.window,
            self.fill,
            0,
            0,
            0,
            0,
            self.width,
            height,
        )?;
        Ok(())
    }

    fn place(
        &self,
        conn: &RustConnection,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        shape: &[Rectangle],
    ) -> Result<()> {
        conn.configure_window(
            self.window,
            &ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .width(w as u32)
                .height(h as u32)
                .stack_mode(StackMode::ABOVE),
        )?;
        conn.shape_rectangles(
            SO::SET,
            SK::BOUNDING,
            ClipOrdering::UNSORTED,
            self.window,
            0,
            0,
            shape,
        )?;
        conn.map_window(self.window)?;
        Ok(())
    }

    fn fill(
        &self,
        conn: &RustConnection,
        surface: u32,
        gc: Gcontext,
        rect: Rectangle,
    ) -> Result<()> {
        conn.poly_fill_rectangle(surface, gc, &[rect])?;
        Ok(())
    }
}

fn rect(x: i32, y: i32, width: i32, height: i32) -> Rectangle {
    Rectangle {
        x: x as i16,
        y: y as i16,
        width: width as u16,
        height: height as u16,
    }
}
