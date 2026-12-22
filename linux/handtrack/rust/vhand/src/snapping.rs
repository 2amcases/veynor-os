//! Opt-in title-bar drags with a release-only tile target on the XFCE work area.
use super::{rect, send, Result, Undo, WindowGestures};
use x11rb::connection::Connection;

use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;

const EDGE_ENTER_PX: i32 = 24;
const EDGE_EXIT_PX: i32 = 40;
const REQUEST_SOURCE: u32 = 2 << 12;
const STATIC_GRAVITY: u32 = 10;
const POSITION_FLAGS: u32 = (1 << 8) | (1 << 9);
const SIZE_FLAGS: u32 = (1 << 10) | (1 << 11);

#[derive(Clone, Copy, PartialEq, Eq)]
struct Bounds {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TileEdge {
    Left,
    Right,
    Top,
}

impl TileEdge {
    fn near(self, (x, y): (i32, i32), width: i32, band: i32) -> bool {
        match self {
            Self::Left => x < band,
            Self::Right => x >= width - band,
            Self::Top => y < band,
        }
    }

    fn bounds(self, area: Bounds) -> Bounds {
        let half = area.w / 2;
        match self {
            Self::Left => Bounds { w: half, ..area },
            Self::Right => Bounds { x: area.x + half, w: area.w - half, ..area },
            Self::Top => area,
        }
    }
}

pub(super) struct SnapDrag {
    window: Window,
    desktop: u32,
    origin: (i32, i32),
    client_origin: (i32, i32),
    client_size: (u32, u32),
    frame: [i32; 4],
    work_area: Bounds,
    target: Option<TileEdge>,
}

impl WindowGestures {
    pub fn begin_snap_drag(
        &mut self,
        conn: &RustConnection,
        (x, y): (i32, i32),
        aim_overlay: Option<Window>,
    ) -> Result<bool> {
        let (desktop, window, stack) = self.context(conn)?;
        let Some(desktop) = desktop else {
            return Ok(false);
        };
        if !stack.contains(&window) || !self.eligible(conn, window, desktop, false) {
            return Ok(false);
        }
        let atoms = &self.atoms;
        let supported = conn.get_property(
            false,
            self.root,
            atoms._NET_SUPPORTED,
            AtomEnum::ATOM,
            0,
            512,
        )?;
        let allowed = conn.get_property(
            false,
            window,
            atoms._NET_WM_ALLOWED_ACTIONS,
            AtomEnum::ATOM,
            0,
            64,
        )?;
        let state = conn.get_property(false, window, atoms._NET_WM_STATE, AtomEnum::ATOM, 0, 64)?;
        let frame = conn.get_property(
            false,
            window,
            atoms._NET_FRAME_EXTENTS,
            AtomEnum::CARDINAL,
            0,
            4,
        )?;
        let client = conn.translate_coordinates(window, self.root, 0, 0)?;
        let geometry = conn.get_geometry(window)?;
        let tree = conn.query_tree(window)?;
        let hit = conn.translate_coordinates(self.root, self.root, x as i16, y as i16)?;
        if !supported
            .reply()?
            .value32()
            .is_some_and(|mut a| a.any(|v| v == atoms._NET_MOVERESIZE_WINDOW))
        {
            return Ok(false);
        }
        let actions: Vec<_> = allowed.reply()?.value32().into_iter().flatten().collect();
        if !actions.contains(&atoms._NET_WM_ACTION_MOVE)
            || !actions.contains(&atoms._NET_WM_ACTION_RESIZE)
        {
            return Ok(false);
        }
        if state.reply()?.value32().is_some_and(|mut a| {
            a.any(|v| {
                [
                    atoms._NET_WM_STATE_MAXIMIZED_HORZ,
                    atoms._NET_WM_STATE_MAXIMIZED_VERT,
                    atoms._NET_WM_STATE_FULLSCREEN,
                ]
                .contains(&v)
            })
        }) {
            return Ok(false);
        }
        let frame: Vec<_> = frame
            .reply()?
            .value32()
            .into_iter()
            .flatten()
            .map(|n| n as i32)
            .collect();
        let Ok(frame) = <[i32; 4]>::try_from(frame) else {
            return Ok(false);
        };
        let [left, right, top, _] = frame;
        let client = client.reply()?;
        let geometry = geometry.reply()?;
        let parent = tree.reply()?.parent;
        let hit = hit.reply()?.child;
        let cx = i32::from(client.dst_x);
        let cy = i32::from(client.dst_y);
        let frame_left = cx - left;
        let frame_right = cx + i32::from(geometry.width) + right;
        // Use the visible part of the active title bar, leaving window controls to XFCE.
        if top < 10
            || frame.iter().any(|edge| !(0..=128).contains(edge))
            || (hit != parent && hit != window && aim_overlay != Some(hit))
            || y < cy - top
            || y >= cy
            || x < frame_left + top
            || x >= frame_right - 4 * top
        {
            return Ok(false);
        }
        let Some(work_area) = self.snap_work_area(conn, desktop)? else {
            return Ok(false);
        };
        self.hide(conn)?;
        self.snapping = Some(SnapDrag {
            window,
            desktop,
            origin: (x, y),
            client_origin: (cx, cy),
            client_size: (u32::from(geometry.width), u32::from(geometry.height)),
            frame,
            work_area,
            target: None,
        });
        Ok(true)
    }

    pub fn move_snap_drag(&mut self, conn: &RustConnection, (x, y): (i32, i32)) -> Result<()> {
        let Some(drag) = self.snapping.as_mut() else {
            return Ok(());
        };
        let cx = drag.client_origin.0 + x - drag.origin.0;
        let cy = drag.client_origin.1 + y - drag.origin.1;
        send(
            conn,
            self.root,
            drag.window,
            self.atoms._NET_MOVERESIZE_WINDOW,
            [
                REQUEST_SOURCE | STATIC_GRAVITY | POSITION_FLAGS,
                cx as u32,
                cy as u32,
                0,
                0,
            ],
        )?;
        let width = i32::from(self.screen.0);
        // A larger exit band keeps normal hand jitter from flickering the outline.
        let point = (x, y);
        let target = drag.target.filter(|edge| edge.near(point, width, EDGE_EXIT_PX)).or_else(|| {
            [TileEdge::Left, TileEdge::Right, TileEdge::Top].into_iter()
                .find(|edge| edge.near(point, width, EDGE_ENTER_PX))
        });
        if drag.target != target {
            drag.target = target;
            let area = drag.work_area;
            if let Some(edge) = target {
                self.draw_tile(conn, edge.bounds(area))?;
            } else {
                self.hide(conn)?;
            }
        }
        Ok(())
    }

    pub fn snap_context_changed(&mut self, conn: &RustConnection, property: Atom) -> Result<()> {
        let Some(drag) = &self.snapping else { return Ok(()) };
        if ![self.atoms._NET_ACTIVE_WINDOW, self.atoms._NET_CURRENT_DESKTOP,
            self.atoms._NET_CLIENT_LIST_STACKING, self.atoms._NET_WORKAREA].contains(&property) {
            return Ok(());
        }
        if !self.snap_context_matches(conn, drag).unwrap_or(false) {
            self.snapping = None;
            self.hide(conn)?;
            conn.flush()?;
        }
        Ok(())
    }

    fn snap_context_matches(&self, conn: &RustConnection, drag: &SnapDrag) -> Result<bool> {
        let (desktop, window, stack) = self.context(conn)?;
        Ok(desktop == Some(drag.desktop) && window == drag.window && stack.contains(&window)
            && self.snap_work_area(conn, drag.desktop)? == Some(drag.work_area))
    }

    pub fn finish_snap_drag(&mut self, conn: &RustConnection, release: (i32, i32)) -> Result<bool> {
        let Some(drag) = self.snapping.take() else {
            return Ok(false);
        };
        self.hide(conn)?;
        if let Some(edge) = drag.target.filter(|edge| {
            edge.near(release, i32::from(self.screen.0), EDGE_EXIT_PX)
        }) {
            if self.snap_context_matches(conn, &drag)? {
                let tile = edge.bounds(drag.work_area);
                let [left, right, top, bottom] = drag.frame;
                let w = tile.w - left - right;
                let h = tile.h - top - bottom;
                if w > 0 && h > 0 {
                    send(
                        conn,
                        self.root,
                        drag.window,
                        self.atoms._NET_MOVERESIZE_WINDOW,
                        [
                            REQUEST_SOURCE | STATIC_GRAVITY | POSITION_FLAGS | SIZE_FLAGS,
                            (tile.x + left) as u32,
                            (tile.y + top) as u32,
                            w as u32,
                            h as u32,
                        ],
                    )?;
                    let (x, y) = drag.client_origin;
                    let (w, h) = drag.client_size;
                    self.remember(Undo::Geometry { window: drag.window, x, y, w, h });
                }
            }
        }
        conn.flush()?;
        Ok(true)
    }

    /// Put a window's client area back at a saved position and size.
    pub(super) fn restore_geometry(&self, conn: &RustConnection, window: Window, (x, y, w, h): (i32, i32, u32, u32)) -> Result<()> {
        send(
            conn,
            self.root,
            window,
            self.atoms._NET_MOVERESIZE_WINDOW,
            [REQUEST_SOURCE | STATIC_GRAVITY | POSITION_FLAGS | SIZE_FLAGS, x as u32, y as u32, w, h],
        )
    }

    fn snap_work_area(&self, conn: &RustConnection, desktop: u32) -> Result<Option<Bounds>> {
        let Some(offset) = desktop.checked_mul(4) else {
            return Ok(None);
        };
        let area = conn
            .get_property(
                false,
                self.root,
                self.atoms._NET_WORKAREA,
                AtomEnum::CARDINAL,
                offset,
                4,
            )?
            .reply()?;
        let area: Vec<_> = area
            .value32()
            .into_iter()
            .flatten()
            .map(|n| n as i32)
            .collect();
        let [x, y, w, h] = area.as_slice() else {
            return Ok(None);
        };
        if *x < 0
            || *y < 0
            || *w < 160
            || *h < 120
            || x.saturating_add(*w) > i32::from(self.screen.0)
            || y.saturating_add(*h) > i32::from(self.screen.1)
        {
            return Ok(None);
        }
        Ok(Some(Bounds {
            x: *x,
            y: *y,
            w: *w,
            h: *h,
        }))
    }

    fn draw_tile(&self, conn: &RustConnection, Bounds { x, y, w, h }: Bounds) -> Result<()> {
        let bars = [
            rect(0, 0, w, 5),
            rect(0, h - 5, w, 5),
            rect(0, 5, 5, h - 10),
            rect(w - 5, 5, 5, h - 10),
        ];
        self.hud.place(conn, x, y, w, h, &bars)?;
        self.hud
            .fill(conn, self.hud.window, self.hud.accent, rect(0, 0, w, h))
    }
}
