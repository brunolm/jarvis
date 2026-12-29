use std::ffi::c_void;
use std::mem::size_of;

use anyhow::{Context, Result, bail};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC, GetMonitorInfoW, HALFTONE,
    HBITMAP, HDC, HGDIOBJ, HMONITOR, MONITORINFO, ReleaseDC, SRCCOPY, SelectObject,
    SetStretchBltMode, StretchBlt,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, GetCursorInfo, GetIconInfo, ICONINFO,
    MONITORINFOF_PRIMARY,
};
use windows::core::BOOL;

pub struct Monitor {
    pub area: Area,
    pub is_main: bool,
}

/// Where a monitor is, in pixels of the whole desktop. Left of or above the main monitor is negative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Pixels as blue, green, red, and an unused byte, from the top left.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// The connected monitors from left to right.
pub fn monitors() -> Vec<Monitor> {
    let mut monitors: Vec<Monitor> = Vec::new();
    unsafe {
        let list = LPARAM(&raw mut monitors as isize);
        let _ = EnumDisplayMonitors(None, None, Some(add_monitor), list);
    }
    monitors.sort_by_key(|monitor| (monitor.area.left, monitor.area.top));
    monitors
}

/// Takes a picture of a monitor, including the mouse pointer, shrunk to at most `max_edge` pixels on its
/// longer side.
pub fn capture(monitor: &Monitor, max_edge: i32) -> Result<Picture> {
    let area = monitor.area;
    let (full_width, full_height) = (area.width, area.height);
    let scale = f64::from(max_edge) / f64::from(full_width.max(full_height));
    let scale = scale.min(1.0);
    let width = (f64::from(full_width) * scale) as i32;
    let height = (f64::from(full_height) * scale) as i32;
    if width == 0 || height == 0 {
        bail!("A monitor has no area");
    }

    let screen = ScreenDc::open()?;
    let full = Canvas::new(&screen, full_width, full_height)?;
    unsafe {
        BitBlt(
            full.dc,
            0,
            0,
            full_width,
            full_height,
            Some(screen.0),
            area.left,
            area.top,
            SRCCOPY | CAPTUREBLT,
        )
        .context("Windows did not allow a picture of the screen")?;
    }
    draw_pointer(&full, area);
    if scale == 1.0 {
        return Ok(full.picture());
    }

    let shrunk = Canvas::new(&screen, width, height)?;
    unsafe {
        SetStretchBltMode(shrunk.dc, HALFTONE);
        StretchBlt(
            shrunk.dc,
            0,
            0,
            width,
            height,
            Some(full.dc),
            0,
            0,
            full_width,
            full_height,
            SRCCOPY,
        )
        .ok()
        .context("Could not shrink a picture of the screen")?;
    }
    Ok(shrunk.picture())
}

unsafe extern "system" fn add_monitor(
    handle: HMONITOR,
    _: HDC,
    _: *mut RECT,
    list: LPARAM,
) -> BOOL {
    let monitors = unsafe { &mut *(list.0 as *mut Vec<Monitor>) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(handle, &mut info) }.as_bool() {
        let area = info.rcMonitor;
        monitors.push(Monitor {
            area: Area {
                left: area.left,
                top: area.top,
                width: area.right - area.left,
                height: area.bottom - area.top,
            },
            is_main: info.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
    }
    true.into()
}

/// Windows leaves the pointer out of pictures of the screen.
fn draw_pointer(canvas: &Canvas, area: Area) {
    let mut pointer = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        if GetCursorInfo(&mut pointer).is_err() || pointer.flags != CURSOR_SHOWING {
            return;
        }
        let mut icon = ICONINFO::default();
        if GetIconInfo(pointer.hCursor.into(), &mut icon).is_err() {
            return;
        }
        let x = pointer.ptScreenPos.x - area.left - icon.xHotspot as i32;
        let y = pointer.ptScreenPos.y - area.top - icon.yHotspot as i32;
        let _ = DrawIconEx(
            canvas.dc,
            x,
            y,
            pointer.hCursor.into(),
            0,
            0,
            0,
            None,
            DI_NORMAL,
        );
        let _ = DeleteObject(icon.hbmMask.into());
        let _ = DeleteObject(icon.hbmColor.into());
    }
}

struct ScreenDc(HDC);

impl ScreenDc {
    fn open() -> Result<Self> {
        let dc = unsafe { GetDC(None) };
        if dc.is_invalid() {
            bail!("Could not access the screen");
        }
        Ok(Self(dc))
    }
}

impl Drop for ScreenDc {
    fn drop(&mut self) {
        unsafe { ReleaseDC(None, self.0) };
    }
}

/// An image in memory that Windows can draw on.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *const u8,
    width: usize,
    height: usize,
}

impl Canvas {
    fn new(screen: &ScreenDc, width: i32, height: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // Negative means that the first row is at the top.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels: *mut c_void = std::ptr::null_mut();
        unsafe {
            let bitmap =
                CreateDIBSection(Some(screen.0), &info, DIB_RGB_COLORS, &mut pixels, None, 0)
                    .context("Not enough memory for a picture of the screen")?;
            let dc = CreateCompatibleDC(Some(screen.0));
            let previous = SelectObject(dc, bitmap.into());
            Ok(Self {
                dc,
                bitmap,
                previous,
                pixels: pixels.cast(),
                width: width as usize,
                height: height as usize,
            })
        }
    }

    fn picture(&self) -> Picture {
        let length = self.width * self.height * 4;
        Picture {
            width: self.width,
            height: self.height,
            pixels: unsafe { std::slice::from_raw_parts(self.pixels, length) }.to_vec(),
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
