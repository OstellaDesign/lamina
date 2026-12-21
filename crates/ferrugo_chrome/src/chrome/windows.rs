//! Delegate move, caption double-click, system menu and resizing to Windows.
//! The subclass stores only a scale factor, never a pointer into the UI.
use super::{BUTTONS, HEIGHT};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
        },
        Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO,
            MonitorFromPoint, MonitorFromWindow, ScreenToClient,
        },
    },
    UI::{
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const ID: usize = 1;

pub(super) fn attach(frame: &eframe::Frame, scale: f32, line: super::Color32, first: bool) -> bool {
    let Ok(handle) = frame.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return false;
    };
    let hwnd = win.hwnd.get() as HWND;
    let corners = DWMWCP_ROUND;
    // Use the compositor's native outline. Windows handles maximized and
    // snapped bounds. Older systems may decline these cosmetic preferences.
    let [r, g, b, _] = line.to_array();
    let border = u32::from_le_bytes([r, g, b, 0]);
    // SAFETY: eframe lends the live HWND on its owning thread. DWM copies
    // the two 32-bit values synchronously. Reusing the same procedure and
    // ID updates the hit-test scale on DPI or egui zoom changes.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const corners).cast(),
            size_of::<i32>() as u32,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&raw const border).cast(),
            size_of::<u32>() as u32,
        );
        let attached =
            SetWindowSubclass(hwnd, Some(window_proc), ID, scale.to_bits() as usize) != 0;
        if first {
            recover_caption(hwnd);
        }
        attached
    }
}

// A saved secondary screen may be unplugged. Check in physical desktop
// coordinates so negative origins and mixed-DPI monitors work as well.
fn recover_caption(hwnd: HWND) {
    let mut window = RECT::default();
    // SAFETY: attach supplies a live, thread-local window handle. All Win32
    // output pointers refer to stack values valid for these synchronous calls.
    unsafe {
        if IsIconic(hwnd) != 0 || GetWindowRect(hwnd, &mut window) == 0 {
            return;
        }
        let width = window.right - window.left;
        let height = window.bottom - window.top;
        if width <= 0 || height <= 0 {
            return;
        }
        let grab = POINT {
            x: window.left + width / 2,
            y: window.top + 16,
        };
        if !MonitorFromPoint(grab, MONITOR_DEFAULTTONULL).is_null() {
            return;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        let work = info.rcWork;
        let w = width.min(work.right - work.left);
        let h = height.min(work.bottom - work.top);
        if w <= 0 || h <= 0 {
            return;
        }
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            work.left + (work.right - work.left - w) / 2,
            work.top + (work.bottom - work.top - h) / 2,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
}

fn hit(x: f32, y: f32, w: f32, h: f32, maximized: bool) -> u32 {
    if !maximized {
        let edge = 5.;
        let corner = 10.;
        if y < edge || (y < corner && (x < edge || x >= w - edge)) {
            return if x < corner {
                HTTOPLEFT
            } else if x >= w - corner {
                HTTOPRIGHT
            } else {
                HTTOP
            };
        }
        if y >= h - edge || (y >= h - corner && (x < edge || x >= w - edge)) {
            return if x < corner {
                HTBOTTOMLEFT
            } else if x >= w - corner {
                HTBOTTOMRIGHT
            } else {
                HTBOTTOM
            };
        }
        if x < edge {
            return HTLEFT;
        }
        if x >= w - edge {
            return HTRIGHT;
        }
    }
    if y < HEIGHT && x < w - BUTTONS {
        HTCAPTION
    } else {
        HTCLIENT
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: Windows supplies a live window and the original message. All
    // out-parameters are stack locals. Unhandled messages stay in winit's chain.
    unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(window_proc), id);
        } else if msg == WM_GETICON && matches!(wp as u32, ICON_BIG | ICON_SMALL | ICON_SMALL2) {
            // eframe scales its PNG on activation. Supply the hand-drawn ICO
            // frame for the requested DPI, falling through to that PNG on failure.
            let dpi = match lp {
                48..=768 => lp as u32,
                _ => GetDpiForWindow(hwnd),
            };
            let metric = if wp == ICON_BIG as usize {
                SM_CXICON
            } else {
                SM_CXSMICON
            };
            let px = GetSystemMetricsForDpi(metric, dpi);
            // winresource embeds group 1. Windows owns the shared HICON.
            let module = GetWindowLongPtrW(hwnd, GWLP_HINSTANCE) as _;
            let icon = LoadImageW(
                module,
                std::ptr::without_provenance(1),
                IMAGE_ICON,
                px,
                px,
                LR_SHARED,
            );
            if !icon.is_null() {
                return icon as LRESULT;
            }
        } else if msg == WM_NCHITTEST {
            // Both screen coordinates are signed on multi-monitor desktops.
            let mut p = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            let mut r = RECT::default();
            if ScreenToClient(hwnd, &mut p) != 0 && GetClientRect(hwnd, &mut r) != 0 {
                let s = f32::from_bits(data as u32);
                return hit(
                    p.x as f32 / s,
                    p.y as f32 / s,
                    r.right as f32 / s,
                    r.bottom as f32 / s,
                    IsZoomed(hwnd) != 0,
                ) as LRESULT;
            }
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

#[test]
fn native_caption_leaves_all_controls_and_maximized_edges_reachable() {
    let at = |x, y, max| hit(x, y, 880., 600., max);
    for (x, y, expected) in [
        (1., 1., HTTOPLEFT),
        (440., 1., HTTOP),
        (879., 1., HTTOPRIGHT),
        (1., 300., HTLEFT),
        (879., 300., HTRIGHT),
        (1., 599., HTBOTTOMLEFT),
        (440., 599., HTBOTTOM),
        (879., 599., HTBOTTOMRIGHT),
        (400., 16., HTCAPTION),
        (400., 50., HTCLIENT),
    ] {
        assert_eq!(at(x, y, false), expected);
    }
    for x in [765., 811., 857.] {
        assert_eq!(at(x, 17., false), HTCLIENT);
    }
    assert_eq!(at(879., 1., true), HTCLIENT);
    assert_eq!(at(440., 1., true), HTCAPTION);
    assert_eq!(at(440., 599., true), HTCLIENT);
}
