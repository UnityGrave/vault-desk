//! Signing in with Google and Todoist in your own browser. The app never sees a password: each service asks for it on its
//! own page, then sends a one-time code to an address on this PC. What comes back stays in Windows Credential Manager.
//! Google is asked for reading only. Todoist is asked for reading and changing, and not for deleting.
use crate::net::{agent, swap, why};
use crate::secret::{self, Slot};
use ring::{digest, rand::{SecureRandom, SystemRandom}};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::{atomic::{AtomicU64, Ordering::Relaxed}, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const G_AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const G_TOKEN: &str = "https://oauth2.googleapis.com/token";
const G_REVOKE: &str = "https://oauth2.googleapis.com/revoke";
const G_CAL: &str = "https://www.googleapis.com/auth/calendar.readonly";
const G_TASKS: &str = "https://www.googleapis.com/auth/tasks.readonly";
const T_REGISTER: &str = "https://api.todoist.com/oauth/register";
const T_AUTH: &str = "https://app.todoist.com/oauth/authorize";
const T_SCOPE: &str = "data:read_write";
const T_TOKEN: &str = "https://api.todoist.com/oauth/access_token";

/// Which sign-in is the latest. An older one that still waits stops by itself.
static TURN: AtomicU64 = AtomicU64::new(0);
pub fn cancel() { TURN.fetch_add(1, Relaxed); }

fn b64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() { s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char); }
    }
    s
}
fn random() -> Result<String, String> { let mut b = [0u8; 32]; SystemRandom::new().fill(&mut b).map_err(|_| "Windows gave no random number.")?; Ok(b64(&b)) }
fn enc(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
fn dec(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok())) { (b'%', Some(x)) => { out.push(x); i += 3; } (b'+', _) => { out.push(b' '); i += 1; } (c, _) => { out.push(c); i += 1; } }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn query(pairs: &[(&str, &str)]) -> String { pairs.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&") }
fn secs() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

/// What the browser brought back: `None` when the request isn't the answer to this sign-in.
pub fn answer(line: &str, state: &str) -> Option<Result<String, String>> {
    let target = line.strip_prefix("GET ")?.split(' ').next()?;
    let q = target.split_once('?')?.1;
    let get = |k: &str| q.split('&').find_map(|p| p.split_once('=').filter(|x| x.0 == k)).map(|x| dec(x.1));
    if get("state")? != state { return None; }
    if let Some(e) = get("error") { return Some(Err(if e == "access_denied" { "The sign-in was cancelled in the browser.".into() } else { "The sign-in didn't go through in the browser.".into() })); }
    get("code").filter(|c| !c.is_empty()).map(Ok)
}
/// Waits up to five minutes for the browser to come back. It listens on this PC only, never on the network.
fn wait(l: &TcpListener, state: &str, turn: u64) -> Result<String, String> {
    l.set_nonblocking(true).map_err(|_| "This PC wouldn't open a port for the sign-in.")?;
    let end = Instant::now() + Duration::from_secs(300);
    while Instant::now() < end {
        if TURN.load(Relaxed) != turn { return Err(String::new()); }
        let Ok((mut c, _)) = l.accept() else { std::thread::sleep(Duration::from_millis(120)); continue };
        let _ = c.set_nonblocking(false); let _ = c.set_read_timeout(Some(Duration::from_secs(2)));
        let (mut b, mut n) = ([0u8; 8192], 0);
        while n < b.len() && !b[..n].contains(&b'\n') { match c.read(&mut b[n..]) { Ok(0) | Err(_) => break, Ok(k) => n += k } }
        let line = String::from_utf8_lossy(&b[..n]).lines().next().unwrap_or("").to_string();
        let r = answer(&line, state);
        let (status, text) = match &r { Some(Ok(_)) => ("200 OK", "Signed in. You can close this tab and go back to Vault Desk."), Some(Err(_)) => ("200 OK", "Nothing was connected. You can close this tab."), None => ("404 Not Found", "Nothing here.") };
        let page = format!("<!doctype html><meta charset=utf-8><title>Vault Desk</title><body style=\"font:18px/1.5 system-ui;background:#1a1335;color:#ece7f6;display:grid;place-items:center;height:90vh\"><p>{text}</p>");
        let _ = write!(c, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}", page.len());
        let _ = c.flush();
        if let Some(r) = r { return r; }
    }
    Err("The sign-in took longer than 5 minutes. Press the button to start again.".into())
}
fn browse(url: String) { let _ = slint::invoke_from_event_loop(move || crate::win::open(&url)); }
fn port() -> Result<(TcpListener, u16), String> {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| "This PC wouldn't open a port for the sign-in.")?;
    let p = l.local_addr().map_err(|_| "This PC wouldn't open a port for the sign-in.")?.port();
    Ok((l, p))
}
/// Posts a form and gives the answer, also when the service says no.
fn post(url: &str, who: &str, form: &[(&str, &str)]) -> Result<(u16, Value), String> {
    let r = agent(false).post(swap(url)).send_form(form.iter().copied()).map_err(|e| why(e, who))?;
    let code = r.status().as_u16();
    let body = r.into_body().into_with_config().limit(200_000).read_to_string().map_err(|e| why(e, who))?;
    Ok((code, serde_json::from_str(&body).unwrap_or(Value::Null)))
}

// ---------- Google ----------
/// Reads the client file that Google Cloud gives for a desktop app.
pub fn google_file(src: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(src.trim_start_matches('\u{feff}').trim()).map_err(|_| "That isn't the client file. It is the JSON file that Google Cloud lets you download after you create the client.")?;
    if v.get("web").is_some() { return Err("That client is for a website. In Google Cloud, create one with the type Desktop app.".into()); }
    let (id, secret) = (v["installed"]["client_id"].as_str().unwrap_or(""), v["installed"]["client_secret"].as_str().unwrap_or(""));
    if !id.ends_with(".apps.googleusercontent.com") || id.contains(char::is_whitespace) { return Err("That file has no desktop client in it. In Google Cloud, create a client with the type Desktop app and download its JSON.".into()); }
    Ok(json!({ "id": id, "secret": secret }).to_string())
}
fn stored(s: Slot) -> Option<Value> { serde_json::from_str(&secret::get(s)?).ok() }
fn text<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }

static G_ACCESS: Mutex<Option<(String, u64)>> = Mutex::new(None);
pub fn google() -> Result<(), String> {
    let turn = TURN.fetch_add(1, Relaxed) + 1;
    let app = stored(Slot::GoogleApp).ok_or("Choose the client file first.")?;
    let (l, p) = port()?;
    let (back, state, verifier) = (format!("http://127.0.0.1:{p}"), random()?, random()?);
    let challenge = b64(digest::digest(&digest::SHA256, verifier.as_bytes()).as_ref());
    browse(swap(&format!("{G_AUTH}?{}", query(&[("client_id", text(&app, "id")), ("redirect_uri", &back), ("response_type", "code"), ("scope", &format!("{G_CAL} {G_TASKS}")), ("code_challenge", &challenge), ("code_challenge_method", "S256"), ("state", &state), ("access_type", "offline"), ("prompt", "consent")]))));
    let code = wait(&l, &state, turn)?;
    let (_, v) = post(G_TOKEN, "Google", &[("client_id", text(&app, "id")), ("client_secret", text(&app, "secret")), ("code", &code), ("code_verifier", &verifier), ("grant_type", "authorization_code"), ("redirect_uri", &back)])?;
    let refresh = text(&v, "refresh_token");
    if refresh.is_empty() { return Err(if text(&v, "error") == "invalid_client" { "Google doesn't know that client file any more. Choose a new one.".into() } else { "Google didn't finish the sign-in. Press the button to start again.".into() }); }
    if !text(&v, "scope").contains(G_CAL) { return Err("Google signed you in but didn't get your yes for the calendars. Sign in again and tick both boxes.".into()); }
    if !secret::set(Slot::Google, &json!({ "refresh": refresh }).to_string()) { return Err("Windows wouldn't store that sign-in.".into()); }
    *G_ACCESS.lock().unwrap() = Some((text(&v, "access_token").into(), secs() + v["expires_in"].as_u64().unwrap_or(3600)));
    Ok(())
}
/// A key that works for the next minutes. The lock makes a second caller wait instead of asking twice.
pub fn google_access() -> Result<String, String> {
    let mut a = G_ACCESS.lock().unwrap();
    if let Some((t, until)) = a.as_ref() { if *until > secs() + 120 { return Ok(t.clone()); } }
    let (app, me) = (stored(Slot::GoogleApp), stored(Slot::Google));
    let (Some(app), Some(me)) = (app, me) else { return Err("Sign in with Google again in Settings.".into()) };
    let (_, v) = post(G_TOKEN, "Google", &[("client_id", text(&app, "id")), ("client_secret", text(&app, "secret")), ("refresh_token", text(&me, "refresh")), ("grant_type", "refresh_token")])?;
    let t = text(&v, "access_token").to_string();
    if t.is_empty() { return Err(match text(&v, "error") { "invalid_grant" => "Google's sign-in has ended. Sign in again in Settings. Google ends it every 7 days while your app there is set to Testing.".into(), "invalid_client" | "deleted_client" => "Google doesn't know that client file any more. Choose a new one in Settings.".into(), _ => "Google can't be reached right now.".into() }); }
    *a = Some((t.clone(), secs() + v["expires_in"].as_u64().unwrap_or(3600)));
    Ok(t)
}
/// Forgets the sign-in here and tells Google to end it too. The client file stays, so signing in again is one press.
pub fn google_out() {
    let me = stored(Slot::Google); secret::delete(Slot::Google); *G_ACCESS.lock().unwrap() = None;
    if let Some(me) = me { std::thread::spawn(move || { let _ = post(G_REVOKE, "Google", &[("token", text(&me, "refresh"))]); }); }
}

// ---------- Todoist ----------
static T_LOCK: Mutex<()> = Mutex::new(());
fn keep_todoist(id: &str, sec: &str, old: &str, scope: &str, v: &Value) -> Result<String, String> {
    let t = text(v, "access_token").to_string();
    // Every refresh gives a new refresh key and spends the old one, so the new one is stored before anything else happens.
    let refresh = Some(text(v, "refresh_token")).filter(|r| !r.is_empty()).unwrap_or(old);
    let until = secs() + v["expires_in"].as_u64().unwrap_or(3600);
    if !secret::set(Slot::TodoistSign, &json!({ "id": id, "secret": sec, "refresh": refresh, "access": t, "until": until, "scope": scope }).to_string()) { return Err("Windows wouldn't store that sign-in.".into()); }
    Ok(t)
}
/// Todoist lets an app register itself, so there is nothing to set up first.
pub fn todoist() -> Result<(), String> {
    let turn = TURN.fetch_add(1, Relaxed) + 1;
    let (l, p) = port()?;
    let (back, state) = (format!("http://localhost:{p}/callback"), random()?);
    let r = agent(false).post(swap(T_REGISTER)).header("Content-Type", "application/json")
        .send(json!({ "client_name": "Vault Desk", "redirect_uris": [back], "scope": T_SCOPE, "grant_types": ["authorization_code", "refresh_token"], "response_types": ["code"], "token_endpoint_auth_method": "client_secret_post" }).to_string()).map_err(|e| why(e, "Todoist"))?;
    let v: Value = r.into_body().into_with_config().limit(200_000).read_to_string().ok().and_then(|b| serde_json::from_str(&b).ok()).unwrap_or(Value::Null);
    let (id, sec) = (text(&v, "client_id").to_string(), text(&v, "client_secret").to_string());
    if id.is_empty() { return Err("Todoist didn't let the app register. Try again in a few minutes, or use an API token.".into()); }
    browse(swap(&format!("{T_AUTH}?{}", query(&[("client_id", &id), ("scope", T_SCOPE), ("state", &state), ("redirect_uri", &back), ("response_type", "code")]))));
    let code = wait(&l, &state, turn)?;
    let (_, v) = post(T_TOKEN, "Todoist", &[("client_id", &id), ("client_secret", &sec), ("code", &code), ("grant_type", "authorization_code"), ("redirect_uri", &back)])?;
    if text(&v, "access_token").is_empty() { return Err("Todoist didn't finish the sign-in. Press the button to start again.".into()); }
    keep_todoist(&id, &sec, "", T_SCOPE, &v).map(|_| ())
}
/// The sign-in's key, or the API token when that was pasted instead.
pub fn todoist_access() -> Result<String, String> {
    let _one = T_LOCK.lock().unwrap();
    let Some(me) = stored(Slot::TodoistSign) else { return secret::get(Slot::Todoist).ok_or("Connect Todoist again in Settings.".into()) };
    if me["until"].as_u64().unwrap_or(0) > secs() + 120 { return Ok(text(&me, "access").into()); }
    let (_, v) = post(T_TOKEN, "Todoist", &[("client_id", text(&me, "id")), ("client_secret", text(&me, "secret")), ("grant_type", "refresh_token"), ("refresh_token", text(&me, "refresh"))])?;
    if text(&v, "access_token").is_empty() { return Err(match text(&v, "error") { "invalid_grant" | "invalid_client" => "Todoist's sign-in has ended. Sign in again in Settings.".into(), _ => "Todoist can't be reached right now.".into() }); }
    keep_todoist(text(&me, "id"), text(&me, "secret"), text(&me, "refresh"), text(&me, "scope"), &v)
}
/// A sign-in from before version 0.5 was for reading only. An API token can always do both.
pub fn todoist_writes() -> bool { match stored(Slot::TodoistSign) { Some(me) => text(&me, "scope") == T_SCOPE, None => secret::get(Slot::Todoist).is_some() } }
pub fn todoist_out() { secret::delete(Slot::TodoistSign); secret::delete(Slot::Todoist); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn only_the_answer_to_this_sign_in_counts() {
        assert_eq!(answer("GET /?state=abc&code=4%2F0Ab-c&scope=x HTTP/1.1", "abc"), Some(Ok("4/0Ab-c".into())));
        assert_eq!(answer("GET /callback?code=1&state=other HTTP/1.1", "abc"), None);
        assert_eq!(answer("GET /favicon.ico HTTP/1.1", "abc"), None); assert_eq!(answer("GET /?code=1 HTTP/1.1", "abc"), None); assert_eq!(answer("", "abc"), None);
        assert_eq!(answer("POST /?state=abc&code=1 HTTP/1.1", "abc"), None);
        assert!(answer("GET /?error=access_denied&state=abc HTTP/1.1", "abc").unwrap().unwrap_err().contains("cancelled"));
        assert_eq!(dec("%zz%4"), "%zz%4");
    }
    #[test] fn the_challenge_matches_the_example_in_the_standard() {
        assert_eq!(b64(digest::digest(&digest::SHA256, b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").as_ref()), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(random().unwrap().len(), 43); assert_ne!(random().unwrap(), random().unwrap());
    }
    #[test] fn the_client_file_is_checked() {
        let ok = google_file(r#"{"installed":{"client_id":"1-a.apps.googleusercontent.com","client_secret":"x","redirect_uris":["http://localhost"]}}"#).unwrap();
        assert!(ok.contains("1-a.apps.googleusercontent.com"));
        assert!(google_file(r#"{"web":{"client_id":"1-a.apps.googleusercontent.com"}}"#).unwrap_err().contains("Desktop app"));
        for bad in ["", "{}", "hello", r#"{"installed":{"client_id":"evil.test"}}"#] { assert!(google_file(bad).is_err()); }
    }
}
