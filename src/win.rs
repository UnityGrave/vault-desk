//! The few things that need Windows itself. On Linux these do nothing, apart from the window level.
#[cfg(windows)]
pub use os::*;
#[cfg(not(windows))]
pub use other::*;

#[cfg(windows)]
mod os {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use slint::winit_030::{winit, WinitWindowAccessor};
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering::Relaxed};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::System::Registry::*;
    use windows_sys::Win32::System::Threading::*;
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
    /// The widget, the panel beside it and the dashboard, when that sits on the desktop too.
    static MINE: [AtomicIsize; 3] = [const { AtomicIsize::new(0) }; 3];
    /// Which of them was opened last. It stands above the other two.
    static LAST: AtomicUsize = AtomicUsize::new(0);
    /// The widget lives on the desktop, behind every other window.
    static ON_DESKTOP: AtomicBool = AtomicBool::new(false);
    /// The panel is open and in use, so both windows stand in front until another app is picked.
    static IN_FRONT: AtomicBool = AtomicBool::new(false);
    /// True while this app itself moves a window up or down.
    static OURS: AtomicBool = AtomicBool::new(false);
    /// Quick looks that are left, and the time between two looks.
    static LOOKS: AtomicIsize = AtomicIsize::new(0);
    static PACE: AtomicUsize = AtomicUsize::new(0);
    /// The window that was in front at the last look.
    static FRONT: AtomicIsize = AtomicIsize::new(0);
    /// A window nobody sees, at the very bottom. When the desktop stands above it, Show desktop is on.
    static FLOOR: AtomicIsize = AtomicIsize::new(0);
    static HOST: AtomicIsize = AtomicIsize::new(0);
    const STILL: SET_WINDOW_POS_FLAGS = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;

    fn hwnd(w: &slint::Window) -> Option<HWND> {
        w.with_winit_window(|w: &winit::window::Window| match w.window_handle().ok()?.as_raw() { RawWindowHandle::Win32(h) => Some(h.hwnd.get() as HWND), _ => None }).flatten()
    }
    fn mine(h: HWND) -> bool { !h.is_null() && MINE.iter().any(|m| m.load(Relaxed) == h as isize) }
    fn all() -> impl Iterator<Item = HWND> { let l = LAST.load(Relaxed); (0..3).filter(move |n| *n != l).chain([l]).map(|n| MINE[n].load(Relaxed) as HWND).filter(|h| !h.is_null()) }

    // SAFETY, for all that follows: window handles are only numbers to Windows. A call with one that is gone fails and changes nothing.
    // Everything runs on the thread that made the windows.

    /// The window that holds the desktop's icons. A restart of Explorer makes a new one.
    unsafe fn desktop() -> HWND {
        let icons = wide("SHELLDLL_DefView");
        let has = |h: HWND| !h.is_null() && !FindWindowExW(h, std::ptr::null_mut(), icons.as_ptr(), std::ptr::null()).is_null();
        let old = HOST.load(Relaxed) as HWND;
        if has(old) { return old; }
        let (progman, worker) = (FindWindowW(wide("Progman").as_ptr(), std::ptr::null()), wide("WorkerW"));
        let mut h = progman;
        if !has(h) {
            h = std::ptr::null_mut();
            loop { h = FindWindowExW(std::ptr::null_mut(), h, worker.as_ptr(), std::ptr::null()); if h.is_null() || has(h) { break; } }
        }
        let h = if h.is_null() { progman } else { h };
        HOST.store(h as isize, Relaxed); h
    }
    /// The place right above the desktop, wherever that is now: normally the lowest place there is, and after Show desktop
    /// a high one, because Windows then lifts the desktop over the other windows.
    unsafe fn above_desktop() -> HWND {
        let d = desktop();
        if d.is_null() { return HWND_BOTTOM; }
        let mut p = GetWindow(d, GW_HWNDPREV);
        while mine(p) { p = GetWindow(p, GW_HWNDPREV); }
        if p.is_null() { HWND_TOP } else { p }
    }
    unsafe fn sees(h: HWND) -> bool { IsWindowVisible(h) != 0 }
    /// Whether one of these windows is the first one to be seen above the desktop.
    unsafe fn in_place() -> bool {
        let d = desktop();
        if d.is_null() { return true; }
        let (mut p, mut left) = (GetWindow(d, GW_HWNDPREV), all().filter(|h| sees(*h)).count());
        while left > 0 && !p.is_null() { if mine(p) { left -= sees(p) as usize; } else if sees(p) { return false; } p = GetWindow(p, GW_HWNDPREV); }
        left == 0
    }
    unsafe fn desktop_is_up() -> bool {
        let (floor, mut h) = (FLOOR.load(Relaxed) as HWND, desktop());
        for _ in 0..5000 { if h.is_null() { return false; } if h == floor { return true; } h = GetWindow(h, GW_HWNDNEXT); }
        false
    }
    /// One of these windows is behind the desktop, where nobody can see it.
    unsafe fn lost() -> bool {
        let mut h = desktop();
        for _ in 0..5000 { if h.is_null() { return false; } if mine(h) && sees(h) { return true; } h = GetWindow(h, GW_HWNDNEXT); }
        false
    }
    /// Puts the windows where they belong.
    unsafe fn settle() {
        if !ON_DESKTOP.load(Relaxed) { return; }
        OURS.store(true, Relaxed);
        #[cfg(feature = "testkit")] if !in_place() { println!("settle front={} up={} after={:?}", IN_FRONT.load(Relaxed), desktop_is_up(), above_desktop()); }
        for h in all() {
            // Show desktop may also shrink windows to the taskbar, where the widget has no button to bring it back.
            if IsIconic(h) != 0 { ShowWindow(h, SW_SHOWNOACTIVATE); }
        }
        if IN_FRONT.load(Relaxed) { for h in all() { SetWindowPos(h, HWND_TOP, 0, 0, 0, 0, STILL); } }
        else if !in_place() {
            for h in all() {
                if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 { SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, STILL); }
                SetWindowPos(h, above_desktop(), 0, 0, 0, 0, STILL);
            }
            // Never lost behind the desktop, whatever Windows made of that.
            if !in_place() && desktop_is_up() { for h in all() { SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, STILL); } }
        }
        OURS.store(false, Relaxed);
    }
    /// Windows moves the desktop a moment after it says so, and says nothing when it goes back down. So the place is looked
    /// at twice a second, and faster right after a change. A look only asks for the order of a few windows.
    unsafe fn watch(n: isize) { LOOKS.fetch_max(n, Relaxed); pace(150); }
    fn pace(ms: u64) {
        thread_local!(static CLOCK: slint::Timer = slint::Timer::default());
        if PACE.swap(ms as usize, Relaxed) == ms as usize { return; }
        CLOCK.with(|c| if ms > 0 { c.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(ms), || unsafe { look() }) } else { c.stop() });
    }
    unsafe fn look() {
        let h = GetForegroundWindow();
        if !h.is_null() && FRONT.swap(h as isize, Relaxed) != h as isize { came_to_front(h); }
        if !IN_FRONT.load(Relaxed) || lost() { settle(); }
        if LOOKS.load(Relaxed) > 0 { LOOKS.fetch_sub(1, Relaxed); } else { pace(if ON_DESKTOP.load(Relaxed) { 500 } else { 0 }); }
    }

    unsafe extern "system" fn own_rules(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        let low = ON_DESKTOP.load(Relaxed);
        match msg {
            // Whatever is clicked, the widget stays behind the other windows.
            WM_WINDOWPOSCHANGING if low && !IN_FRONT.load(Relaxed) && !OURS.load(Relaxed) => {
                let p = &mut *(l as *mut WINDOWPOS);
                if in_place() { p.flags |= SWP_NOZORDER; } else { p.hwndInsertAfter = above_desktop(); p.flags &= !SWP_NOZORDER; }
            }
            // Not in Alt+Tab, and not among the windows that Show desktop puts away.
            WM_STYLECHANGING => {
                let s = &mut *(l as *mut STYLESTRUCT);
                if w as i32 == GWL_STYLE { s.styleNew &= !WS_MINIMIZEBOX; }
                if w as i32 == GWL_EXSTYLE { s.styleNew |= WS_EX_LAYERED; if low { s.styleNew = (s.styleNew | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW; } }
            }
            WM_SYSCOMMAND if w as u32 & 0xfff0 == SC_MINIMIZE => return 0,
            _ => {}
        }
        DefSubclassProc(h, msg, w, l)
    }
    /// Another window came to the front.
    unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) { FRONT.store(h as isize, Relaxed); came_to_front(h); }
    unsafe fn came_to_front(h: HWND) {
        if !ON_DESKTOP.load(Relaxed) { return; }
        if mine(h) { if !MINE[1].load(Relaxed).eq(&0) && !IN_FRONT.swap(true, Relaxed) { settle(); } return; }
        let mut pid = 0; GetWindowThreadProcessId(h, &mut pid);
        if pid == GetCurrentProcessId() { return; }
        let mut b = [0u16; 64];
        let n = GetClassNameW(h, b.as_mut_ptr(), 64).max(0) as usize;
        // The taskbar, the tray, Start, search, Alt+Tab and their menus come and go over everything.
        const PASSING: [&str; 10] = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "NotifyIconOverflowWindow", "TopLevelWindowForOverflowXamlIsland", "XamlExplorerHostIslandWindow", "Windows.UI.Core.CoreWindow", "MultitaskingViewFrame", "ForegroundStaging", "#32768", "Xaml_WindowedPopupClass"];
        #[cfg(feature = "testkit")] println!("front {}", String::from_utf16_lossy(&b[..n]));
        if !PASSING.contains(&String::from_utf16_lossy(&b[..n]).as_str()) { IN_FRONT.store(false, Relaxed); }
        settle(); watch(10);
    }

    /// The panel is open: it stands in front of the other apps, and the widget with it. `false` sends both back to the desktop.
    pub fn opened(n: usize) { LAST.store(n, Relaxed); in_front(true); }
    pub fn in_front(on: bool) { IN_FRONT.store(on, Relaxed); unsafe { settle(); watch(4); } }
    /// The window closes. When neither the panel nor the dashboard is left, the widget goes back down.
    pub fn forget(n: usize) { MINE[n].store(0, Relaxed); if MINE[1].load(Relaxed) == 0 && MINE[2].load(Relaxed) == 0 { in_front(false); } }
    /// A look now and then, in case Windows moved the desktop without a word.
    pub fn check_place() { unsafe { if !IN_FRONT.load(Relaxed) || lost() { settle(); } } }
    /// `n` is 0 for the widget, 1 for its panel and 2 for the dashboard. Says whether the window was there yet.
    pub fn style_widget(w: &slint::Window, n: usize, place: i32, opacity: i32) -> bool {
        let Some(h) = hwnd(w) else { return false };
        unsafe {
            ON_DESKTOP.store(place == 0, Relaxed);
            if MINE[n].swap(h as isize, Relaxed) != h as isize {
                SetWindowSubclass(h, Some(own_rules), 1, 0);
                if FLOOR.load(Relaxed) == 0 {
                    SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, std::ptr::null_mut(), Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT);
                    let f = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, wide("STATIC").as_ptr(), wide("Vault Desk floor").as_ptr(), WS_POPUP | WS_DISABLED, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
                    SetWindowPos(f, HWND_BOTTOM, 0, 0, 0, 0, STILL); FLOOR.store(f as isize, Relaxed);
                }
                let round: u32 = 2; // Windows 11 rounds the corners itself; Windows 10 ignores this
                DwmSetWindowAttribute(h, 33, &round as *const u32 as *const _, 4);
            }
            // Setting the styles again lets the rules above look at them.
            SetWindowLongPtrW(h, GWL_STYLE, GetWindowLongPtrW(h, GWL_STYLE));
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            SetWindowLongPtrW(h, GWL_EXSTYLE, (if place == 0 { ex } else { ex & !WS_EX_TOOLWINDOW }) as isize);
            SetLayeredWindowAttributes(h, 0, (opacity.clamp(40, 100) * 255 / 100) as u8, LWA_ALPHA);
            match place { 0 => { settle(); watch(6); } 1 => { SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, STILL); } _ => { SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, STILL); } }
        }
        true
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
    pub fn style_widget(_: &slint::Window, _: usize, _: i32, _: i32) -> bool { true }
    pub fn forget(_: usize) {}
    pub fn opened(_: usize) {}
    pub fn in_front(_: bool) {}
    pub fn check_place() {}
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
