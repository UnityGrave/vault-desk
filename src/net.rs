//! The only two places this app ever talks to: Google Calendar's private iCal address and Todoist's task list.
//! Both are read with GET, over HTTPS, and only after you have connected them in Settings.
use crate::agenda::{drop_date_prefix, strip_icon};
use crate::ics;
use crate::vault::{date_of, plain, Task};
use chrono::{Duration, NaiveDate};
use std::time::Duration as Wait;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const GOOGLE: &str = "https://calendar.google.com/calendar/ical/";
const TODOIST: &str = "https://api.todoist.com/api/v1/tasks";

#[cfg(feature = "testkit")]
fn swap(url: &str) -> String { match std::env::var("VAULTDESK_NET") { Ok(b) => url.replace("https://calendar.google.com", &b).replace("https://api.todoist.com", &b), _ => url.into() } }
#[cfg(not(feature = "testkit"))]
fn swap(url: &str) -> String { url.into() }

fn agent() -> ureq::Agent {
    // Windows' own certificate store, so a PC whose antivirus checks web traffic still works.
    let tls = TlsConfig::builder().provider(TlsProvider::Rustls).root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().tls_config(tls).https_only(!cfg!(feature = "testkit")).max_redirects(0).timeout_global(Some(Wait::from_secs(30))).user_agent("VaultDesk").build().new_agent()
}

/// Never puts the address or the key in the message, because messages end up on the screen.
fn why(e: ureq::Error, who: &str) -> String {
    match e {
        ureq::Error::StatusCode(401 | 403) => format!("{who} refused the key. Connect it again in Settings."),
        ureq::Error::StatusCode(404) => format!("{who} doesn't know that address any more. Connect it again in Settings."),
        ureq::Error::StatusCode(c) => format!("{who} answered with error {c}."),
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Io(_) | ureq::Error::Timeout(_) => format!("{who} can't be reached right now."),
        _ => format!("{who} couldn't be read."),
    }
}

/// Only Google's own private iCal address is accepted, so a pasted link can't send the app anywhere else.
pub fn check_calendar_link(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.starts_with(GOOGLE) && s.ends_with(".ics") && !s.contains(char::is_whitespace) && s.len() < 600 {
        if s.contains("/public/") { return Err("That is the public address. Copy the one named Secret address in iCal format.".into()); }
        return Ok(s.into());
    }
    Err("That isn't Google's secret iCal address. It starts with calendar.google.com/calendar/ical and ends with basic.ics.".into())
}
pub fn check_todoist_key(s: &str) -> Result<String, String> {
    let s = s.trim();
    if (20..=100).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric()) { Ok(s.into()) } else { Err("That doesn't look like a Todoist API token.".into()) }
}

pub fn calendar(link: &str, today: NaiveDate) -> Result<ics::Calendar, String> {
    let r = agent().get(swap(link)).call().map_err(|e| why(e, "Google Calendar"))?;
    if r.status().is_redirection() { return Err("Google Calendar moved that address. Connect it again in Settings.".into()); }
    let body = r.into_body().into_with_config().limit(40_000_000).read_to_string().map_err(|e| why(e, "Google Calendar"))?;
    ics::parse(&body, today - Duration::days(2), today + Duration::days(15))
}

pub fn todoist(key: &str) -> Result<Vec<Task>, String> {
    let (a, mut out, mut cursor) = (agent(), vec![], None::<String>);
    for _ in 0..10 {
        let mut q = a.get(swap(TODOIST)).query("limit", "200").header("Authorization", format!("Bearer {key}"));
        if let Some(c) = &cursor { q = q.query("cursor", c); }
        let body = q.call().map_err(|e| why(e, "Todoist"))?.into_body().into_with_config().limit(10_000_000).read_to_string().map_err(|e| why(e, "Todoist"))?;
        let v: serde_json::Value = serde_json::from_str(&body).map_err(|_| "Todoist sent something this app can't read.")?;
        out.extend(parse_todoist(&v)?);
        cursor = v["next_cursor"].as_str().map(String::from);
        if cursor.is_none() { break; }
    }
    Ok(out)
}

pub fn parse_todoist(v: &serde_json::Value) -> Result<Vec<Task>, String> {
    let list = v["results"].as_array().ok_or("Todoist sent something this app can't read.")?;
    Ok(list.iter().filter(|t| !t["checked"].as_bool().unwrap_or(false) && !t["is_deleted"].as_bool().unwrap_or(false)).map(|t| Task {
        title: plain(drop_date_prefix(strip_icon(t["content"].as_str().unwrap_or("Untitled")))),
        due: t["due"]["date"].as_str().and_then(date_of), private: t["labels"].as_array().is_some_and(|l| l.iter().filter_map(|x| x.as_str()).any(crate::vault::private_word)), high: t["priority"].as_i64().unwrap_or(1) >= 3,
        text: plain(t["description"].as_str().unwrap_or("")), note: String::new(), todoist: t["id"].as_str().filter(|i| i.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')).map(String::from).or(Some(String::new())), other_due: None,
    }).collect())
}
