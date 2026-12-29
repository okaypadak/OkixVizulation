#[cfg(target_os = "windows")]
mod win32 {
    use std::ffi::c_void;

    type HWND = *mut c_void;
    type HMONITOR = *mut c_void;
    type BOOL = i32;

    const GWL_STYLE: i32 = -16;
    const WS_POPUP: isize = 0x8000_0000_u32 as isize;
    const WS_VISIBLE: isize = 0x1000_0000_u32 as isize;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const SWP_NOOWNERZORDER: u32 = 0x0200;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MONITORINFO {
        cb_size: u32,
        rc_monitor: RECT,
        rc_work: RECT,
        dw_flags: u32,
    }

    extern "system" {
        fn GetActiveWindow() -> HWND;
        fn GetForegroundWindow() -> HWND;
        fn GetWindowLongPtrW(h_wnd: HWND, n_index: i32) -> isize;
        fn SetWindowLongPtrW(h_wnd: HWND, n_index: i32, dw_new_long: isize) -> isize;
        fn GetWindowRect(h_wnd: HWND, lp_rect: *mut RECT) -> BOOL;
        fn SetWindowPos(
            h_wnd: HWND,
            h_wnd_insert_after: HWND,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> BOOL;
        fn MonitorFromWindow(h_wnd: HWND, dw_flags: u32) -> HMONITOR;
        fn GetMonitorInfoW(h_monitor: HMONITOR, lpmi: *mut MONITORINFO) -> BOOL;
    }

    pub struct FullscreenState {
        is_fullscreen: bool,
        saved_style: isize,
        saved_rect: RECT,
    }

    impl FullscreenState {
        pub fn new() -> Self {
            Self {
                is_fullscreen: false,
                saved_style: 0,
                saved_rect: RECT::default(),
            }
        }

        pub fn is_fullscreen(&self) -> bool {
            self.is_fullscreen
        }

        pub fn set(&mut self, enable: bool) {
            if enable == self.is_fullscreen {
                return;
            }
            unsafe {
                let mut hwnd = GetActiveWindow();
                if hwnd.is_null() {
                    hwnd = GetForegroundWindow();
                }
                if hwnd.is_null() {
                    macroquad::window::set_fullscreen(enable);
                    self.is_fullscreen = enable;
                    return;
                }

                if enable {
                    self.saved_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                    let mut rect = RECT::default();
                    if GetWindowRect(hwnd, &mut rect) != 0 {
                        self.saved_rect = rect;
                    }

                    let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                    let mut mi = MONITORINFO {
                        cb_size: std::mem::size_of::<MONITORINFO>() as u32,
                        rc_monitor: RECT::default(),
                        rc_work: RECT::default(),
                        dw_flags: 0,
                    };

                    if GetMonitorInfoW(hmon, &mut mi) != 0 {
                        let m = mi.rc_monitor;
                        SetWindowLongPtrW(hwnd, GWL_STYLE, WS_POPUP | WS_VISIBLE);
                        SetWindowPos(
                            hwnd,
                            std::ptr::null_mut(),
                            m.left,
                            m.top,
                            m.right - m.left,
                            m.bottom - m.top,
                            SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
                        );
                        self.is_fullscreen = true;
                        return;
                    }
                } else {
                    if self.saved_style != 0 {
                        SetWindowLongPtrW(hwnd, GWL_STYLE, self.saved_style);
                    }
                    let r = self.saved_rect;
                    let w = (r.right - r.left).max(400);
                    let h = (r.bottom - r.top).max(300);
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        r.left,
                        r.top,
                        w,
                        h,
                        SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
                    );
                    self.is_fullscreen = false;
                    return;
                }
            }
            macroquad::window::set_fullscreen(enable);
            self.is_fullscreen = enable;
        }

        pub fn toggle(&mut self) -> bool {
            let next = !self.is_fullscreen;
            self.set(next);
            self.is_fullscreen
        }
    }
}

#[cfg(target_os = "windows")]
pub use win32::FullscreenState;

#[cfg(not(target_os = "windows"))]
pub struct FullscreenState {
    is_fullscreen: bool,
}

#[cfg(not(target_os = "windows"))]
impl FullscreenState {
    pub fn new() -> Self {
        Self {
            is_fullscreen: false,
        }
    }

    pub fn is_fullscreen(&self) -> bool {
        self.is_fullscreen
    }

    pub fn set(&mut self, enable: bool) {
        self.is_fullscreen = enable;
        macroquad::window::set_fullscreen(enable);
    }

    pub fn toggle(&mut self) -> bool {
        let next = !self.is_fullscreen;
        self.set(next);
        self.is_fullscreen
    }
}
