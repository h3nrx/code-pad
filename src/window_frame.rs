//! Our own window frame: Windows draws no title bar, but should still give the
//! window rounded corners and a drop shadow (Windows 11).

#[cfg(windows)]
pub fn style(handle: &dyn raw_window_handle::HasWindowHandle) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::UI::Controls::MARGINS;

    let Ok(handle) = handle.window_handle() else { return };
    let raw_window_handle::RawWindowHandle::Win32(win) = handle.as_raw() else { return };
    let hwnd = win.hwnd.get() as HWND;
    let corner = DWMWCP_ROUND;
    // A one pixel "glass" margin is enough for Windows to draw the shadow.
    let margins = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 };
    // SAFETY: plain DWM calls on our own window with pointers to locals.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&corner) as u32,
        );
        DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
    set_icons(hwnd);
}

/// Hands Windows the icon from the .exe (see build.rs) at exactly the sizes
/// it uses for the taskbar and the window, so it never has to scale one
/// large picture down (which makes it look blurry and distorted).
#[cfg(windows)]
fn set_icons(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SM_CXICON, SM_CXSMICON,
        SendMessageW, WM_SETICON,
    };
    // SAFETY: loads icon resource 1 of our own module and gives it to our own window.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let size = GetSystemMetrics(metric);
            let icon = LoadImageW(module, 1 as _, IMAGE_ICON, size, size, LR_DEFAULTCOLOR);
            if !icon.is_null() {
                SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize);
            }
        }
    }
}

#[cfg(not(windows))]
pub fn style(_handle: &dyn raw_window_handle::HasWindowHandle) {}
