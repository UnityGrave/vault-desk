//! Keys live in Windows Credential Manager, under this Windows account. They are never written to a file,
//! the vault or a log, and Settings only ever shows whether one is there.
#[derive(Clone, Copy, PartialEq)]
pub enum Slot { Calendar(u8), Todoist, TodoistSign, Google, GoogleApp }
impl Slot { fn name(self) -> String { match self { Slot::Calendar(n) => format!("VaultDesk/google-calendar-{n}"), Slot::Todoist => "VaultDesk/todoist".into(), Slot::TodoistSign => "VaultDesk/todoist-sign-in".into(), Slot::Google => "VaultDesk/google-sign-in".into(), Slot::GoogleApp => "VaultDesk/google-client".into() } } }

#[cfg(windows)]
mod os {
    use windows_sys::Win32::Security::Credentials::*;
    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
    pub fn get(name: &str) -> Option<String> {
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `p` is only read after the call says it succeeded, and is freed once.
        unsafe {
            if CredReadW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 { return None; }
            let c = &*p;
            let v = if c.CredentialBlobSize == 0 { vec![] } else { std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec() };
            CredFree(p as *const _);
            String::from_utf8(v).ok().filter(|s| !s.is_empty())
        }
    }
    pub fn set(name: &str, v: &str) -> bool {
        let (mut n, mut u, mut b) = (wide(name), wide("VaultDesk"), v.as_bytes().to_vec());
        // SAFETY: a zeroed CREDENTIALW is valid, and every pointer in it outlives the call.
        unsafe {
            let mut c: CREDENTIALW = std::mem::zeroed();
            c.Type = CRED_TYPE_GENERIC; c.TargetName = n.as_mut_ptr(); c.UserName = u.as_mut_ptr();
            c.CredentialBlob = b.as_mut_ptr(); c.CredentialBlobSize = b.len() as u32; c.Persist = CRED_PERSIST_LOCAL_MACHINE;
            CredWriteW(&c, 0) != 0
        }
    }
    pub fn del(name: &str) { unsafe { CredDeleteW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0); } }
}
/// Linux is only for development here: kept in memory and gone when the app closes.
#[cfg(not(windows))]
mod os {
    use std::{collections::HashMap, sync::Mutex};
    static M: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    pub fn get(n: &str) -> Option<String> { M.lock().unwrap().as_ref().and_then(|m| m.get(n).cloned()).or_else(|| stand_in(n)) }
    /// With a stand-in server there is something to connect to from the start.
    fn stand_in(n: &str) -> Option<String> {
        // A sign-in made with version 0.4, which could only read.
        if cfg!(feature = "testkit") && n.contains("todoist-sign-in") && std::env::var_os("VAULTDESK_OLD").is_some() { return Some(r#"{"id":"tdd_1","secret":"sss","refresh":"tr0","access":"ta0","until":4102444800,"scope":"data:read"}"#.into()); }
        (cfg!(feature = "testkit") && std::env::var_os("VAULTDESK_NET").is_some() && !n.contains("sign-in") && !n.contains("client")).then(|| if n.contains("todoist") { "0123456789abcdef0123456789abcdef01234567".into() } else { "https://calendar.google.com/calendar/ical/test/private-0000/basic.ics".into() })
    }
    pub fn set(n: &str, v: &str) -> bool { M.lock().unwrap().get_or_insert_with(HashMap::new).insert(n.into(), v.into()); true }
    pub fn del(n: &str) { if let Some(m) = M.lock().unwrap().as_mut() { m.remove(n); } }
}
pub fn get(s: Slot) -> Option<String> { os::get(&s.name()) }
pub fn set(s: Slot, v: &str) -> bool { os::set(&s.name(), v) }
pub fn delete(s: Slot) { os::del(&s.name()) }
