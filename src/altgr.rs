//! Workaround for AltGr typing on Windows.
//!
//! Windows lets you type AltGr characters (`{ [ ] } \ @ ~ |` on German layouts)
//! with Ctrl + left Alt as well. egui-winit drops any text typed while Ctrl is held
//! (to ignore shortcuts), so those characters would get lost. We listen to the
//! window's `WM_CHAR` messages ourselves and hand them back to egui as text.

#[cfg(windows)]
mod imp {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_LMENU, VK_RMENU};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CallWindowProcW, GWLP_WNDPROC, SetWindowLongPtrW, WM_CHAR, WNDPROC};

    static PENDING: Mutex<String> = Mutex::new(String::new());
    static ORIGINAL_PROC: AtomicIsize = AtomicIsize::new(0);

    unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == WM_CHAR {
            // A real AltGr key (right Alt) already works in egui-winit; only Ctrl + *left* Alt,
            // which Windows also accepts as AltGr, gets its text dropped.
            // SAFETY: plain Win32 calls without pointers.
            let (ctrl, left_alt, right_alt) = unsafe {
                (
                    GetKeyState(VK_CONTROL as i32) < 0,
                    GetKeyState(VK_LMENU as i32) < 0,
                    GetKeyState(VK_RMENU as i32) < 0,
                )
            };
            if ctrl
                && left_alt
                && !right_alt
                && let Some(c) = char::from_u32(wparam as u32)
                && !c.is_control()
                && let Ok(mut pending) = PENDING.lock()
            {
                pending.push(c);
            }
        }
        // SAFETY: ORIGINAL_PROC holds the window procedure we replaced in `install`.
        unsafe {
            let original: WNDPROC = std::mem::transmute(ORIGINAL_PROC.load(Ordering::Relaxed));
            CallWindowProcW(original, hwnd, msg, wparam, lparam)
        }
    }

    pub fn install(handle: &dyn raw_window_handle::HasWindowHandle) {
        let Ok(handle) = handle.window_handle() else { return };
        let raw_window_handle::RawWindowHandle::Win32(win) = handle.as_raw() else { return };
        let hwnd = win.hwnd.get() as HWND;
        // SAFETY: we chain to the previous window procedure for every message.
        let original = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, window_proc as *const () as isize) };
        ORIGINAL_PROC.store(original, Ordering::Relaxed);
    }

    pub fn take_text() -> String {
        PENDING.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default()
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn install(_handle: &dyn raw_window_handle::HasWindowHandle) {}
    pub fn take_text() -> String {
        String::new()
    }
}

pub use imp::{install, take_text};
