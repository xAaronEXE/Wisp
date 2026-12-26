//! The standalone desktop layer: a full-screen window behind normal programs that paints the
//! wallpaper and the user's desktop items. Double click opens an item. Right click opens a small
//! menu with Open, Rename and Delete. Rename uses a small in-window text box. Delete asks for
//! confirmation and then moves the item to the Recycle Bin.
//!
//! It exists only in standalone shell sessions. In compatible and preview modes there is no
//! desktop window: Explorer owns the desktop.
//!
//! Limits are documented in `docs/STANDALONE.md`: no drag and drop, no multi-select, no new item
//! creation, no cut/copy/paste, no shortcut editing and no undo inside the layer.
use crate::win;
use smooth_compose::{Align, Bitmap, Gfx, Layer, Painter, TextStyle};
use smooth_core::color::{rgb, Color};
use smooth_core::standalone::{check_delete, clean_name, rename_item, scan_desktop, DesktopItem};
use smooth_core::{rect, Rect};
use smooth_platform::files;
use smooth_platform::util::{self, Monitor};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Once;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

const CLASS: PCWSTR = w!("WispDesktopShellDesktop");
const CELL_W: f32 = 92.0;
const CELL_H: f32 = 96.0;
const ORIGIN_X: f32 = 18.0;
const ORIGIN_Y: f32 = 18.0;
/// Room left free above the bar for the icon grid.
const BOTTOM: f32 = 96.0;

const MENU_W: f32 = 176.0;
const MENU_ROW: f32 = 36.0;
const MENU_PAD: f32 = 6.0;
const MENU_ITEMS: [&str; 3] = ["Open", "Rename", "Delete"];
const CONFIRM_W: f32 = 380.0;
const CONFIRM_H: f32 = 164.0;

thread_local! {
    static VIEW: RefCell<Option<Rc<RefCell<View>>>> = const { RefCell::new(None) };
}

#[derive(Clone)]
struct RenameEdit {
    item: usize,
    text: String,
    error: Option<String>,
}

#[derive(Clone, Default)]
struct UiState {
    /// Item index and the click point in DIPs.
    menu: Option<(usize, f32, f32)>,
    confirm: Option<usize>,
    rename: Option<RenameEdit>,
    notice: Option<String>,
}

struct View {
    layer: Layer,
    scale: f32,
    w: f32,
    h: f32,
    dark: bool,
    accent: Color,
    wall: Option<Rc<Bitmap>>,
    items: Vec<DesktopItem>,
    /// Grid cells in DIPs; one per item.
    cells: Vec<Rect>,
    last_click: (i64, Option<usize>),
    ui: UiState,
}

fn desktop_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(p) = std::env::var_os("USERPROFILE") {
        dirs.push(PathBuf::from(p).join("Desktop"));
    }
    if let Some(p) = std::env::var_os("PUBLIC") {
        dirs.push(PathBuf::from(p).join(r"Desktop"));
    }
    dirs
}

fn glyph_for(item: &DesktopItem) -> char {
    let lower = item.name.to_ascii_lowercase();
    if item.folder {
        '\u{E8B7}' // folder
    } else if lower.ends_with(".lnk") || lower.ends_with(".url") || lower.ends_with(".exe") {
        '\u{E71B}' // link
    } else {
        '\u{E8A5}' // file
    }
}

fn rows_for(h: f32) -> usize {
    (((h - ORIGIN_Y - BOTTOM) / CELL_H).floor() as usize).max(1)
}

fn cell_rect(i: usize, rows: usize) -> Rect {
    let col = (i / rows) as f32;
    let row = (i % rows) as f32;
    rect(ORIGIN_X + col * CELL_W, ORIGIN_Y + row * CELL_H, CELL_W, CELL_H)
}

fn menu_rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    let mw = MENU_W;
    let mh = MENU_PAD * 2.0 + MENU_ROW * MENU_ITEMS.len() as f32;
    let mx = x.clamp(8.0, (w - mw - 8.0).max(8.0));
    let my = y.clamp(8.0, (h - mh - 8.0).max(8.0));
    rect(mx, my, mw, mh)
}

fn menu_row(m: Rect, idx: usize) -> Rect {
    rect(m.x + MENU_PAD, m.y + MENU_PAD + idx as f32 * MENU_ROW, m.w - 2.0 * MENU_PAD, MENU_ROW)
}

fn confirm_rect(w: f32, h: f32) -> Rect {
    rect((w - CONFIRM_W) / 2.0, (h - CONFIRM_H) / 2.0, CONFIRM_W, CONFIRM_H)
}

/// `(Cancel, Delete)` buttons in DIPs.
fn confirm_buttons(m: Rect) -> (Rect, Rect) {
    let y = m.y + m.h - 48.0;
    (rect(m.x + m.w - 224.0, y, 100.0, 34.0), rect(m.x + m.w - 112.0, y, 100.0, 34.0))
}

fn rename_rect(cell: Rect) -> Rect {
    let w = (cell.w + 48.0).max(190.0);
    rect((cell.x - 14.0).max(4.0), cell.y + 58.0, w, 30.0)
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

/// One scale value for painting and pointer input. A bad DPI falls back to 1.0.
fn clean_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale.clamp(0.5, 8.0)
    } else {
        1.0
    }
}

/// Convert a window client pixel coordinate (what mouse messages carry) to DIPs (what paint
/// and hit tests use).
fn to_dip(px: f32, py: f32, scale: f32) -> (f32, f32) {
    let s = clean_scale(scale);
    (px / s, py / s)
}

/// Grid cells in DIPs for a client area measured in physical pixels.
fn desktop_layout(client_w: i32, client_h: i32, scale: f32, count: usize) -> (f32, f32, Vec<Rect>) {
    let s = clean_scale(scale);
    let w = client_w.max(1) as f32 / s;
    let h = client_h.max(1) as f32 / s;
    (w, h, grid_cells(h, count))
}

/// The same cells paint uses, in the same order.
fn grid_cells(h: f32, count: usize) -> Vec<Rect> {
    let rows = rows_for(h);
    (0..count).map(|i| cell_rect(i, rows)).collect()
}

/// Which cell is under a client pixel point.
fn hit_test(cells: &[Rect], px: f32, py: f32, scale: f32) -> Option<usize> {
    let (x, y) = to_dip(px, py, scale);
    cells.iter().position(|c| c.contains(x, y))
}

/// Close a window unless creation finished and took ownership of it.
struct WindowGuard(Option<HWND>);

impl Drop for WindowGuard {
    fn drop(&mut self) {
        if let Some(h) = self.0.take() {
            win::destroy(util::id(h));
        }
    }
}

/// Clear the active view only when it is still this view. Recreating the desktop drops the
/// old window after the new view is installed; the old drop must not remove the new view.
fn clear_active<T>(slot: &mut Option<Rc<RefCell<T>>>, current: &Rc<RefCell<T>>) {
    if slot.as_ref().is_some_and(|v| Rc::ptr_eq(v, current)) {
        *slot = None;
    }
}

/// Paint the desktop into any painter: wallpaper or accent gradient, then the icon grid.
/// Used by `--render desktop`; the live window adds its menu and dialogs on top.
pub fn paint_desktop(p: &mut Painter, st: &crate::state::State, items: &[DesktopItem], wall: Option<&Bitmap>) {
    paint_inner(p, st.look.dark, st.pal.accent, items, wall, None);
}

fn paint_inner(p: &mut Painter, dark: bool, accent: Color, items: &[DesktopItem], wall: Option<&Bitmap>, ui: Option<&UiState>) {
    let a = p.area();
    let (w, h) = (a.w, a.h);
    match wall {
        Some(b) => {
            p.fill(a, 0.0, if dark { rgb(0x10131a) } else { rgb(0xe8ecf3) });
            p.image_fit(b, a, 1.0);
        }
        None => {
            let (top, bottom) = if dark { (rgb(0x18243a), rgb(0x0c1424)) } else { (rgb(0xc8d8ee), rgb(0x8fb0d6)) };
            p.fill_gradient(a, 0.0, &[(0.0, top), (1.0, bottom)], true);
            // A soft teal glow in the corner where the pill usually sits.
            p.circle(w * 0.82, h * 0.86, 260.0, accent.alpha(0.10));
        }
    }
    let cells = grid_cells(h, items.len());
    let label_col = if dark { Color::WHITE.alpha(0.94) } else { rgb(0x14213a) };
    for (i, item) in items.iter().enumerate() {
        let cell = cells[i];
        let tile = rect(cell.x + 20.0, cell.y + 6.0, 52.0, 52.0);
        p.fill(tile, 14.0, if dark { Color::WHITE.alpha(0.10) } else { Color::BLACK.alpha(0.08) });
        p.icon(glyph_for(item), rect(tile.x, tile.y, tile.w, tile.h), 26.0, if dark { Color::WHITE.alpha(0.92) } else { rgb(0x1b2a44) });
        let label = rect(cell.x + 2.0, cell.y + 62.0, CELL_W - 4.0, 32.0);
        p.text(&item.name, label, TextStyle { size: 12.0, weight: 500, align: Align::Center, color: label_col, wrap: true });
    }
    if items.is_empty() {
        let box_ = rect(ORIGIN_X, ORIGIN_Y, 320.0, 32.0);
        let col_text = if dark { Color::WHITE.alpha(0.65) } else { rgb(0x263959) };
        p.text("Your Desktop folder is empty", box_, TextStyle { size: 13.0, weight: 500, align: Align::Left, color: col_text, wrap: false });
    }
    let Some(ui) = ui else { return };
    let card = if dark { rgb(0x1c2638) } else { rgb(0xf7f9fc) };
    let text_col = if dark { Color::WHITE.alpha(0.94) } else { rgb(0x14213a) };
    let sub_col = if dark { Color::WHITE.alpha(0.62) } else { rgb(0x51617d) };
    let border = if dark { Color::WHITE.alpha(0.14) } else { Color::BLACK.alpha(0.10) };

    // Rename box replaces the label of the edited item.
    if let Some(edit) = &ui.rename {
        if let Some(cell) = cells.get(edit.item).copied() {
            let box_ = rename_rect(cell);
            p.fill(rect(box_.x - 1.0, box_.y - 1.0, box_.w + 2.0, box_.h + 2.0), 7.0, accent);
            p.fill(box_, 6.0, if dark { rgb(0x0e1726) } else { Color::WHITE });
            let text = format!("{}|", shorten(&edit.text, 34));
            p.text(&text, rect(box_.x + 8.0, box_.y + 6.0, box_.w - 16.0, 18.0), TextStyle { size: 12.0, weight: 500, align: Align::Left, color: text_col, wrap: false });
            if let Some(err) = &edit.error {
                let er = rect(box_.x, box_.y + box_.h + 4.0, (box_.w * 2.0).max(260.0), 30.0);
                p.fill(er, 6.0, rgb(0xb3261e).alpha(0.92));
                p.text(err, rect(er.x + 8.0, er.y + 6.0, er.w - 16.0, 18.0), TextStyle { size: 11.0, weight: 500, align: Align::Left, color: Color::WHITE, wrap: false });
            }
        }
    }

    // Right-click menu.
    if let Some((item, mx, my)) = ui.menu {
        if items.get(item).is_some() {
            let m = menu_rect(mx, my, w, h);
            p.fill(rect(m.x + 2.0, m.y + 3.0, m.w, m.h), 11.0, Color::BLACK.alpha(0.28));
            p.fill(rect(m.x - 1.0, m.y - 1.0, m.w + 2.0, m.h + 2.0), 11.0, border);
            p.fill(m, 10.0, card);
            for (idx, label) in MENU_ITEMS.iter().enumerate() {
                let r = menu_row(m, idx);
                let col = if idx == 2 { rgb(0xe5484d) } else { text_col };
                let icon = match idx {
                    0 => '\u{E8A7}', // open
                    1 => '\u{E70F}', // rename
                    _ => '\u{E74D}', // delete
                };
                p.icon(icon, rect(r.x + 8.0, r.y + 7.0, 20.0, 20.0), 15.0, col);
                p.text(label, rect(r.x + 36.0, r.y + 8.0, r.w - 44.0, 20.0), TextStyle { size: 13.0, weight: 500, align: Align::Left, color: col, wrap: false });
            }
        }
    }

    // Delete confirmation dialog.
    if let Some(item) = ui.confirm {
        if let Some(it) = items.get(item) {
            p.fill(a, 0.0, Color::BLACK.alpha(0.38));
            let m = confirm_rect(w, h);
            p.fill(rect(m.x + 2.0, m.y + 4.0, m.w, m.h), 14.0, Color::BLACK.alpha(0.32));
            p.fill(rect(m.x - 1.0, m.y - 1.0, m.w + 2.0, m.h + 2.0), 14.0, border);
            p.fill(m, 13.0, card);
            p.text("Delete this item?", rect(m.x + 22.0, m.y + 20.0, m.w - 44.0, 22.0), TextStyle { size: 16.0, weight: 600, align: Align::Left, color: text_col, wrap: false });
            let msg = format!("Move \"{}\" to the Recycle Bin?", shorten(&it.name, 38));
            p.text(&msg, rect(m.x + 22.0, m.y + 54.0, m.w - 44.0, 38.0), TextStyle { size: 13.0, weight: 400, align: Align::Left, color: sub_col, wrap: true });
            let (cancel, del) = confirm_buttons(m);
            p.fill(cancel, 7.0, if dark { Color::WHITE.alpha(0.10) } else { Color::BLACK.alpha(0.06) });
            p.text("Cancel", rect(cancel.x, cancel.y + 8.0, cancel.w, 18.0), TextStyle { size: 13.0, weight: 500, align: Align::Center, color: text_col, wrap: false });
            p.fill(del, 7.0, rgb(0xd33b3b));
            p.text("Delete", rect(del.x, del.y + 8.0, del.w, 18.0), TextStyle { size: 13.0, weight: 600, align: Align::Center, color: Color::WHITE, wrap: false });
        }
    }

    if let Some(notice) = &ui.notice {
        let nw = (notice.chars().count() as f32 * 7.0 + 36.0).clamp(220.0, 560.0);
        let r = rect((w - nw) / 2.0, h - BOTTOM + 14.0, nw, 34.0);
        p.fill(r, 17.0, rgb(0x2a1c20).alpha(0.94));
        p.text(&shorten(notice, 72), rect(r.x + 14.0, r.y + 8.0, r.w - 28.0, 18.0), TextStyle { size: 12.0, weight: 500, align: Align::Center, color: rgb(0xffd7d7), wrap: false });
    }
}

impl View {
    fn hit(&self, x_px: f32, y_px: f32) -> Option<usize> {
        hit_test(&self.cells, x_px, y_px, self.scale)
    }

    fn grid(&self) -> Vec<Rect> {
        grid_cells(self.h, self.items.len())
    }

    fn paint(&mut self) -> Result<()> {
        let (w, h, k, dark, accent) = (self.w, self.h, self.scale, self.dark, self.accent);
        let items = self.items.clone();
        let wall = self.wall.clone();
        let ui = self.ui.clone();
        self.layer.paint(w, h, k, |p| paint_inner(p, dark, accent, &items, wall.as_deref(), Some(&ui)))?;
        Ok(())
    }

    /// Pick up changes made by other programs (for example a new file saved to the Desktop).
    /// Returns true when the item list changed and needs a repaint.
    fn refresh(&mut self) -> bool {
        let items = scan_desktop(&desktop_dirs());
        if items == self.items {
            return false;
        }
        self.items = items;
        self.cells = self.grid();
        true
    }

    fn rescan(&mut self) {
        let _ = self.refresh();
        self.ui.menu = None;
        self.ui.confirm = None;
        self.ui.rename = None;
    }

    fn open(&mut self, i: usize) {
        if let Some(it) = self.items.get(i) {
            let _ = util::open(&it.path);
        }
    }

    fn begin_rename(&mut self, i: usize) {
        if let Some(it) = self.items.get(i) {
            self.ui.rename = Some(RenameEdit { item: i, text: it.name.clone(), error: None });
            self.ui.menu = None;
            self.ui.confirm = None;
            self.ui.notice = None;
        }
    }

    fn cancel_rename(&mut self) {
        if let Some(edit) = self.ui.rename.take() {
            if let Some(err) = edit.error {
                self.ui.notice = Some(err);
            }
        }
    }

    fn commit_rename(&mut self) {
        let Some(edit) = self.ui.rename.clone() else { return };
        let Some(it) = self.items.get(edit.item) else {
            self.ui.rename = None;
            return;
        };
        let roots = desktop_dirs();
        match rename_item(Path::new(&it.path), &edit.text, &roots) {
            Ok(_) => {
                self.ui.notice = None;
                self.rescan();
            }
            Err(e) => {
                if let Some(r) = self.ui.rename.as_mut() {
                    r.error = Some(e.text().to_string());
                }
            }
        }
    }

    fn delete_now(&mut self, i: usize) {
        self.ui.confirm = None;
        let Some(it) = self.items.get(i).cloned() else { return };
        let roots = desktop_dirs();
        if let Err(e) = check_delete(Path::new(&it.path), &roots) {
            self.ui.notice = Some(e.text().to_string());
        } else if let Err(e) = files::trash(Path::new(&it.path)) {
            self.ui.notice = Some(e);
        } else {
            self.ui.notice = None;
        }
        self.rescan();
    }

    fn key_rename(&mut self, ch: Option<u32>, key: u32) {
        let Some(edit) = self.ui.rename.as_mut() else { return };
        if key == VK_ESCAPE.0 as u32 {
            self.cancel_rename();
        } else if key == VK_RETURN.0 as u32 {
            self.commit_rename();
        } else if let Some(c) = ch {
            if c == 0x08 {
                edit.text.pop();
                edit.error = None;
            } else if c == 0x1b {
                self.cancel_rename();
            } else if c == 0x0d {
                self.commit_rename();
            } else if c >= 0x20 && c != 0x7f {
                if let Some(ch) = char::from_u32(c) {
                    if edit.text.chars().count() < 200 {
                        edit.text.push(ch);
                    }
                    edit.error = None;
                    if clean_name(&edit.text).is_err() && !edit.text.is_empty() {
                        // Keep typing; the rule is checked on Enter.
                    }
                }
            }
        }
    }
}

fn get_view() -> Option<Rc<RefCell<View>>> {
    VIEW.with(|v| v.borrow().clone())
}

/// Activation on click must not lift the desktop window above normal programs. The window
/// keeps keyboard focus (needed by the rename box) while it stays at the bottom of the z-order.
unsafe fn pin_bottom(h: HWND) {
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        // Client coordinates are non-negative and fit in 16 bits each.
        let xy = || {
            let px = (l.0 & 0xffff) as u16 as f32;
            let py = ((l.0 >> 16) & 0xffff) as u16 as f32;
            (px, py)
        };
        match m {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                if let Some(v) = get_view() {
                    let mut v = v.borrow_mut();
                    let (px, py) = xy();
                    let (x, y) = to_dip(px, py, v.scale);
                    // Rename box is open: a click outside cancels it.
                    if let Some(edit) = v.ui.rename.clone() {
                        let inside = v.cells.get(edit.item).map(|c| rename_rect(*c).contains(x, y)).unwrap_or(false);
                        if !inside {
                            v.cancel_rename();
                        }
                        let _ = v.paint();
                        pin_bottom(h);
                        return LRESULT(0);
                    }
                    // Confirmation dialog is modal.
                    if let Some(item) = v.ui.confirm {
                        let c = confirm_rect(v.w, v.h);
                        let (cancel, del) = confirm_buttons(c);
                        if del.contains(x, y) {
                            v.delete_now(item);
                            let _ = v.paint();
                        } else if cancel.contains(x, y) || !c.contains(x, y) {
                            v.ui.confirm = None;
                            let _ = v.paint();
                        }
                        pin_bottom(h);
                        return LRESULT(0);
                    }
                    // Context menu.
                    if let Some((item, mx, my)) = v.ui.menu {
                        let menu = menu_rect(mx, my, v.w, v.h);
                        if menu.contains(x, y) {
                            for idx in 0..MENU_ITEMS.len() {
                                if menu_row(menu, idx).contains(x, y) {
                                    match idx {
                                        0 => {
                                            v.ui.menu = None;
                                            v.open(item);
                                        }
                                        1 => v.begin_rename(item),
                                        _ => {
                                            v.ui.menu = None;
                                            v.ui.confirm = Some(item);
                                            v.ui.notice = None;
                                        }
                                    }
                                    break;
                                }
                            }
                        } else {
                            v.ui.menu = None;
                            v.ui.notice = None;
                        }
                        let _ = v.paint();
                        pin_bottom(h);
                        return LRESULT(0);
                    }
                    let refreshed = v.refresh();
                    let hit = v.hit(px, py);
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
                    if m == WM_LBUTTONDBLCLK {
                        if let Some(i) = hit {
                            v.open(i);
                        }
                        v.last_click = (0, None);
                    } else {
                        let prev = v.last_click;
                        v.last_click = (now, hit);
                        if prev.1 == hit && hit.is_some() && now - prev.0 <= 500 {
                            if let Some(i) = hit {
                                v.open(i);
                            }
                            v.last_click = (0, None);
                        }
                    }
                    if refreshed {
                        let _ = v.paint();
                    }
                }
                pin_bottom(h);
                return LRESULT(0);
            }
            WM_RBUTTONUP | WM_RBUTTONDOWN => {
                if m == WM_RBUTTONUP {
                    if let Some(v) = get_view() {
                        let mut v = v.borrow_mut();
                        let (px, py) = xy();
                        let (x, y) = to_dip(px, py, v.scale);
                        if v.ui.rename.is_some() || v.ui.confirm.is_some() {
                            pin_bottom(h);
                            return LRESULT(0);
                        }
                        let _ = v.refresh();
                        let hit = v.hit(px, py);
                        v.ui.notice = None;
                        v.ui.menu = hit.map(|i| (i, x, y));
                        let _ = v.paint();
                    }
                }
                pin_bottom(h);
                return LRESULT(0);
            }
            WM_CHAR => {
                if let Some(v) = get_view() {
                    let mut v = v.borrow_mut();
                    v.key_rename(Some(w.0 as u32), 0);
                    let _ = v.paint();
                }
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                if let Some(v) = get_view() {
                    let mut v = v.borrow_mut();
                    if v.ui.rename.is_some() {
                        v.key_rename(None, w.0 as u32);
                        let _ = v.paint();
                        return LRESULT(0);
                    }
                    if w.0 as u32 == VK_ESCAPE.0 as u32 {
                        if v.ui.menu.take().is_some() || v.ui.confirm.take().is_some() {
                            let _ = v.paint();
                        }
                        return LRESULT(0);
                    }
                }
                return DefWindowProcW(h, m, w, l);
            }
            // The app closes and recreates this window after the display change settles.
            // Do not let Windows resize the old window under the old click map. Ask the app
            // to rebuild: another window may not hear about this change.
            WM_DPICHANGED | WM_DISPLAYCHANGE => {
                crate::win::push(crate::win::Ev::Display);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            _ => {}
        }
        DefWindowProcW(h, m, w, l)
    }
}

fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(hi) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        let _ = RegisterClassW(&wc);
    });
}

/// The live desktop window. Dropping it closes and frees everything.
pub struct Desktop {
    pub hwnd: isize,
    _target: DesktopWindowTarget,
    view: Rc<RefCell<View>>,
}

impl Desktop {
    pub fn new(gfx: &Rc<Gfx>, st: &crate::state::State, m: &Monitor) -> Result<Desktop> {
        register();
        let items = scan_desktop(&desktop_dirs());
        let w_px = m.w.max(1);
        let h_px = m.h.max(1);
        let hwnd = unsafe {
            let hi = GetModuleHandleW(None)?;
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &HSTRING::from("Wisp Desktop"), WS_POPUP | WS_CLIPCHILDREN, m.x, m.y, w_px, h_px, None, None, Some(hi.into()), None)?;
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            h
        };
        // From here on every error closes the window; it is shown only after the first paint.
        let mut guard = WindowGuard(Some(hwnd));
        let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)? };
        let root = gfx.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let layer = gfx.layer()?;
        root.Children()?.InsertAtTop(&layer.visual)?;
        // The window's own DPI and client area are the reference for both paint and clicks.
        let dpi = unsafe { GetDpiForWindow(hwnd) } as f32;
        let scale = clean_scale(if dpi > 0.0 { dpi / 96.0 } else { m.scale });
        let mut rc = RECT::default();
        let (client_w, client_h) = match unsafe { GetClientRect(hwnd, &mut rc) } {
            Ok(()) if rc.right > rc.left && rc.bottom > rc.top => (rc.right - rc.left, rc.bottom - rc.top),
            _ => (w_px, h_px),
        };
        let (w, h, cells) = desktop_layout(client_w, client_h, scale, items.len());
        let v = Rc::new(RefCell::new(View { layer, scale, w, h, dark: st.look.dark, accent: st.pal.accent, wall: st.wallpaper.clone(), items, cells, last_click: (0, None), ui: UiState::default() }));
        v.borrow_mut().paint()?;
        VIEW.with(|slot| *slot.borrow_mut() = Some(v.clone()));
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        guard.0 = None;
        Ok(Desktop { hwnd: util::id(hwnd), _target: target, view: v })
    }

    /// A new wallpaper picture arrived from the background loader.
    pub fn set_wallpaper(&mut self, st: &crate::state::State, wall: Option<Rc<Bitmap>>) {
        let mut v = self.view.borrow_mut();
        v.dark = st.look.dark;
        v.accent = st.pal.accent;
        v.wall = wall;
        let _ = v.paint();
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        VIEW.with(|slot| clear_active(&mut slot.borrow_mut(), &self.view));
        win::destroy(self.hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scales() -> [f32; 7] {
        [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0]
    }

    #[test]
    fn bad_scale_falls_back_and_never_divides_by_zero() {
        assert_eq!(clean_scale(0.0), 1.0);
        assert_eq!(clean_scale(-2.0), 1.0);
        assert_eq!(clean_scale(f32::NAN), 1.0);
        assert_eq!(clean_scale(0.1), 0.5);
        assert_eq!(clean_scale(100.0), 8.0);
        let (w, h, cells) = desktop_layout(0, -5, 0.0, 2);
        assert_eq!((w, h), (1.0, 1.0));
        assert_eq!(cells.len(), 2);
        assert_eq!(to_dip(120.0, 90.0, 1.5), (80.0, 60.0));
    }

    #[test]
    fn painted_cells_and_physical_clicks_agree_at_every_scale() {
        let sizes = [(2560, 1440), (1920, 1080), (1366, 768), (1280, 720), (3840, 2160)];
        for (cw, ch) in sizes {
            for s in scales() {
                let (w, h, cells) = desktop_layout(cw, ch, s, 17);
                // Paint uses this same size and grid.
                assert!((w * s - cw as f32).abs() < 0.01, "DIP width at {s}");
                assert!((h * s - ch as f32).abs() < 0.01, "DIP height at {s}");
                assert_eq!(cells, grid_cells(h, 17));
                for (i, c) in cells.iter().enumerate() {
                    assert!(c.x >= ORIGIN_X && c.y >= ORIGIN_Y);
                    // Cells past the right edge are clipped, as documented. Visible cells stay
                    // above the bar and inside the client area.
                    if c.x + c.w > w + 0.01 {
                        continue;
                    }
                    assert!(c.y + c.h <= h - BOTTOM + 0.01, "cell above the bar at {s}");
                    // The painted tile centre in physical pixels hits the same item.
                    let px = (c.x + c.w / 2.0) * s;
                    let py = (c.y + c.h / 2.0) * s;
                    assert!(px >= 0.0 && px < cw as f32 && py >= 0.0 && py < ch as f32);
                    assert_eq!(hit_test(&cells, px, py, s), Some(i), "centre at {s} {cw}x{ch}");
                    // Just inside the top-left corner also hits it.
                    assert_eq!(hit_test(&cells, c.x * s + 0.25, c.y * s + 0.25, s), Some(i));
                }
                // The strip above the bar and the area right of the grid are empty.
                assert_eq!(hit_test(&cells, cw as f32 - 0.5, ch as f32 - 0.5, s), None);
            }
        }
    }

    #[test]
    fn menu_confirm_and_rename_clicks_use_the_same_scale() {
        for s in scales() {
            let (w, h, cells) = desktop_layout(1920, 1080, s, 6);
            // Right click at (430, 260) DIP, delivered as physical pixels.
            let (x, y) = to_dip(430.0 * s, 260.0 * s, s);
            assert!((x - 430.0).abs() < 0.01 && (y - 260.0).abs() < 0.01);
            let m = menu_rect(x, y, w, h);
            assert!(m.x >= 8.0 && m.y >= 8.0 && m.x + m.w <= w - 8.0 + 0.01 && m.y + m.h <= h - 8.0 + 0.01);
            for idx in 0..MENU_ITEMS.len() {
                let row = menu_row(m, idx);
                let (cx, cy) = to_dip((row.x + row.w / 2.0) * s, (row.y + row.h / 2.0) * s, s);
                assert!(row.contains(cx, cy));
                for other in 0..MENU_ITEMS.len() {
                    assert_eq!(menu_row(m, other).contains(cx, cy), other == idx);
                }
            }
            // Delete confirmation buttons.
            let c = confirm_rect(w, h);
            let (cancel, del) = confirm_buttons(c);
            let centre = |r: Rect| to_dip((r.x + r.w / 2.0) * s, (r.y + r.h / 2.0) * s, s);
            let (dx, dy) = centre(del);
            assert!(del.contains(dx, dy) && !cancel.contains(dx, dy));
            let (cx, cy) = centre(cancel);
            assert!(cancel.contains(cx, cy) && !del.contains(cx, cy));
            // Rename box over a cell.
            let r = rename_rect(cells[0]);
            let (rx, ry) = to_dip((r.x + r.w / 2.0) * s, (r.y + r.h / 2.0) * s, s);
            assert!(r.contains(rx, ry));
        }
    }

    #[test]
    fn closing_an_old_view_keeps_a_new_one() {
        let old = Rc::new(RefCell::new(1));
        let new = Rc::new(RefCell::new(2));
        let mut slot = Some(old.clone());
        clear_active(&mut slot, &new);
        assert!(slot.is_some());
        clear_active(&mut slot, &old);
        assert!(slot.is_none());
        let mut slot = Some(new.clone());
        clear_active(&mut slot, &old);
        assert!(slot.as_ref().is_some_and(|v| Rc::ptr_eq(v, &new)));
        clear_active(&mut slot, &new);
        assert!(slot.is_none());
    }
}
