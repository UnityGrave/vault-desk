//! What this app reads from the internet: Google (calendars and tasks) and Todoist (tasks and project names).
//! All of it is read with GET, over HTTPS, and only after you have connected them in Settings. Signing in is in `sign.rs`.
use crate::agenda::{drop_date_prefix, kind_of, strip_icon, Item};
use crate::ics;
use crate::vault::{date_of, plain, Task};
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveTime};
use std::time::Duration as Wait;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const GOOGLE: &str = "https://calendar.google.com/calendar/ical/";
const TODOIST: &str = "https://api.todoist.com/api/v1/";

#[cfg(feature = "testkit")]
pub fn swap(url: &str) -> String { match std::env::var("VAULTDESK_NET") { Ok(b) => ["calendar.google.com", "api.todoist.com", "app.todoist.com", "accounts.google.com", "oauth2.googleapis.com", "www.googleapis.com", "tasks.googleapis.com"].iter().fold(url.to_string(), |u, h| match u.strip_prefix(&format!("https://{h}/")) { Some(r) => format!("{b}/{r}"), None => u }), _ => url.into() } }
#[cfg(not(feature = "testkit"))]
pub fn swap(url: &str) -> String { url.into() }

/// With `strict` an answer that isn't a success counts as an error, and its text is dropped.
pub fn agent(strict: bool) -> ureq::Agent {
    // Windows' own certificate store, so a PC whose antivirus checks web traffic still works.
    let tls = TlsConfig::builder().provider(TlsProvider::Rustls).root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().tls_config(tls).https_only(!cfg!(feature = "testkit")).http_status_as_error(strict).max_redirects(0).timeout_global(Some(Wait::from_secs(30))).user_agent("VaultDesk").build().new_agent()
}

/// Never puts the address or the key in the message, because messages end up on the screen.
pub fn why(e: ureq::Error, who: &str) -> String {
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
/// Only catches a wrong paste and says which. Whether the token works is for Todoist to say.
pub fn check_todoist_key(s: &str) -> Result<String, String> {
    const WHERE: &str = "In Todoist on the web, open Settings, Integrations, Developer, and press Copy API token.";
    // A paste can carry quotes, line ends or marks that don't show.
    let s: String = s.chars().filter(|c| !c.is_control() && !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '"' | '\'' | '`')).collect();
    let s = s.trim().trim_start_matches("Bearer ").trim();
    if s.is_empty() { return Err(format!("The box was empty. {WHERE}")); }
    if s.contains("://") || s.contains("todoist.com") { return Err(format!("That is a web address, not the token. {WHERE}")); }
    if s.contains('@') || s.contains(char::is_whitespace) || !s.is_ascii() { return Err(format!("That isn't the token, which is one long word of letters and numbers. {WHERE}")); }
    // Pasted twice by accident.
    let half = s.len() / 2;
    let s = if s.len() >= 64 && s[..half] == s[half..] { &s[..half] } else { s };
    if s.len() < 30 { return Err(format!("That has {} characters and a token has about 40, so part of it may be missing. {WHERE}", s.len())); }
    if s.len() > 200 { return Err(format!("That is too long for a token. {WHERE}")); }
    Ok(s.into())
}

/// How far the month calendar can go.
pub const BEHIND: i64 = 100;
pub const AHEAD: i64 = 380;

pub fn calendar(link: &str, today: NaiveDate) -> Result<ics::Calendar, String> {
    let r = agent(true).get(swap(link)).call().map_err(|e| why(e, "Google Calendar"))?;
    if r.status().is_redirection() { return Err("Google Calendar moved that address. Connect it again in Settings.".into()); }
    let body = r.into_body().into_with_config().limit(40_000_000).read_to_string().map_err(|e| why(e, "Google Calendar"))?;
    ics::parse(&body, today - Duration::days(BEHIND), today + Duration::days(AHEAD))
}

/// Everything on one of Todoist's lists, page by page.
fn pages(key: &str, what: &str) -> Result<Vec<serde_json::Value>, String> {
    let (a, mut out, mut cursor) = (agent(true), vec![], None::<String>);
    for _ in 0..10 {
        let mut q = a.get(swap(&format!("{TODOIST}{what}"))).query("limit", "200").header("Authorization", format!("Bearer {key}"));
        if let Some(c) = &cursor { q = q.query("cursor", c); }
        let body = q.call().map_err(|e| why(e, "Todoist"))?.into_body().into_with_config().limit(10_000_000).read_to_string().map_err(|e| why(e, "Todoist"))?;
        let mut v: serde_json::Value = serde_json::from_str(&body).map_err(|_| ODD)?;
        match v["results"].take() { serde_json::Value::Array(l) => out.extend(l), _ => return Err(ODD.into()) }
        cursor = v["next_cursor"].as_str().map(String::from);
        if cursor.is_none() { break; }
    }
    Ok(out)
}
const ODD: &str = "Todoist sent something this app can't read.";

/// The open tasks, and the names of the projects in Todoist's own order.
pub fn todoist(key: &str) -> Result<(Vec<Task>, Vec<String>), String> {
    let tasks = pages(key, "tasks")?;
    // Without the names the tasks still show, under one name.
    let projects = pages(key, "projects").unwrap_or_default();
    Ok(parse_todoist(&tasks, &projects))
}

pub fn parse_todoist(tasks: &[serde_json::Value], projects: &[serde_json::Value]) -> (Vec<Task>, Vec<String>) {
    let live = |t: &&serde_json::Value| !t["is_deleted"].as_bool().unwrap_or(false) && !t["is_archived"].as_bool().unwrap_or(false);
    let mut p: Vec<_> = projects.iter().filter(live).collect();
    let inbox = |x: &serde_json::Value| x["inbox_project"].as_bool().or(x["is_inbox_project"].as_bool()).unwrap_or(false);
    p.sort_by_key(|x| (!inbox(x), x["child_order"].as_i64().or(x["order"].as_i64()).unwrap_or(i64::MAX)));
    let name = |x: &serde_json::Value| strip_icon(x["name"].as_str().unwrap_or("Untitled")).to_string();
    let list = |id: &serde_json::Value| p.iter().find(|x| x["id"] == *id).map_or("Todoist".into(), |x| name(x));
    let title = |t: &serde_json::Value| plain(drop_date_prefix(strip_icon(t["content"].as_str().unwrap_or("Untitled"))));
    let above = |t: &serde_json::Value| t["parent_id"].as_str().and_then(|i| tasks.iter().find(|x| x["id"] == *i));
    let private = |t: &serde_json::Value| t["labels"].as_array().is_some_and(|l| l.iter().filter_map(|x| x.as_str()).any(crate::vault::private_word));
    let out = tasks.iter().filter(live).filter(|t| !t["checked"].as_bool().unwrap_or(false)).map(|t| Task {
        title: title(t),
        due: t["due"]["date"].as_str().and_then(date_of), private: private(t) || above(t).is_some_and(private), high: t["priority"].as_i64().unwrap_or(1) >= 3,
        text: plain(t["description"].as_str().unwrap_or("")), note: String::new(), app: "Todoist", todoist: t["id"].as_str().filter(|i| i.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')).map(String::from).or(Some(String::new())), other_due: None,
        list: list(&t["project_id"]), parent: above(t).map(title).unwrap_or_default(),
    }).collect();
    (out, p.iter().map(|x| name(x)).collect())
}

// ---------- Google, after signing in ----------
pub struct GCal { pub id: String, pub name: String, pub shown: bool, pub items: Vec<Item> }
#[derive(Default)]
pub struct Google { pub cals: Vec<GCal>, pub tasks: Vec<Task>, pub lists: Vec<String>, pub note: String }

fn part(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
fn read(a: &ureq::Agent, key: &str, url: &str, query: &[(&str, &str)]) -> Result<Vec<serde_json::Value>, String> {
    let (mut out, mut next) = (vec![], None::<String>);
    for _ in 0..20 {
        let mut q = a.get(swap(url)).header("Authorization", format!("Bearer {key}"));
        for (k, v) in query { q = q.query(k, v); }
        if let Some(n) = &next { q = q.query("pageToken", n); }
        let body = q.call().map_err(|e| why(e, "Google"))?.into_body().into_with_config().limit(40_000_000).read_to_string().map_err(|e| why(e, "Google"))?;
        let mut v: serde_json::Value = serde_json::from_str(&body).map_err(|_| "Google sent something this app can't read.")?;
        if let serde_json::Value::Array(l) = v["items"].take() { out.extend(l); }
        next = v["nextPageToken"].as_str().map(String::from);
        if next.is_none() { break; }
    }
    Ok(out)
}
/// Every calendar in the account, the events of the ones that are shown, and the open Google tasks.
/// `on` and `off` are the choices made in this app; the others follow the ticks in Google Calendar itself.
pub fn google(key: &str, today: NaiveDate, on: &[String], off: &[String]) -> Result<Google, String> {
    let a = agent(true);
    let list = read(&a, key, "https://www.googleapis.com/calendar/v3/users/me/calendarList", &[("maxResults", "250"), ("fields", "nextPageToken,items(id,summary,summaryOverride,selected,primary)")])?;
    let at = |d: NaiveDate| d.and_time(NaiveTime::MIN).and_local_timezone(Local).earliest().map_or(String::new(), |t| t.to_rfc3339());
    let (lo, hi) = (at(today - Duration::days(BEHIND)), at(today + Duration::days(AHEAD)));
    let mut g = Google::default();
    let mut jobs = vec![];
    for c in &list {
        let Some(id) = c["id"].as_str() else { continue };
        let ticked = c["selected"].as_bool().unwrap_or(false) || c["primary"].as_bool().unwrap_or(false);
        let shown = if ticked { !off.iter().any(|x| x == id) } else { on.iter().any(|x| x == id) };
        g.cals.push(GCal { id: id.into(), name: strip_icon(c["summaryOverride"].as_str().or(c["summary"].as_str()).unwrap_or("Calendar")).into(), shown, items: vec![] });
        if shown { jobs.push(g.cals.len() - 1); }
    }
    // One calendar after the other would take a while, so each has a thread of its own.
    let got: Vec<_> = std::thread::scope(|s| {
        let h: Vec<_> = jobs.iter().map(|i| {
            let (c, a, lo, hi) = (&g.cals[*i], &a, &lo, &hi);
            s.spawn(move || read(a, key, &format!("https://www.googleapis.com/calendar/v3/calendars/{}/events", part(&c.id)), &[("singleEvents", "true"), ("orderBy", "startTime"), ("timeMin", lo), ("timeMax", hi), ("maxResults", "2500"), ("fields", "nextPageToken,items(summary,description,location,start,end,status,eventType,attendees(self,responseStatus))")]).map(|v| v.iter().filter_map(|e| event(e, &c.name)).collect::<Vec<_>>()))
        }).collect();
        h.into_iter().map(|h| h.join().unwrap_or(Err("Google couldn't be read.".into()))).collect()
    });
    for (i, r) in jobs.into_iter().zip(got) { g.cals[i].items = r?; }
    // Tasks are extra: without them the calendars still show.
    match read(&a, key, "https://tasks.googleapis.com/tasks/v1/users/@me/lists", &[("maxResults", "100")]) {
        Err(_) => g.note = "Google Tasks can't be read. In Google Cloud, enable the Google Tasks API.".into(),
        Ok(l) => for x in l {
            let (Some(id), name) = (x["id"].as_str(), x["title"].as_str().unwrap_or("Google Tasks")) else { continue };
            g.lists.push(name.into());
            let t = read(&a, key, &format!("https://tasks.googleapis.com/tasks/v1/lists/{}/tasks", part(id)), &[("maxResults", "100"), ("showCompleted", "false")]).unwrap_or_default();
            g.tasks.extend(google_tasks(&t, name));
        }
    }
    Ok(g)
}
pub fn event(e: &serde_json::Value, from: &str) -> Option<Item> {
    if e["status"] == "cancelled" || e["eventType"] == "workingLocation" { return None; }
    if e["attendees"].as_array().is_some_and(|a| a.iter().any(|x| x["self"] == true && x["responseStatus"] == "declined")) { return None; }
    let time = |v: &serde_json::Value| -> Option<(bool, chrono::NaiveDateTime)> {
        if let Some(t) = v["dateTime"].as_str() { return DateTime::parse_from_rfc3339(t).ok().map(|t| (false, t.with_timezone(&Local).naive_local())); }
        v["date"].as_str().and_then(date_of).map(|d| (true, d.and_time(NaiveTime::MIN)))
    };
    let ((all_day, start), (_, end)) = (time(&e["start"])?, time(&e["end"])?);
    let raw = e["summary"].as_str().unwrap_or("").trim();
    let title = match strip_icon(raw) { "" if raw.is_empty() => "No title", "" => raw, t => t };
    let detail = [e["location"].as_str().unwrap_or("").to_string(), untag(e["description"].as_str().unwrap_or(""))].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    Some(Item { title: title.into(), start, end, all_day, detail, kind: kind_of(raw, ""), source: from.into() })
}
/// Google keeps a description as HTML once it has been edited on the web.
fn untag(s: &str) -> String {
    if !s.contains('<') { return s.trim().into(); }
    let s = s.replace("<br>", "\n").replace("<br/>", "\n").replace("</p>", "\n").replace("</li>", "\n");
    let (mut out, mut inside) = (String::new(), false);
    for c in s.chars() { match c { '<' => inside = true, '>' if inside => inside = false, c if !inside => out.push(c), _ => {} } }
    out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&").trim().into()
}
pub fn google_tasks(l: &[serde_json::Value], list: &str) -> Vec<Task> {
    let title = |t: &serde_json::Value| plain(drop_date_prefix(strip_icon(t["title"].as_str().unwrap_or(""))));
    l.iter().filter(|t| t["status"] != "completed" && t["deleted"] != true && !t["title"].as_str().unwrap_or("").trim().is_empty()).map(|t| Task {
        title: title(t), due: t["due"].as_str().and_then(date_of), private: crate::vault::private_word(list), high: false, text: plain(t["notes"].as_str().unwrap_or("")), note: String::new(),
        app: "Google Tasks", todoist: Some(String::new()), other_due: None, list: list.into(),
        parent: t["parent"].as_str().and_then(|p| l.iter().find(|x| x["id"] == *p)).map(title).unwrap_or_default(),
    }).collect()
}
