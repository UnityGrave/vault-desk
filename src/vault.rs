//! Reads the vault from disk. Nothing in this file, or anywhere else in the app, writes to the vault.
use chrono::{Datelike, Duration, NaiveDate};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::agenda::{kind_of, Item, Kind};

/// Front matter: only the simple `key: value` and `- item` shapes that TaskNotes writes.
pub enum Val { One(String), Many(Vec<String>) }

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        if let Ok(v) = serde_json::from_str::<String>(s) { return v; }
        return s[1..s.len() - 1].to_string();
    }
    if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') { return s[1..s.len() - 1].replace("''", "'"); }
    s.to_string()
}

pub fn front(src: &str) -> (HashMap<String, Val>, &str) {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut map = HashMap::new();
    let Some(first) = src.find('\n').filter(|&n| src[..n].trim_end() == "---") else { return (map, src) };
    let mut pos = first + 1;
    let mut key: Option<String> = None;
    while pos < src.len() {
        let end = src[pos..].find('\n').map_or(src.len(), |n| pos + n);
        let line = src[pos..end].trim_end_matches('\r');
        pos = (end + 1).min(src.len());
        if line.trim_end() == "---" { return (map, &src[pos..]); }
        let t = line.trim_start();
        if line.starts_with(|c: char| c.is_whitespace()) || line.starts_with("- ") {
            if let (Some(k), Some(v)) = (&key, t.strip_prefix("- ")) {
                let e = map.entry(k.clone()).or_insert_with(|| Val::Many(vec![]));
                if let Val::One(_) = e { *e = Val::Many(vec![]); }
                if let Val::Many(list) = e { list.push(unquote(v)); }
            }
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let (k, v) = (k.trim().to_string(), v.trim());
            let val = if v.starts_with('[') && v.ends_with(']') && !v.starts_with("[[") {
                Val::Many(v[1..v.len() - 1].split(',').map(unquote).filter(|s| !s.is_empty()).collect())
            } else { Val::One(unquote(v)) };
            map.insert(k.clone(), val);
            key = Some(k);
        }
    }
    (HashMap::new(), src) // no closing line: treat it all as text
}

fn one<'a>(m: &'a HashMap<String, Val>, k: &str) -> &'a str {
    match m.get(k) { Some(Val::One(s)) => s, _ => "" }
}
fn many(m: &HashMap<String, Val>, k: &str) -> Vec<String> {
    match m.get(k) { Some(Val::Many(v)) => v.clone(), Some(Val::One(s)) if !s.is_empty() => vec![s.clone()], _ => vec![] }
}
pub fn date_of(s: &str) -> Option<NaiveDate> { NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok() }

/// What the app needs to change a task in Todoist: the words exactly as Todoist has them, and the ids.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    pub id: String, pub content: String, pub text: String,
    /// 1 to 4, where 4 is the most urgent. Todoist shows that one as priority 1.
    pub rank: u8,
    pub project: String, pub above: String,
    /// How it repeats, such as "every day", or empty.
    pub repeats: String,
    pub time: Option<chrono::NaiveTime>,
    /// The time belongs to one time zone, instead of moving along with the clock.
    pub fixed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub title: String,
    pub due: Option<NaiveDate>,
    pub private: bool,
    pub high: bool,
    pub text: String,
    /// Path inside the vault, or empty when the task is only in Todoist.
    pub note: String,
    /// The app it comes from, or empty for the vault.
    pub app: &'static str,
    /// Its id in Todoist. Empty when there is no page to open for it, and none when it is only in the vault.
    pub todoist: Option<String>,
    pub other_due: Option<NaiveDate>,
    /// The Todoist project, or the first context in the vault.
    pub list: String,
    /// The task this one is a part of.
    pub parent: String,
    /// Only for tasks in Todoist, which are the ones that this app can change.
    pub live: Option<Live>,
}

/// OneDrive can keep a file online only. Reading one would download it, so those are left alone.
#[cfg(windows)]
fn online_only(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & (0x0040_0000 | 0x0000_1000) != 0
}
#[cfg(not(windows))]
fn online_only(_: &fs::Metadata) -> bool { false }

fn read_local(p: &Path) -> Option<String> {
    let m = fs::metadata(p).ok()?;
    if online_only(&m) || m.len() > 3_000_000 { return None; }
    Some(String::from_utf8_lossy(&fs::read(p).ok()?).into_owned())
}

#[derive(Default, Clone)]
pub struct Tasks { pub open: Vec<Task>, pub total: usize, pub unread: usize }

fn capital(s: &str) -> String { let s = s.trim_start_matches('@'); let mut c = s.chars(); c.next().map_or("Vault".into(), |f| f.to_uppercase().chain(c).collect()) }

pub fn parse_task(name: &str, src: &str) -> Option<Task> {
    let (m, body) = front(src);
    if matches!(one(&m, "status"), "done" | "cancelled") { return None; }
    let title = one(&m, "title");
    let ctx = many(&m, "contexts");
    Some(Task {
        title: if title.is_empty() { name.trim_end_matches(".md").replace('-', " ") } else { title.to_string() },
        due: date_of(one(&m, "due")).or_else(|| date_of(one(&m, "scheduled"))),
        private: ctx.iter().any(|c| private_word(c)),
        high: one(&m, "priority") == "high",
        text: plain(body.trim()),
        note: format!("TaskNotes/Tasks/{name}"),
        app: "",
        todoist: None,
        other_due: None,
        list: ctx.first().map_or("Vault".into(), |c| capital(c)),
        parent: String::new(), live: None,
    })
}

/// A context or label that marks a task as health or money.
pub fn private_word(c: &str) -> bool { let c = c.to_lowercase(); ["health", "finance", "money"].iter().any(|w| c.contains(w)) }

pub fn tasks(root: &Path) -> Result<Tasks, String> {
    let dir = root.join("TaskNotes").join("Tasks");
    let rd = fs::read_dir(&dir).map_err(|_| "There is no TaskNotes/Tasks folder in this vault.".to_string())?;
    let mut out = Tasks::default();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".md") { continue; }
        out.total += 1;
        match read_local(&e.path()) {
            Some(src) => out.open.extend(parse_task(&name, &src)),
            None => out.unread += 1,
        }
    }
    Ok(out)
}

/// Changes when a task note or the routine is added, removed or edited.
pub fn signature(root: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut add = |m: fs::Metadata| { (m.len(), m.modified().ok()).hash(&mut h); };
    let mut names: Vec<_> = fs::read_dir(root.join("TaskNotes/Tasks")).into_iter().flatten().flatten().collect();
    names.sort_by_key(|e| e.file_name());
    for e in names { if let Ok(m) = e.metadata() { add(m); } }
    if let Ok(m) = fs::metadata(root.join(ROUTINE)) { add(m); }
    h.finish()
}

// ---------- weekly routine ----------
pub const ROUTINE: &str = "health/weekly-routine.json";

#[derive(Deserialize)]
struct RawRoutine {
    #[serde(default)] updated: String,
    #[serde(default, rename = "defaultMode")] mode: String,
    days: Vec<RawDay>,
}
type Block = Vec<serde_json::Value>;
#[derive(Deserialize)]
struct RawDay {
    name: String, wake: String, bed: String, #[serde(default)] blocks: Vec<Block>,
    #[serde(default)] deadline: Vec<Block>, #[serde(default, rename = "break")] brk: Option<RawBreak>,
}
#[derive(Deserialize)]
struct RawBreak { wake: String, bed: String, blocks: Vec<Block> }

#[derive(Clone, Default)]
pub struct Routine { pub updated: String, pub mode: String, days: HashMap<String, Day> }
#[derive(Clone)]
struct Day { wake: i64, bed: i64, blocks: Vec<(i64, i64, String, String, String)> }

fn mins(s: &str) -> Option<i64> { let (h, m) = s.split_once(':')?; Some(h.trim().parse::<i64>().ok()? * 60 + m.trim().parse::<i64>().ok()?) }

pub fn parse_routine(src: &str) -> Result<Routine, String> {
    let raw: RawRoutine = serde_json::from_str(src).map_err(|e| format!("The weekly routine file couldn't be read ({e})."))?;
    let mode = if raw.mode.is_empty() { "normal".into() } else { raw.mode };
    let mut days = HashMap::new();
    for d in raw.days {
        let (wake, bed, blocks) = match (&*mode, d.brk) {
            ("break", Some(b)) => (b.wake, b.bed, b.blocks),
            ("deadline", _) => {
                let mut b: Vec<Block> = d.blocks.into_iter().filter(|b| b.get(2).and_then(|v| v.as_str()) != Some("game")).collect();
                b.extend(d.deadline);
                (d.wake, d.bed, b)
            }
            _ => (d.wake, d.bed, d.blocks),
        };
        let g = |b: &Block, i: usize| b.get(i).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let mut list: Vec<_> = blocks.iter().filter_map(|b| Some((mins(&g(b, 0))?, mins(&g(b, 1))?, g(b, 2), g(b, 3), g(b, 4)))).collect();
        list.sort_by_key(|b| b.0);
        days.insert(d.name, Day { wake: mins(&wake).unwrap_or(420), bed: mins(&bed).unwrap_or(1380), blocks: list });
    }
    Ok(Routine { updated: raw.updated, mode, days })
}

pub fn routine(root: &Path) -> Result<Routine, String> {
    let src = read_local(&root.join(ROUTINE)).ok_or("There is no weekly routine file at health/weekly-routine.json.")?;
    parse_routine(&src)
}

impl Routine {
    /// The blocks that belong to one day. A block at 24:30 in the file is 12:30 AM the next morning.
    pub fn on(&self, day: NaiveDate) -> Vec<Item> {
        let name = |d: NaiveDate| d.weekday().to_string();
        let Some(d) = self.days.get(&name(day)) else { return vec![] };
        let zero = day.and_hms_opt(0, 0, 0).unwrap();
        let at = |m: i64| zero + Duration::minutes(m);
        let mut out: Vec<Item> = d.blocks.iter().map(|(s, e, label, title, sub)| {
            let mut title = title.clone();
            // "Story" and "Genshin" sit in two fields in the file; the title alone says too little.
            let sub = if title == "Story" && !sub.is_empty() { title = format!("{sub} story"); String::new() }
                else if let Some(then) = sub.strip_prefix("Then ") { title = format!("{title}, then {then}"); String::new() } else { sub.clone() };
            Item { kind: kind_of(&title, label), title, start: at(*s), end: at(*e), all_day: false, detail: sub, source: "Weekly routine".into(), routine: true }
        }).collect();
        if let Some(n) = self.days.get(&name(day + Duration::days(1))) {
            out.push(Item { title: "Sleep".into(), start: at(d.bed), end: at(1440 + n.wake), all_day: false, detail: String::new(), kind: Kind::Sleep, source: "Weekly routine".into(), routine: true });
        }
        out
    }
}

// ---------- notes ----------
#[derive(Clone, Debug)]
pub struct Note { pub path: String, pub name: String, pub modified: Option<SystemTime>, pub private: bool }

/// Same folders that the web dashboard leaves out of its search.
pub fn is_private(path: &str) -> bool {
    let p = path.to_lowercase();
    ["personal/", "health/", "finance/", "people/"].iter().any(|d| p.starts_with(d) || p.contains(&format!("/{d}"))) || p.contains("visa")
}

/// A file name as a title: "aws-s3-notes.md" becomes "AWS S3 notes".
pub fn pretty(name: &str) -> String {
    let n = name.trim_end_matches(".md").trim_start_matches('_');
    if date_of(n).is_some() && n.len() == 10 { return n.into(); }
    let words: Vec<String> = n.split(['-', '_', ' ']).filter(|w| !w.is_empty()).map(|w| {
        let known = ["ai", "api", "aws", "ccna", "cv", "dns", "faq", "id", "it", "jlpt", "ojt", "pc", "pdf", "sql"].contains(&w.to_lowercase().as_str());
        // Codes such as S3 and T2 mix letters and digits.
        let code = w.len() <= 8 && w.starts_with(|c: char| c.is_ascii_alphabetic()) && w.ends_with(|c: char| c.is_ascii_digit());
        if known || code { w.to_uppercase() } else { w.into() }
    }).collect();
    let n = words.join(" ");
    let mut c = n.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

pub fn notes(root: &Path) -> Vec<Note> {
    let mut out = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                if !name.starts_with('.') && name != "_to_delete" && name != "node_modules" { stack.push(e.path()); }
            } else if name.ends_with(".md") {
                let path = rel(root, &e.path());
                out.push(Note { private: is_private(&path), path, name, modified: e.metadata().ok().and_then(|m| m.modified().ok()) });
            }
        }
    }
    out
}
fn rel(root: &Path, p: &Path) -> String { p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/") }

#[derive(Clone, Debug)]
pub struct Hit { pub path: String, pub snippet: String, pub score: i32 }

/// Looks for every word in the file name or the text, reading the files as they are now.
pub fn search(root: &Path, notes: &[Note], query: &str, private: bool) -> Vec<Hit> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    if words.is_empty() { return vec![]; }
    let list: Vec<&Note> = notes.iter().filter(|n| private || !n.private).collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
    let chunk = list.len().div_ceil(threads).max(1);
    let mut hits: Vec<Hit> = std::thread::scope(|s| {
        let jobs: Vec<_> = list.chunks(chunk).map(|c| { let words = &words; s.spawn(move || {
            c.iter().filter_map(|n| {
                let path = n.path.to_lowercase();
                let name = n.name.to_lowercase().replace(['-', '_'], " ");
                let text = read_local(&root.join(&n.path)).unwrap_or_default();
                let low = text.to_lowercase();
                let mut score = 0;
                for w in words {
                    let (a, b) = (name.contains(w.as_str()), low.matches(w.as_str()).take(20).count() as i32);
                    if !a && b == 0 && !path.contains(w.as_str()) { return None; }
                    score += if a { 40 } else { 0 } + b;
                }
                if path.starts_with("raw/") { score /= 2; }
                if path.starts_with("daily/") || path.contains("archive") { score /= 2; }
                let snippet = text.lines().map(str::trim).find(|l| !l.is_empty() && { let l = l.to_lowercase(); words.iter().any(|w| l.contains(w.as_str())) && !l.starts_with("tags:") && !l.starts_with("title:") && !l.starts_with('#') })
                    .map(|l| plain(l.trim_start_matches(['>', '-', '*', '|', '#', ' '])).chars().take(110).collect()).unwrap_or_default();
                Some(Hit { path: n.path.clone(), snippet, score })
            }).collect::<Vec<_>>()
        }) }).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    });
    hits.sort_by(|a, b| b.score.cmp(&a.score).then(a.path.cmp(&b.path)));
    hits.truncate(30);
    hits
}

/// How much was logged each day: 0 for no daily note, then 1 to 4 by the sessions written in it.
pub fn daily_log(root: &Path) -> HashMap<NaiveDate, (u8, usize)> {
    let mut out = HashMap::new();
    for e in fs::read_dir(root.join("daily")).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(d) = name.strip_suffix(".md").filter(|n| n.len() == 10).and_then(date_of) else { continue };
        let n = read_local(&e.path()).map_or(0, |s| s.lines().filter(|l| l.starts_with("## ") && l.contains("Claude Session")).count());
        out.insert(d, (match n { 0 | 1 => 1, 2 | 3 => 2, 4..=6 => 3, _ => 4 }, n));
    }
    out
}

// ---------- reading one note ----------
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bk { Title, Head, Sub, Para, Bullet, Quote, Code, Row, RowHead, Rule }
#[derive(Clone, Debug)]
pub struct Doc { pub blocks: Vec<(Bk, i32, String)>, pub links: Vec<(String, String)> }

pub fn open_note(root: &Path, path: &str) -> Result<Doc, String> {
    if path.contains("..") || Path::new(path).is_absolute() { return Err("That note is outside the vault.".into()); }
    let src = read_local(&root.join(path)).ok_or("That note isn't on this PC. It may have moved, or OneDrive may keep it online only.")?;
    Ok(parse_doc(path, &src))
}

pub fn parse_doc(path: &str, src: &str) -> Doc {
    let (m, body) = front(src);
    let mut b: Vec<(Bk, i32, String)> = vec![];
    let mut links = vec![];
    let mut code = false;
    let mut comment = false;
    let (mut quoted, mut joined) = (false, false);
    for raw in body.lines() {
        let l = raw.trim_end();
        let t = l.trim_start();
        if !t.starts_with('>') { quoted = false; }
        if t.starts_with("```") { code = !code; continue; }
        if code { b.push((Bk::Code, 0, l.to_string())); continue; }
        if t.starts_with("<!--") { comment = !t.contains("-->"); continue; }
        if comment { comment = !t.contains("-->"); continue; }
        if t.is_empty() { b.push((Bk::Para, 0, String::new())); continue; }
        find_links(t, path, &mut links);
        if t.len() >= 3 && t.chars().all(|c| c == '-' || c == '*') { b.push((Bk::Rule, 0, String::new())); continue; }
        let h = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&h) && t[h..].starts_with(' ') {
            b.push((match h { 1 => Bk::Title, 2 => Bk::Head, _ => Bk::Sub }, 0, plain(crate::agenda::strip_icon(&t[h + 1..])))); continue;
        }
        if t.starts_with('>') {
            let q = t.trim_start_matches(['>', ' ']);
            let title = q.starts_with("[!");
            joined &= quoted;
            quoted = true;
            let q = if let Some(r) = q.strip_prefix("[!") { r.split_once(']').map_or("", |x| x.1).trim_start_matches(['+', '-', ' ']) } else { q };
            // A quote written over several lines is one paragraph. A callout's title and list lines stay on their own.
            let own = title || q.starts_with("- ") || q.starts_with("* ") || q.starts_with('|') || q.starts_with(|c: char| c.is_ascii_digit()) && q.contains(". ");
            if q.is_empty() { joined = false; } else {
                match b.last_mut().filter(|l| joined && !own && l.0 == Bk::Quote) { Some(l) => { l.2.push(' '); l.2.push_str(&plain(q)); } None => b.push((Bk::Quote, 0, plain(q))) }
                joined = !title;
            }
            continue;
        }
        if t.starts_with('|') {
            let cells: Vec<String> = t.trim_matches('|').replace("\\|", "\u{1}").split('|').map(|c| plain(c.replace('\u{1}', "|").trim())).collect();
            if cells.iter().all(|c| !c.is_empty() && c.chars().all(|x| x == '-' || x == ':')) {
                if let Some(last) = b.last_mut().filter(|x| x.0 == Bk::Row) { last.0 = Bk::RowHead; }
                continue;
            }
            b.push((Bk::Row, 0, cells.join("\u{1f}"))); continue;
        }
        let depth = ((l.len() - t.len()) / 2).min(4) as i32;
        let item = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("+ "));
        if let Some(i) = item {
            let (mark, rest) = if let Some(r) = i.strip_prefix("[ ] ") { ("☐ ", r) } else if let Some(r) = i.strip_prefix("[x] ").or_else(|| i.strip_prefix("[X] ")) { ("☑ ", r) } else { ("•  ", i) };
            b.push((Bk::Bullet, depth, format!("{mark}{}", plain(rest)))); continue;
        }
        let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") ")) { b.push((Bk::Bullet, depth, format!("{}.  {}", &t[..digits], plain(&t[digits + 2..])))); continue; }
        // A wrapped line carries on the paragraph, bullet or quote above it.
        match b.last_mut() {
            Some((Bk::Para | Bk::Bullet, _, s)) if !s.is_empty() => { s.push(' '); s.push_str(&plain(t)); }
            _ => b.push((Bk::Para, 0, plain(t))),
        }
    }
    b.dedup_by(|a, x| a.0 == Bk::Para && a.2.is_empty() && x.0 == Bk::Para && x.2.is_empty());
    while b.first().is_some_and(|x| x.2.is_empty()) { b.remove(0); }
    if b.first().is_none_or(|x| x.0 != Bk::Title) {
        let t = one(&m, "title");
        b.insert(0, (Bk::Title, 0, if t.is_empty() { pretty(path.rsplit('/').next().unwrap_or(path)) } else { t.to_string() }));
    }
    links.dedup();
    Doc { blocks: b, links }
}

fn find_links(s: &str, from: &str, out: &mut Vec<(String, String)>) {
    let mut rest = s;
    while let Some(i) = rest.find("[[") {
        let Some(j) = rest[i..].find("]]") else { break };
        let inner = &rest[i + 2..i + j];
        rest = &rest[i + j + 2..];
        let (to, name) = inner.split_once('|').unwrap_or((inner, ""));
        let to = to.trim_end_matches('\\').split('#').next().unwrap_or("").trim();
        if to.is_empty() || to.ends_with(".base") { continue; }
        let last = to.rsplit('/').next().unwrap_or(to);
        if last.contains('.') && !last.ends_with(".md") { continue; }
        let base: Vec<&str> = if to.starts_with('.') || !to.contains('/') { let mut v: Vec<&str> = from.split('/').collect(); v.pop(); v } else { vec![] };
        let mut p: Vec<&str> = base;
        for x in to.split('/') { match x { ".." => { p.pop(); } "." | "" => {} x => p.push(x) } }
        let mut path = p.join("/");
        if !path.ends_with(".md") { path.push_str(".md"); }
        let label = if name.is_empty() { pretty(last) } else { plain(name) };
        if !out.iter().any(|(_, q)| *q == path) { out.push((label, path)); }
    }
}

/// The notes that link to this one. A bare link such as [[plan]] counts when the name fits, as it does in Obsidian.
pub fn linked_from(root: &Path, notes: &[Note], path: &str, private: bool) -> Vec<String> {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.trim_end_matches(".md");
    let list: Vec<&Note> = notes.iter().filter(|n| (private || !n.private) && n.path != path).collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
    let mut out: Vec<(Option<SystemTime>, String)> = std::thread::scope(|s| {
        let jobs: Vec<_> = list.chunks(list.len().div_ceil(threads).max(1)).map(|c| s.spawn(move || c.iter().filter_map(|n| {
            let text = read_local(&root.join(&n.path))?;
            if !text.contains(stem) { return None; }
            let mut l = vec![];
            for line in text.lines().filter(|l| l.contains(stem)) { find_links(line, &n.path, &mut l); }
            let bare = |p: &str| p.rsplit('/').next() == Some(file) && (text.contains(&format!("[[{stem}]]")) || text.contains(&format!("[[{stem}|")) || text.contains(&format!("[[{stem}\\|")) || text.contains(&format!("[[{stem}#")));
            l.iter().any(|(_, p)| p == path || bare(p)).then(|| (n.modified, n.path.clone()))
        }).collect::<Vec<_>>())).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    });
    out.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    out.into_iter().map(|x| x.1).collect()
}
/// Where a link goes. When nothing is at the exact place, the one note with that file name is meant.
pub fn resolve(root: &Path, notes: &[Note], p: &str) -> Option<String> {
    if root.join(p).is_file() { return Some(p.into()); }
    let file = p.rsplit('/').next()?;
    let mut m = notes.iter().filter(|n| n.name.eq_ignore_ascii_case(file));
    match (m.next(), m.next()) { (Some(n), None) => Some(n.path.clone()), _ => None }
}

/// Text without the Markdown marks.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some(r) = rest.strip_prefix("[[") {
            if let Some(j) = r.find("]]") {
                let inner = &r[..j];
                out.push_str(match inner.split_once('|') { Some((_, n)) => n, None => inner.rsplit('/').next().unwrap_or(inner).split('#').next().unwrap_or(inner) });
                rest = &r[j + 2..]; continue;
            }
        } else if let Some(j) = rest.find("](") {
            if let Some(k) = rest[j..].find(')') { if !rest[1..j].contains('[') { out.push_str(&rest[1..j]); rest = &rest[j + k + 1..]; continue; } }
        }
        out.push('['); rest = &rest[1..];
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "").replace("~~", "").replace("==", "")
}

// ---------- finding the vault ----------
pub fn looks_like_vault(p: &Path) -> bool { p.is_dir() && (p.join(".obsidian").is_dir() || p.join("TaskNotes").is_dir()) }

/// Obsidian keeps a list of the vaults it has opened; folders in the usual places come after it.
pub fn find_vault() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = vec![];
    if let Some(a) = std::env::var_os("APPDATA") {
        if let Some(v) = fs::read_to_string(Path::new(&a).join("obsidian/obsidian.json")).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) {
            let mut l: Vec<&serde_json::Value> = v["vaults"].as_object().into_iter().flat_map(|o| o.values()).collect();
            // The one that is open first, then the one opened last.
            l.sort_by_key(|x| std::cmp::Reverse((x["open"].as_bool().unwrap_or(false), x["ts"].as_i64().unwrap_or(0))));
            c.extend(l.iter().filter_map(|x| x["path"].as_str()).map(PathBuf::from));
        }
    }
    if let Some(p) = c.into_iter().find(|p| looks_like_vault(p)) { return Some(p); }
    for k in ["OneDrive", "OneDriveConsumer", "USERPROFILE", "HOME"] {
        let Some(b) = std::env::var_os(k).map(PathBuf::from) else { continue };
        for at in [b.clone(), b.join("OneDrive"), b.join("Documents")] {
            let mut l: Vec<PathBuf> = fs::read_dir(&at).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| looks_like_vault(p)).collect();
            l.sort(); if let Some(p) = l.into_iter().next() { return Some(p); }
        }
    }
    None
}

/// Why a note stands in the shortcuts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Why { Pinned, Plan, Index, Newest }
/// The notes to keep at hand for one topic: the pinned ones, then two from its folder, plans and lists of notes first.
/// Pinned notes from any other folder go with the `rest`.
pub fn shortcuts(notes: &[Note], pins: &[String], dir: &str, rest: bool, private: bool) -> Vec<(String, Why)> {
    let start = format!("{dir}/");
    let known = ["academic/", "career/", "japanese/", "wiki/"];
    let mut out: Vec<(String, Why)> = pins.iter().filter(|p| p.starts_with(&start) || rest && !known.iter().any(|k| p.starts_with(k))).filter(|p| private || !is_private(p)).map(|p| (p.clone(), Why::Pinned)).collect();
    let mut l: Vec<(Why, &Note)> = notes.iter().filter(|n| n.path.starts_with(&start) && (private || !n.private) && !pins.contains(&n.path)).map(|n| {
        let f = n.path.rsplit('/').next().unwrap_or("").trim_end_matches(".md");
        (if f.ends_with("-plan") { Why::Plan } else if f.ends_with("index") { Why::Index } else { Why::Newest }, n)
    }).collect();
    l.sort_by_key(|(w, n)| (*w as u8, if *w == Why::Newest { 0 } else { n.path.matches('/').count() }, std::cmp::Reverse(n.modified)));
    let mut seen = [0; 4];
    // One plan and one list at most, so there is room for the newest note.
    out.extend(l.into_iter().filter(|(w, _)| { seen[*w as usize] += 1; *w == Why::Newest || seen[*w as usize] == 1 }).take(2).map(|(w, n)| (n.path.clone(), w)));
    out
}
