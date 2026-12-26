//! The standalone desktop layer: a full-screen window behind normal programs that paints the
//! wallpaper and the user's desktop items, and opens an item on double click.
//!
//! It exists only in standalone shell sessions. In compatible and preview modes there is no
//! desktop window: Explorer owns the desktop.
use crate::win;
use smooth_compose::{Align, Bitmap, Gfx, Layer, Painter, TextStyle};
use smooth_core::color::{rgb, Color};
use smooth_core::standalone::{scan_desktop, DesktopItem};
use smooth_core::{rect, Rect};
use smooth_platform::util::{self, Monitor};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Once;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

const CLASS: PCWSTR = w!("WispDesktopShellDesktop");
const CELL_W: f32 = 92.0;
const CELL_H: f32 = 96.0;
const ORIGIN_X: f32 = 18.0;
const ORIGIN_Y: f32 = 18.0;
/// Room left free above the bar for the icon grid.
const BOTTOM: f32 = 96.0;

thread_local! {
    static SHOWN: RefCell<Vec<DesktopItem>> = const { RefCell::new(Vec::new()) };
    static DATA: RefCell<Option<DesktopData>> = const { RefCell::new(None) };
}

struct DesktopData {
    cells: Vec<(Rect, String)>,
    last_click: (i64, Option<usize>),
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

/// Paint the desktop into any painter: wallpaper or accent gradient, then the icon grid.
/// Used by the live desktop window and by `--render desktop`.
pub fn paint_desktop(p: &mut Painter, st: &crate::state::State, items: &[DesktopItem], wall: Option<&Bitmap>) {
    let a = p.area();
    let (w, h) = (a.w, a.h);
    let pal = &st.pal;
    let dark = st.look.dark;
    match wall {
        Some(b) => {
            p.fill(a, 0.0, if dark { rgb(0x10131a) } else { rgb(0xe8ecf3) });
            p.image_fit(b, a, 1.0);
        }
        None => {
            let (top, bottom) = if dark { (rgb(0x18243a), rgb(0x0c1424)) } else { (rgb(0xc8d8ee), rgb(0x8fb0d6)) };
            p.fill_gradient(a, 0.0, &[(0.0, top), (1.0, bottom)], true);
            // A soft teal glow in the corner where the pill usually sits.
            p.circle(w * 0.82, h * 0.86, 260.0, pal.accent.alpha(0.10));
        }
    }
    let rows = (((h - ORIGIN_Y - BOTTOM) / CELL_H).floor() as usize).max(1);
    for (i, item) in items.iter().enumerate() {
        let col = (i / rows) as f32;
        let row = (i % rows) as f32;
        let cell = rect(ORIGIN_X + col * CELL_W, ORIGIN_Y + row * CELL_H, CELL_W, CELL_H);
        let tile = rect(cell.x + 20.0, cell.y + 6.0, 52.0, 52.0);
        p.fill(tile, 14.0, if dark { Color::WHITE.alpha(0.10) } else { Color::BLACK.alpha(0.08) });
        p.icon(glyph_for(item), rect(tile.x, tile.y, tile.w, tile.h), 26.0, if dark { Color::WHITE.alpha(0.92) } else { rgb(0x1b2a44) });
        let label = rect(cell.x + 2.0, cell.y + 62.0, CELL_W - 4.0, 32.0);
        let col_text = if dark { Color::WHITE.alpha(0.94) } else { rgb(0x14213a) };
        p.text(&item.name, label, TextStyle { size: 12.0, weight: 500, align: Align::Center, color: col_text, wrap: true });
    }
    if items.is_empty() {
        let box_ = rect(ORIGIN_X, ORIGIN_Y, 320.0, 32.0);
        let col_text = if dark { Color::WHITE.alpha(0.65) } else { rgb(0x263959) };
        p.text("Your Desktop folder is empty", box_, TextStyle { size: 13.0, weight: 500, align: Align::Left, color: col_text, wrap: false });
    }
}

fn physical_cells(items: &[DesktopItem], _w: f32, h: f32, scale: f32) -> Vec<(Rect, String)> {
    let rows = (((h - ORIGIN_Y - BOTTOM) / CELL_H).floor() as usize).max(1);
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let col = (i / rows) as f32;
            let row = (i % rows) as f32;
            let r = rect(ORIGIN_X + col * CELL_W, ORIGIN_Y + row * CELL_H, CELL_W, CELL_H);
            (rect(r.x * scale, r.y * scale, r.w * scale, r.h * scale), item.path.clone())
        })
        .collect()
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_LBUTTONDBLCLK | WM_LBUTTONDOWN => {
                let x = (l.0 & 0xffff) as i16 as i32 as f32;
                let y = ((l.0 >> 16) & 0xffff) as i16 as i32 as f32;
                let hit = DATA.with_borrow(|d| d.as_ref().and_then(|d| d.cells.iter().position(|(r, _)| r.contains(x, y))));
                if m == WM_LBUTTONDBLCLK {
                    if let Some(i) = hit {
                        if let Some(path) = DATA.with_borrow(|d| d.as_ref().and_then(|d| d.cells.get(i).map(|c| c.1.clone()))) {
                            util::open(&path);
                        }
                    }
                } else {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
                    let dbl = DATA.with_borrow_mut(|d| {
                        let d = d.as_mut()?;
                        let prev = d.last_click;
                        d.last_click = (now, hit);
                        Some(prev.1 == hit && hit.is_some() && now - prev.0 <= 500)
                    });
                    if dbl == Some(true) {
                        if let Some(i) = hit {
                            if let Some(path) = DATA.with_borrow(|d| d.as_ref().and_then(|d| d.cells.get(i).map(|c| c.1.clone()))) {
                                util::open(&path);
                            }
                            DATA.with_borrow_mut(|d| {
                                if let Some(d) = d.as_mut() {
                                    d.last_click = (0, None);
                                }
                            });
                        }
                    }
                }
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
    _root: ContainerVisual,
    layer: Layer,
    gfx: Rc<Gfx>,
    scale: f32,
    w: f32,
    h: f32,
}

impl Desktop {
    pub fn new(gfx: &Rc<Gfx>, st: &crate::state::State, m: &Monitor) -> Result<Desktop> {
        register();
        let items = scan_desktop(&desktop_dirs());
        let scale = m.scale;
        let (w, h) = (m.w as f32 / scale, m.h as f32 / scale);
        let hwnd = unsafe {
            let hi = GetModuleHandleW(None)?;
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &HSTRING::from("Wisp Desktop"), WS_POPUP | WS_CLIPCHILDREN, m.x, m.y, m.w, m.h, None, None, Some(hi.into()), None)?;
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let _ = ShowWindow(h, SW_SHOW);
            h
        };
        let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false)? };
        let root = gfx.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let layer = gfx.layer()?;
        root.Children()?.InsertAtTop(&layer.visual)?;
        layer.visual.SetSize(windows_numerics::Vector2 { X: m.w as f32, Y: m.h as f32 })?;
        let dpi = unsafe { GetDpiForWindow(hwnd) } as f32;
        let real_scale = if dpi > 0.0 { dpi / 96.0 } else { scale };
        let cells = physical_cells(&items, w, h, scale);
        DATA.with_borrow_mut(|d| *d = Some(DesktopData { cells, last_click: (0, None) }));
        SHOWN.with_borrow_mut(|s| *s = items.clone());
        let d = Desktop { hwnd: util::id(hwnd), _target: target, _root: root, layer, gfx: gfx.clone(), scale: real_scale, w, h };
        d.repaint(st, None)?;
        Ok(d)
    }

    fn repaint(&self, st: &crate::state::State, wall: Option<&Bitmap>) -> Result<()> {
        let k = self.scale;
        self.layer.paint(self.w, self.h, k, |p| {
            let items = SHOWN.with_borrow(|s| s.clone());
            paint_desktop(p, st, &items, wall);
        })?;
        Ok(())
    }

    /// A new wallpaper picture arrived from the background loader.
    pub fn set_wallpaper(&mut self, st: &crate::state::State, wall: Option<&Bitmap>) {
        let _ = self.repaint(st, wall);
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        let _ = &self.gfx;
        DATA.with_borrow_mut(|d| *d = None);
        win::destroy(self.hwnd);
    }
}
