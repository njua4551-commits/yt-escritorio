use anyhow::Result;
use raw_window_handle::HasWindowHandle;
#[cfg(any(target_os = "linux", windows))]
use raw_window_handle::RawWindowHandle;

pub struct Host {
    pub id: i64,
    last: [i32; 4],
    cutout: Option<[i32; 4]>,
    #[cfg(target_os = "linux")]
    x: x11_dl::xlib::Xlib,
    #[cfg(target_os = "linux")]
    display: *mut x11_dl::xlib::Display,
}
impl Host {
    pub fn new(frame: &eframe::Frame) -> Result<Option<Self>> {
        let raw = frame.window_handle()?.as_raw();
        #[cfg(target_os = "linux")]
        if let RawWindowHandle::Xlib(w) = raw {
            use x11_dl::xlib;
            let x = xlib::Xlib::open()?;
            // A dedicated connection belongs to this child; winit owns the parent.
            unsafe {
                let display = (x.XOpenDisplay)(std::ptr::null());
                anyhow::ensure!(!display.is_null(), "No se pudo abrir X11");
                let id = (x.XCreateSimpleWindow)(display, w.window, 0, 0, 1, 1, 0, 0, 0);
                XShapeCombineRectangles(display, id, 2, 0, 0, std::ptr::null_mut(), 0, 0, 0);
                (x.XSync)(display, 0);
                return Ok(Some(Self {
                    id: id as i64,
                    last: [0; 4],
                    cutout: None,
                    x,
                    display,
                }));
            }
        }
        #[cfg(windows)]
        if let RawWindowHandle::Win32(w) = raw {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            unsafe {
                let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
                let id = CreateWindowExW(
                    WS_EX_TRANSPARENT | WS_EX_NOPARENTNOTIFY,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS,
                    0,
                    0,
                    1,
                    1,
                    w.hwnd.get() as _,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                );
                anyhow::ensure!(
                    !id.is_null(),
                    "No se pudo crear la superficie de video HWND"
                );
                return Ok(Some(Self {
                    id: id as isize as i64,
                    last: [0; 4],
                    cutout: None,
                }));
            }
        }
        let _ = raw;
        Ok(None)
    }
    pub fn place(&mut self, r: [i32; 4]) {
        if r == self.last {
            return;
        }
        self.preview(None);
        self.last = r;
        #[cfg(target_os = "linux")]
        unsafe {
            if r[2] <= 0 || r[3] <= 0 {
                (self.x.XUnmapWindow)(self.display, self.id as _);
            } else {
                (self.x.XMoveResizeWindow)(
                    self.display,
                    self.id as _,
                    r[0],
                    r[1],
                    r[2] as u32,
                    r[3] as u32,
                );
                (self.x.XMapRaised)(self.display, self.id as _);
            }
            (self.x.XFlush)(self.display);
        }
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            SetWindowPos(
                self.id as usize as _,
                std::ptr::null_mut(),
                r[0],
                r[1],
                r[2],
                r[3],
                SWP_NOACTIVATE
                    | if r[2] > 0 && r[3] > 0 {
                        SWP_SHOWWINDOW
                    } else {
                        SWP_HIDEWINDOW
                    },
            );
        }
    }
    // The native video child sits above the egui surface. Expose just the
    // thumbnail while scrubbing, keeping the video size and playback intact.
    pub fn preview(&mut self, area: Option<[i32; 4]>) {
        let [x, y, w, h] = self.last;
        let cutout = area.and_then(|[l, t, r, b]| {
            let rect = [
                (l - x).max(0),
                (t - y).max(0),
                (r - x).min(w),
                (b - y).min(h),
            ];
            (rect[0] < rect[2] && rect[1] < rect[3]).then_some(rect)
        });
        if cutout == self.cutout {
            return;
        }
        #[cfg(target_os = "linux")]
        unsafe {
            if let Some([l, t, r, b]) = cutout {
                let mut rects: Vec<_> = [
                    (0, 0, w, t),
                    (0, t, l, b - t),
                    (r, t, w - r, b - t),
                    (0, b, w, h - b),
                ]
                .into_iter()
                .filter(|&(_, _, w, h)| w > 0 && h > 0)
                .map(|(x, y, width, height)| x11_dl::xlib::XRectangle {
                    x: x as _,
                    y: y as _,
                    width: width as _,
                    height: height as _,
                })
                .collect();
                XShapeCombineRectangles(
                    self.display,
                    self.id as _,
                    0,
                    0,
                    0,
                    rects.as_mut_ptr(),
                    rects.len() as _,
                    0,
                    0,
                );
            } else {
                XShapeCombineMask(self.display, self.id as _, 0, 0, 0, 0, 0);
            }
            (self.x.XFlush)(self.display);
        }
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::Graphics::Gdi::*;
            let region = if let Some([l, t, r, b]) = cutout {
                let full = CreateRectRgn(0, 0, w, h);
                let hole = CreateRectRgn(l, t, r, b);
                let ok = !full.is_null()
                    && !hole.is_null()
                    && CombineRgn(full, full, hole, RGN_DIFF) != 0;
                DeleteObject(hole);
                if !ok {
                    DeleteObject(full);
                    return;
                }
                full
            } else {
                std::ptr::null_mut()
            };
            // SetWindowRgn takes ownership only on success.
            if SetWindowRgn(self.id as usize as _, region, 1) == 0 {
                DeleteObject(region);
                return;
            }
        }
        self.cutout = cutout;
    }
}
#[cfg(target_os = "linux")]
#[link(name = "Xext")]
unsafe extern "C" {
    fn XShapeCombineMask(
        d: *mut x11_dl::xlib::Display,
        w: std::ffi::c_ulong,
        kind: i32,
        x: i32,
        y: i32,
        mask: std::ffi::c_ulong,
        op: i32,
    );
    fn XShapeCombineRectangles(
        d: *mut x11_dl::xlib::Display,
        w: std::ffi::c_ulong,
        kind: i32,
        x: i32,
        y: i32,
        rects: *mut x11_dl::xlib::XRectangle,
        n: i32,
        op: i32,
        ordering: i32,
    );
}
impl Drop for Host {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        unsafe {
            (self.x.XDestroyWindow)(self.display, self.id as _);
            (self.x.XCloseDisplay)(self.display);
        }
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(self.id as usize as _);
        }
    }
}
