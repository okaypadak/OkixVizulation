use std::cell::Cell;
use std::ptr::{null, null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

const CALLBACK: u32 = WM_APP + 35;
const SHOW: u32 = WM_APP + 36;
const OWNER: *const u16 = w!("PulseVisualizer.Tray.1");
const OPEN: i32 = 1;
const EXIT: i32 = 2;

// Both message pumps run on the same thread. Never borrow the application
// across a native callback (TrackPopupMenu runs a nested message loop).
thread_local! {
    static ACTION: Cell<i32> = const { Cell::new(0) };
    static RESTART: Cell<u32> = const { Cell::new(0) };
    static ICON: Cell<HICON> = const { Cell::new(null_mut()) };
}

unsafe fn notify(hwnd: HWND, operation: u32) -> bool {
    let mut data: NOTIFYICONDATAW = std::mem::zeroed();
    data.cbSize = std::mem::size_of_val(&data) as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = CALLBACK;
    data.hIcon = ICON.get();
    for (dst, ch) in data
        .szTip
        .iter_mut()
        .zip("Pulse Music Visualizer".encode_utf16())
    {
        *dst = ch;
    }
    Shell_NotifyIconW(operation, &data) != 0
}

unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == SHOW || (msg == CALLBACK && lp as u32 == WM_LBUTTONUP) {
        ACTION.set(OPEN);
    } else if msg == CALLBACK && lp as u32 == WM_RBUTTONUP {
        let menu = CreatePopupMenu();
        if !menu.is_null() {
            AppendMenuW(menu, MF_STRING, OPEN as usize, w!("Pulse'u aç"));
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, EXIT as usize, w!("Çıkış"));
            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                hwnd,
                null(),
            );
            DestroyMenu(menu);
            PostMessageW(hwnd, WM_NULL, 0, 0);
            if cmd != 0 {
                ACTION.set(cmd);
            }
        }
    } else if msg != 0 && msg == RESTART.get() {
        if !notify(hwnd, NIM_ADD) {
            ACTION.set(OPEN);
        }
    } else if msg == WM_CLOSE {
        ACTION.set(EXIT);
    } else {
        return DefSubclassProc(hwnd, msg, wp, lp);
    }
    0
}

unsafe extern "system" fn find_window(hwnd: HWND, result: LPARAM) -> i32 {
    let mut name = [0u16; 32];
    let len = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32);
    if name[..len as usize]
        .iter()
        .copied()
        .eq("MINIQUADAPP".encode_utf16())
    {
        *(result as *mut HWND) = hwnd;
        return 0;
    }
    1
}

pub struct Tray {
    owner: HWND,
    window: HWND,
}

impl Tray {
    pub fn start() -> Option<Self> {
        unsafe {
            let mut pixels = crate::icon::build_app_icon().medium;
            for pixel in pixels.chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
            let icon = CreateIcon(
                null_mut(),
                32,
                32,
                1,
                32,
                [0u8; 128].as_ptr(),
                pixels.as_ptr(),
            );
            if icon.is_null() {
                return None;
            }
            let owner = CreateWindowExW(
                0,
                w!("STATIC"),
                OWNER,
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            if owner.is_null() {
                DestroyIcon(icon);
                return None;
            }
            ICON.set(icon);
            RESTART.set(RegisterWindowMessageW(w!("TaskbarCreated")));
            let tray = Self {
                owner,
                window: null_mut(),
            };
            if SetWindowSubclass(owner, Some(callback), 1, 0) == 0 || !notify(owner, NIM_ADD) {
                return None;
            }
            Some(tray)
        }
    }

    // At login, wait for an explicit Open before initializing graphics or audio.
    pub fn wait_for_open(&self) -> bool {
        unsafe {
            let mut msg = std::mem::zeroed();
            while ACTION.get() == 0 {
                if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                    return false;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            ACTION.replace(0) == OPEN
        }
    }

    pub fn attach(&mut self) {
        unsafe {
            EnumThreadWindows(
                GetCurrentThreadId(),
                Some(find_window),
                &mut self.window as *mut HWND as LPARAM,
            );
            if !self.window.is_null() {
                macroquad::prelude::prevent_quit();
            }
        }
    }

    pub fn update(&self, recording: bool) -> State {
        unsafe {
            match ACTION.replace(0) {
                EXIT => return State::Exit,
                OPEN if !self.window.is_null() => {
                    ShowWindow(
                        self.window,
                        if IsIconic(self.window) != 0 {
                            SW_RESTORE
                        } else {
                            SW_SHOW
                        },
                    );
                    SetForegroundWindow(self.window);
                    return State::Opened;
                }
                _ => {}
            }
            if !self.window.is_null() && macroquad::prelude::is_quit_requested() {
                ShowWindow(self.window, SW_HIDE);
            }
            if !recording && !self.window.is_null() && IsWindowVisible(self.window) == 0 {
                MsgWaitForMultipleObjectsEx(0, null(), 500, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                return State::Idle;
            }
            State::Visible
        }
    }
}

pub enum State {
    Visible,
    Opened,
    Idle,
    Exit,
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            notify(self.owner, NIM_DELETE);
            RemoveWindowSubclass(self.owner, Some(callback), 1);
            DestroyWindow(self.owner);
            DestroyIcon(ICON.replace(null_mut()));
        }
    }
}

pub fn activate_existing(start_hidden: bool) -> bool {
    unsafe {
        let hwnd = FindWindowW(w!("STATIC"), OWNER);
        !hwnd.is_null() && (start_hidden || PostMessageW(hwnd, SHOW, 0, 0) != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Uses the interactive Windows notification area"]
    fn tray_open_exit_and_cleanup() {
        let tray = Tray::start().expect("notification icon");
        let hwnd = tray.owner;
        unsafe {
            assert_eq!(IsWindowVisible(hwnd), 0);
            assert_ne!(PostMessageW(hwnd, CALLBACK, 1, WM_LBUTTONUP as LPARAM), 0);
            assert!(tray.wait_for_open());
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
            assert!(matches!(tray.update(false), State::Exit));
            drop(tray);
            assert_eq!(IsWindow(hwnd), 0);
        }
    }
}
