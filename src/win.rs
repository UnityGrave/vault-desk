//! The few things that need Windows itself. On Linux these do nothing, apart from the window level.
#[cfg(windows)]
pub use os::*;
#[cfg(not(windows))]
pub use other::*;

#[cfg(windows)]
mod os {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use slint::winit_030::{winit, WinitWindowAccessor};
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::System::Registry::*;
    use windows_sys::Win32::System::Threading::*;
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
    static WIDGET: AtomicIsize = AtomicIsize::new(0);
    static ON_DESKTOP: AtomicBool = AtomicBool::new(false);
    /// True while the desktop itself is in front, such as after Win+D.
    static DESKTOP_UP: AtomicBool = AtomicBool::new(false);

    fn hwnd(w: &slint::Window) -> Option<HWND> {
        w.with_winit_window(|w: &winit::window::Window| match w.window_handle().ok()?.as_raw() { RawWindowHandle::Win32(h) => Some(h.hwnd.get() as HWND), _ => None }).flatten()
    }

    /// Keeps the widget behind every other window, whatever is clicked.
    unsafe extern "system" fn stay_low(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        if msg == WM_WINDOWPOSCHANGING && ON_DESKTOP.load(Relaxed) && !DESKTOP_UP.load(Relaxed) {
            let p = &mut *(l as *mut WINDOWPOS);
            p.hwndInsertAfter = HWND_BOTTOM;
            p.flags &= !SWP_NOZORDER;
        }
        DefSubclassProc(h, msg, w, l)
    }
    /// Win+D lifts the desktop above every window. The widget follows it up, then goes back down.
    unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
        let me = WIDGET.load(Relaxed) as HWND;
        if me.is_null() || h == me || !ON_DESKTOP.load(Relaxed) { return; }
        let mut b = [0u16; 32];
        let n = GetClassNameW(h, b.as_mut_ptr(), 32).max(0) as usize;
        let up = matches!(String::from_utf16_lossy(&b[..n]).as_str(), "Progman" | "WorkerW");
        if up == DESKTOP_UP.swap(up, Relaxed) { return; }
        let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        SetWindowPos(me, if up { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, f);
        if !up { SetWindowPos(me, HWND_BOTTOM, 0, 0, 0, 0, f); }
    }

    pub fn style_widget(w: &slint::Window, place: i32, opacity: i32) {
        let Some(h) = hwnd(w) else { return };
        // SAFETY: `h` is this process's own live window, and the calls run on the thread that made it.
        unsafe {
            if WIDGET.swap(h as isize, Relaxed) != h as isize {
                SetWindowSubclass(h, Some(stay_low), 1, 0);
                SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, std::ptr::null_mut(), Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT);
                let round: u32 = 2; // Windows 11 rounds the corners itself; Windows 10 ignores this
                DwmSetWindowAttribute(h, 33, &round as *const u32 as *const _, 4);
            }
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
            SetLayeredWindowAttributes(h, 0, (opacity.clamp(40, 100) * 255 / 100) as u8, LWA_ALPHA);
            ON_DESKTOP.store(place == 0, Relaxed);
            DESKTOP_UP.store(false, Relaxed);
            let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            if place != 2 { SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, f); }
            if place == 0 { SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, f); }
        }
    }
    pub fn to_front(w: &slint::Window) { if let Some(h) = hwnd(w) { unsafe { if IsIconic(h) != 0 { ShowWindow(h, SW_RESTORE); } SetForegroundWindow(h); } } }

    /// The part of the main screen that the taskbar leaves free: left, top, right, bottom.
    pub fn work_area() -> Option<(i32, i32, i32, i32)> {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        (unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r as *mut RECT as *mut _, 0) } != 0).then_some((r.left, r.top, r.right, r.bottom))
    }

    pub fn open(target: &str) { unsafe { ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(target).as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL); } }

    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    pub fn autostart() -> bool {
        unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("VaultDesk").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) == 0 }
    }
    pub fn set_autostart(on: bool) {
        let Ok(exe) = std::env::current_exe() else { return };
        let v = wide(&format!("\"{}\" --startup", exe.display()));
        unsafe {
            if on { RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("VaultDesk").as_ptr(), REG_SZ, v.as_ptr() as *const _, (v.len() * 2) as u32); }
            else { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("VaultDesk").as_ptr()); }
        }
    }

    /// False when Vault Desk already runs; that one is then asked to show its dashboard.
    pub fn only_one(show: impl Fn() + Send + 'static) -> bool {
        unsafe {
            let ev = CreateEventW(std::ptr::null(), 0, 0, wide("Local\\VaultDeskShow").as_ptr());
            CreateMutexW(std::ptr::null(), 0, wide("Local\\VaultDeskOnly").as_ptr()); // held until the process ends
            if GetLastError() == ERROR_ALREADY_EXISTS { SetEvent(ev); return false; }
            let ev = ev as isize;
            std::thread::spawn(move || while WaitForSingleObject(ev as HANDLE, INFINITE) == WAIT_OBJECT_0 { show(); });
        }
        true
    }
}

#[cfg(not(windows))]
mod other {
    pub fn style_widget(_: &slint::Window, _: i32, _: i32) {}
    pub fn to_front(_: &slint::Window) {}
    pub fn work_area() -> Option<(i32, i32, i32, i32)> { None }
    pub fn open(t: &str) { eprintln!("would open {t}"); }
    pub fn autostart() -> bool { false }
    pub fn set_autostart(_: bool) {}
    pub fn only_one(_: impl Fn() + Send + 'static) -> bool { true }
}
