use anyhow::Result;
use raw_window_handle::HasWindowHandle;
#[cfg(any(target_os = "linux", windows))]
use raw_window_handle::RawWindowHandle;

pub struct Host {
    pub id: i64,
    last: [i32; 4],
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
}
#[cfg(target_os = "linux")]
#[link(name = "Xext")]
unsafe extern "C" {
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
