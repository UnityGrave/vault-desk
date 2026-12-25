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
    /// The widget and the panel beside it.
    static MINE: [AtomicIsize; 2] = [const { AtomicIsize::new(0) }; 2];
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
    /// Win+D lifts the desktop above every window. The widget and its panel follow it up, then go back down.
    unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
        if MINE.iter().any(|m| m.load(Relaxed) == h as isize) || !ON_DESKTOP.load(Relaxed) { return; }
        let mut b = [0u16; 32];
        let n = GetClassNameW(h, b.as_mut_ptr(), 32).max(0) as usize;
        let up = matches!(String::from_utf16_lossy(&b[..n]).as_str(), "Progman" | "WorkerW");
        if up == DESKTOP_UP.swap(up, Relaxed) { return; }
        let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        for me in MINE.iter().map(|m| m.load(Relaxed) as HWND).filter(|m| !m.is_null()) {
            SetWindowPos(me, if up { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, f);
            if !up { SetWindowPos(me, HWND_BOTTOM, 0, 0, 0, 0, f); }
        }
    }

    pub fn forget_panel() { MINE[1].store(0, Relaxed); }
    /// `n` is 0 for the widget and 1 for its panel.
    pub fn style_widget(w: &slint::Window, n: usize, place: i32, opacity: i32) {
        let Some(h) = hwnd(w) else { return };
        // SAFETY: `h` is this process's own live window, and the calls run on the thread that made it.
        unsafe {
            if MINE[n].swap(h as isize, Relaxed) != h as isize {
                SetWindowSubclass(h, Some(stay_low), 1, 0);
                if n == 0 { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, std::ptr::null_mut(), Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT); }
                let round: u32 = 2; // Windows 11 rounds the corners itself; Windows 10 ignores this
                DwmSetWindowAttribute(h, 33, &round as *const u32 as *const _, 4);
            }
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
            SetLayeredWindowAttributes(h, 0, (opacity.clamp(40, 100) * 255 / 100) as u8, LWA_ALPHA);
            ON_DESKTOP.store(place == 0, Relaxed);
            let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            // After Win+D the desktop covers everything that isn't on top, so a change made then keeps the window up.
            if place == 0 && DESKTOP_UP.load(Relaxed) { SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, f); return; }
            if place != 0 { DESKTOP_UP.store(false, Relaxed); }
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

    /// The same for the screen that a window is on.
    pub fn area_of(w: &slint::Window) -> Option<(i32, i32, i32, i32)> {
        use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        // SAFETY: `h` is this process's own live window and `m` says its own size.
        unsafe {
            let mut m: MONITORINFO = std::mem::zeroed();
            m.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            (GetMonitorInfoW(MonitorFromWindow(hwnd(w)?, MONITOR_DEFAULTTONEAREST), &mut m) != 0).then_some((m.rcWork.left, m.rcWork.top, m.rcWork.right, m.rcWork.bottom)).or_else(work_area)
        }
    }

    pub fn open(target: &str) { unsafe { ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(target).as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL); } }

    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    pub fn autostart() -> bool {
        unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("VaultDesk").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) == 0 }
    }
    pub fn set_autostart(on: bool) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|_| "Windows didn't say where the app is.")?;
        // Opened from inside the zip, the app runs from a folder that Windows empties.
        if on && exe.starts_with(std::env::temp_dir()) { return Err("Move VaultDesk.exe out of the zip first, to a folder where it can stay. Then open it from there and switch this on.".into()); }
        let v = wide(&format!("\"{}\" --startup", exe.display()));
        unsafe {
            if on { if RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("VaultDesk").as_ptr(), REG_SZ, v.as_ptr() as *const _, (v.len() * 2) as u32) != 0 { return Err("Windows wouldn't save that.".into()); } }
            else { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("VaultDesk").as_ptr()); }
        }
        Ok(())
    }

    /// Windows' own window for choosing a file. It waits for the answer, so it runs on a thread of its own.
    pub fn pick_json() -> Option<std::path::PathBuf> {
        use windows_sys::Win32::UI::Controls::Dialogs::*;
        let (mut file, filter, title) = ([0u16; 1024], wide("Client file (*.json)\0*.json\0"), wide("Choose the client file from Google Cloud"));
        // SAFETY: a zeroed OPENFILENAMEW is valid once it knows its size, and every pointer in it outlives the call.
        unsafe {
            let mut o: OPENFILENAMEW = std::mem::zeroed();
            o.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
            o.lpstrFilter = filter.as_ptr(); o.lpstrTitle = title.as_ptr(); o.lpstrFile = file.as_mut_ptr(); o.nMaxFile = file.len() as u32;
            o.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
            if GetOpenFileNameW(&mut o) == 0 { return None; }
        }
        let n = file.iter().position(|c| *c == 0)?;
        Some(String::from_utf16_lossy(&file[..n]).into())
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
    pub fn style_widget(_: &slint::Window, _: usize, _: i32, _: i32) {}
    pub fn forget_panel() {}
    pub fn area_of(w: &slint::Window) -> Option<(i32, i32, i32, i32)> {
        use slint::winit_030::{winit, WinitWindowAccessor};
        w.with_winit_window(|w: &winit::window::Window| w.current_monitor().map(|m| { let (p, z) = (m.position(), m.size()); (p.x, p.y, p.x + z.width as i32, p.y + z.height as i32) })).flatten()
    }
    pub fn to_front(_: &slint::Window) {}
    pub fn work_area() -> Option<(i32, i32, i32, i32)> { cfg!(feature = "testkit").then_some((0, 0, 2560, 1392)) }
    pub fn open(t: &str) { eprintln!("would open {t}"); }
    pub fn autostart() -> bool { false }
    pub fn set_autostart(_: bool) -> Result<(), String> { Ok(()) }
    pub fn pick_json() -> Option<std::path::PathBuf> { std::env::var_os("VAULTDESK_PICK").map(Into::into) }
    pub fn only_one(_: impl Fn() + Send + 'static) -> bool { true }
}
