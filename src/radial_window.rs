use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

fn frameless(style: u32) -> u32 {
    let frame = WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
    (style & !frame.0) | WS_POPUP.0
}

fn overlay(style: u32) -> u32 {
    let edges = WS_EX_WINDOWEDGE
        | WS_EX_CLIENTEDGE
        | WS_EX_DLGMODALFRAME
        | WS_EX_STATICEDGE
        | WS_EX_APPWINDOW;
    (style & !edges.0) | (WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT).0
}

// winit rebuilds the full native style when a viewport changes visibility.
// Filter those writes before Windows can paint a non-client frame.
unsafe extern "system" fn wheel_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match msg {
        WM_STYLECHANGING if l.0 != 0 => {
            // Windows supplies a writable STYLESTRUCT for this message only.
            let change = &mut *(l.0 as *mut STYLESTRUCT);
            if w.0 as i32 == GWL_STYLE.0 {
                change.styleNew = frameless(change.styleNew);
            } else if w.0 as i32 == GWL_EXSTYLE.0 {
                change.styleNew = overlay(change.styleNew);
            }
            return LRESULT(0);
        }
        WM_NCCALCSIZE | WM_NCPAINT => return LRESULT(0),
        WM_NCACTIVATE => return LRESULT(1),
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(wheel_proc), id);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, w, l)
}

pub fn prepare_radial_window(title: &str) -> bool {
    let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) else {
            return false;
        };
        if !SetWindowSubclass(hwnd, Some(wheel_proc), 1, 0).as_bool() {
            return false;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if style != frameless(style) || ex != overlay(ex) {
            SetWindowLongPtrW(hwnd, GWL_STYLE, frameless(style) as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, overlay(ex) as isize);
            if SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .is_err()
            {
                return false;
            }
        }
        true
    }
}

#[test]
fn wheel_rejects_reapplied_native_frame() {
    use windows::core::w;
    unsafe {
        let title = format!("Hidden wheel test {}", std::process::id());
        let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        let hwnd = CreateWindowExW(
            WS_EX_WINDOWEDGE,
            w!("STATIC"),
            PCWSTR(wide.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            244,
            244,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert!(prepare_radial_window(&title));
        for _ in 0..2 {
            SetWindowLongPtrW(hwnd, GWL_STYLE, WS_OVERLAPPEDWINDOW.0 as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, WS_EX_WINDOWEDGE.0 as isize);
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            assert_eq!(style, frameless(style));
            assert_eq!(ex, overlay(ex));
            let mut client = Default::default();
            GetClientRect(hwnd, &mut client).unwrap();
            assert_eq!((client.right, client.bottom), (244, 244));
        }
        DestroyWindow(hwnd).unwrap();
    }
}

use crate::radial::{Background, Slice};
use std::cell::RefCell;
use windows::Win32::Foundation::{POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;

// The egui foreground uses a color key. Give the fills their own premultiplied
// bitmap, driven by the foreground's exact animation sample and physical bounds.
fn bitmap(frame: &Background, width: u32, height: u32) -> Option<tiny_skia::Pixmap> {
    use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};
    let mut pixels = Pixmap::new(width, height)?;
    let mut brush = Paint::default();
    let mut draw = |path: &tiny_skia::Path, color: egui::Color32| {
        // DIB pixels are BGRA, tiny-skia writes premultiplied RGBA.
        brush.set_color_rgba8(color.b(), color.g(), color.r(), frame.alpha);
        pixels.fill_path(path, &brush, FillRule::Winding, Transform::identity(), None);
    };
    let c = frame.center;
    draw(
        &PathBuilder::from_circle(c.x, c.y, frame.radius * 0.457)?,
        frame.base,
    );
    for (i, &t) in frame.progress.iter().enumerate() {
        let slice = Slice::new(c, frame.radius, i, t);
        let mut path = PathBuilder::new();
        path.move_to(slice.edge[0].x, slice.edge[0].y);
        for v in &slice.edge[1..] {
            path.line_to(v.x, v.y);
        }
        path.close();
        draw(
            &path.finish()?,
            crate::button_renderer::lerp_color_alpha(frame.base, frame.surface, t, 1.),
        );
    }
    Some(pixels)
}

unsafe fn upload(hwnd: HWND, pixels: &tiny_skia::Pixmap, pos: POINT) -> windows::core::Result<()> {
    let size = SIZE {
        cx: pixels.width() as i32,
        cy: pixels.height() as i32,
    };
    upload_bgra(hwnd, size, Some(pos), true, |dst| dst.copy_from_slice(pixels.data()))
}

// Use a bottom-up DIB for OpenGL, which avoids flipping or copying the framebuffer.
unsafe fn upload_bgra(
    hwnd: HWND, size: SIZE, pos: Option<POINT>, top_down: bool, write: impl FnOnce(&mut [u8]),
) -> windows::core::Result<()> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size.cx,
            biHeight: if top_down { -size.cy } else { size.cy },
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let dib = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
    let dc = CreateCompatibleDC(None);
    if dc.is_invalid() {
        let _ = DeleteObject(dib.into());
        return Err(windows::core::Error::from_thread());
    }
    // A 32bpp DIB has no row padding. The slice is valid until DeleteObject.
    write(std::slice::from_raw_parts_mut(bits.cast(), size.cx as usize * size.cy as usize * 4));
    let old = SelectObject(dc, dib.into());
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let result = UpdateLayeredWindow(
        hwnd,
        None,
        pos.as_ref().map(std::ptr::from_ref),
        Some(&size),
        Some(dc),
        Some(&POINT::default()),
        Default::default(),
        Some(&blend),
        ULW_ALPHA,
    );
    SelectObject(dc, old);
    let _ = DeleteDC(dc);
    let _ = DeleteObject(dib.into());
    result
}

/// Keep the antialiased coverage of the HUD and prompt instead of keying out
/// only the fully transparent pixels and leaving a dark fringe.
pub fn composite_hud(ctx: &egui::Context, title: &'static str) {
    use eframe::{egui_glow::CallbackFn, glow::{self, HasContext}};
    let rect = ctx.viewport_rect();
    ctx.layer_painter(egui::LayerId::background()).add(egui::PaintCallback {
        rect,
        callback: std::sync::Arc::new(CallbackFn::new(|_, painter| unsafe {
            let gl = painter.gl();
            gl.clear_color(0., 0., 0., 0.);
            gl.clear(glow::COLOR_BUFFER_BIT);
        })),
    });
    ctx.debug_painter().add(egui::PaintCallback {
        rect,
        callback: std::sync::Arc::new(CallbackFn::new(move |info, painter| unsafe {
            let [w, h] = info.screen_size_px;
            if w == 0 || h == 0 { return; }
            let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
            let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) else { return };
            let mut bounds = RECT::default();
            if GetClientRect(hwnd, &mut bounds).is_err()
                || (bounds.right, bounds.bottom) != (w as i32, h as i32) { return; }
            // winit can rewrite the extended style on resize and when enabling drag.
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if style & WS_EX_LAYERED.0 as isize == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
            }
            let size = SIZE { cx: w as i32, cy: h as i32 };
            let result = upload_bgra(hwnd, size, None, false, |dst| {
                painter.gl().read_pixels(0, 0, size.cx, size.cy, glow::BGRA, glow::UNSIGNED_BYTE,
                    glow::PixelPackData::Slice(Some(dst)));
            });
            // Switching to color-key mode on a transient error prevents subsequent
            // per-pixel uploads, leaving a stale bitmap when the popup is resized.
            if let Err(err) = result { eprintln!("{title}: {err}"); }
        })),
    });
}

#[derive(PartialEq)]
enum Fill {
    Wheel(Background),
    Keyboard(egui::Color32, u8),
}
impl Fill {
    fn pixels(&self, w: u32, h: u32) -> Option<tiny_skia::Pixmap> {
        match self {
            Self::Wheel(frame) => bitmap(frame, w, h),
            Self::Keyboard(color, alpha) => {
                let mut img = tiny_skia::Pixmap::new(w, h)?;
                let mut paint = tiny_skia::Paint::default();
                paint.set_color_rgba8(color.b(), color.g(), color.r(), *alpha);
                let mut path = tiny_skia::PathBuilder::new();
                let w = w as f32;
                let h = h as f32;
                let r = w * 0.022;
                path.move_to(r, 0.);
                path.line_to(w - r, 0.);
                path.quad_to(w, 0., w, r);
                path.line_to(w, h - r);
                path.quad_to(w, h, w - r, h);
                path.line_to(r, h);
                path.quad_to(0., h, 0., h - r);
                path.line_to(0., r);
                path.quad_to(0., 0., r, 0.);
                path.close();
                img.fill_path(
                    &path.finish()?,
                    &paint,
                    tiny_skia::FillRule::Winding,
                    tiny_skia::Transform::identity(),
                    None,
                );
                Some(img)
            }
        }
    }
}

struct Backdrop {
    hwnd: HWND,
    last: Option<(Fill, i32, i32)>,
}
thread_local! {
static BACK:RefCell<Option<Backdrop>>=const{RefCell::new(None)};
static KEYS:RefCell<Option<Backdrop>>=const{RefCell::new(None)};
}
type WindowCache = &'static std::thread::LocalKey<RefCell<Option<Backdrop>>>;

fn create_backdrop() -> windows::core::Result<HWND> {
    unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST,
            windows::core::w!("STATIC"),
            windows::core::w!("Orbit Backdrop"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )
    }
}

pub fn hide_radial_background() {
    hide(&BACK);
}
pub fn hide_keyboard_background() {
    hide(&KEYS);
}
fn hide(cache: WindowCache) {
    cache.with(|state| {
        if let Some(back) = state.borrow_mut().as_mut() {
            if back.last.take().is_some() {
                unsafe {
                    let _ = ShowWindow(back.hwnd, SW_HIDE);
                }
            }
        }
    });
}

pub fn show_radial_background(title: &str, mut frame: Background, ppp: f32) {
    if frame.alpha == 0 {
        hide_radial_background();
        return;
    }
    frame.center = egui::Pos2::ZERO + frame.center.to_vec2() * ppp;
    frame.radius *= ppp;
    show(&BACK, title, Fill::Wheel(frame));
}
pub fn show_keyboard_background(title: &str, color: egui::Color32, alpha: u8) {
    if alpha == 0 {
        hide(&KEYS);
    } else {
        show(&KEYS, title, Fill::Keyboard(color, alpha));
    }
}
fn show(cache: WindowCache, title: &str, frame: Fill) {
    let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    cache.with(|state| unsafe {
        let Ok(front) = FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) else {
            return;
        };
        let mut bounds = RECT::default();
        if GetWindowRect(front, &mut bounds).is_err() || !IsWindowVisible(front).as_bool() {
            return;
        }
        let mut state = state.borrow_mut();
        if state.is_none() {
            let Ok(hwnd) = create_backdrop() else { return };
            *state = Some(Backdrop { hwnd, last: None });
        }
        let back = state.as_mut().unwrap();
        let key = (
            frame,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
        );
        if back.last.as_ref() != Some(&key) {
            let Some(pixels) = key.0.pixels(key.1 as u32, key.2 as u32) else {
                return;
            };
            if let Err(err) = upload(
                back.hwnd,
                &pixels,
                POINT {
                    x: bounds.left,
                    y: bounds.top,
                },
            ) {
                eprintln!("Overlay background: {err}");
                return;
            }
            back.last = Some(key);
        }
        let _ = SetWindowPos(
            back.hwnd,
            Some(front),
            bounds.left,
            bounds.top,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    });
}

#[test]
fn opacity_reaches_native_wheel_pixels() {
    use crate::radial::{paint, Layer, Wheel};
    let colors = crate::config::AppSettings::default().palette();
    let ctx = egui::Context::default();
    let hwnd = create_backdrop().unwrap();
    for (opacity, expected) in [(0., 0), (70., 179), (100., 255)] {
        let _ = ctx.run(Default::default(), |ctx| {
            let frame = paint(
                &ctx.layer_painter(egui::LayerId::background()),
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(240.)),
                &Wheel {
                    transparency: 100. - opacity,
                    selected: Some(0),
                    ..Default::default()
                },
                colors,
                Layer::Foreground,
            );
            let img = bitmap(&frame, 240, 240).unwrap();
            for (x, y) in [(120, 120), (120, 36), (204, 120)] {
                assert_eq!(img.pixel(x, y).unwrap().alpha(), expected);
            }
            assert_eq!(img.pixel(0, 0).unwrap().alpha(), 0);
            if expected == 255 {
                assert_eq!(img.pixel(120, 36).unwrap().blue(), colors.panel.r());
                assert_eq!(img.pixel(204, 120).unwrap().blue(), colors.base.r());
            }
            unsafe {
                upload(hwnd, &img, POINT::default()).unwrap();
            }
        });
    }
    unsafe {
        DestroyWindow(hwnd).unwrap();
    }
}

#[test]
fn keyboard_background_has_independent_opacity() {
    for alpha in [0, 128, 255] {
        let image = Fill::Keyboard(egui::Color32::BLACK, alpha)
            .pixels(860, 322)
            .unwrap();
        assert_eq!(image.pixel(430, 160).unwrap().alpha(), alpha);
        assert_eq!(image.pixel(0, 0).unwrap().alpha(), 0);
    }
}
