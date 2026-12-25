//! Reads a calendar in iCal format, including repeating events, and keeps only what falls in a window of days.
use crate::agenda::{kind_of, strip_icon, Item};
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use std::collections::{HashMap, HashSet};

#[derive(Default, Clone)]
struct Ev { uid: String, title: String, detail: String, place: String, start: String, end: String, dur: String, rules: Vec<String>, exdates: Vec<String>, recurrence: String, cancelled: bool }

#[derive(Clone, Copy)]
enum When { Day(NaiveDate), At(DateTime<Utc>) }

fn unescape(s: &str) -> String { s.replace("\\n", "\n").replace("\\N", "\n").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\") }

/// `line` is the whole property, such as `DTSTART;TZID=Asia/Manila:20261225T130000`.
fn when(line: &str) -> Option<When> {
    let (head, v) = line.split_once(':')?;
    let v = v.trim();
    if v.len() == 8 { return NaiveDate::parse_from_str(v, "%Y%m%d").ok().map(When::Day); }
    let n = NaiveDateTime::parse_from_str(v.trim_end_matches('Z'), "%Y%m%dT%H%M%S").ok()?;
    if v.ends_with('Z') { return Some(When::At(n.and_utc())); }
    let tz = head.split(';').find_map(|p| p.strip_prefix("TZID=")).map(|t| t.trim_matches('"'));
    let utc = match tz.and_then(|t| t.parse::<chrono_tz::Tz>().ok()) {
        Some(tz) => tz.from_local_datetime(&n).earliest()?.with_timezone(&Utc),
        None => Local.from_local_datetime(&n).earliest()?.with_timezone(&Utc),
    };
    Some(When::At(utc))
}
fn local(t: DateTime<Utc>) -> NaiveDateTime { t.with_timezone(&Local).naive_local() }

/// `P1DT2H30M` and the like.
fn duration(s: &str) -> Duration {
    let (mut d, mut n) = (Duration::zero(), 0i64);
    for c in s.chars() { match c {
        '0'..='9' => n = n * 10 + (c as i64 - 48),
        'W' => { d += Duration::weeks(n); n = 0 } 'D' => { d += Duration::days(n); n = 0 }
        'H' => { d += Duration::hours(n); n = 0 } 'M' => { d += Duration::minutes(n); n = 0 }
        'S' => { d += Duration::seconds(n); n = 0 } _ => {}
    } }
    d
}

pub struct Calendar { pub name: String, pub items: Vec<Item>, pub skipped: usize }

pub fn parse(src: &str, from: NaiveDate, to: NaiveDate) -> Result<Calendar, String> {
    if !src.contains("BEGIN:VCALENDAR") { return Err("That address didn't return a calendar.".into()); }
    let mut lines: Vec<String> = vec![];
    for l in src.split('\n') {
        let l = l.trim_end_matches('\r');
        match (l.strip_prefix(' ').or_else(|| l.strip_prefix('\t')), lines.last_mut()) { (Some(c), Some(last)) => last.push_str(c), _ => lines.push(l.to_string()) }
    }
    let mut name = String::new();
    let mut evs: Vec<Ev> = vec![];
    let (mut cur, mut inner): (Option<Ev>, usize) = (None, 0);
    for l in &lines {
        if l == "BEGIN:VEVENT" { cur = Some(Ev::default()); inner = 0; continue; }
        let Some(e) = cur.as_mut() else { if let Some(n) = l.strip_prefix("X-WR-CALNAME:") { name = unescape(n); } continue };
        if l == "END:VEVENT" { evs.extend(cur.take()); continue; }
        // Reminders sit inside the event with fields of their own.
        if l.starts_with("BEGIN:") { inner += 1; continue; }
        if l.starts_with("END:") { inner = inner.saturating_sub(1); continue; }
        if inner > 0 { continue; }
        let Some((head, v)) = l.split_once(':') else { continue };
        match head.split(';').next().unwrap_or("") {
            "UID" => e.uid = v.into(), "SUMMARY" => e.title = unescape(v), "DESCRIPTION" => e.detail = unescape(v), "LOCATION" => e.place = unescape(v),
            "DTSTART" => e.start = l.clone(), "DTEND" => e.end = l.clone(), "DURATION" => e.dur = v.into(),
            "RRULE" => e.rules.push(v.into()), "EXDATE" => e.exdates.push(l.clone()), "RECURRENCE-ID" => e.recurrence = l.clone(),
            "STATUS" => e.cancelled = v == "CANCELLED", _ => {}
        }
    }
    // Occurrences that were moved or changed come as events of their own and replace the original one.
    let key = |w: When| match w { When::Day(d) => d.and_time(NaiveTime::MIN).and_utc().timestamp(), When::At(t) => t.timestamp() };
    let mut replaced: HashMap<&str, HashSet<i64>> = HashMap::new();
    for e in &evs { if let Some(w) = (!e.recurrence.is_empty()).then(|| when(&e.recurrence)).flatten() { replaced.entry(&e.uid).or_default().insert(key(w)); } }

    let lo = Local.from_local_datetime(&from.and_time(NaiveTime::MIN)).earliest().unwrap().with_timezone(&Utc);
    let hi = Local.from_local_datetime(&to.and_time(NaiveTime::MIN)).earliest().unwrap().with_timezone(&Utc);
    let mut out = Calendar { name, items: vec![], skipped: 0 };
    for e in &evs {
        if e.cancelled { continue; }
        let Some(s) = when(&e.start) else { out.skipped += 1; continue };
        let (all_day, s0) = match s { When::Day(d) => (true, d.and_time(NaiveTime::MIN).and_utc()), When::At(t) => (false, t) };
        let len = match when(&e.end) {
            Some(When::Day(d)) => d.and_time(NaiveTime::MIN).and_utc() - s0, Some(When::At(t)) => t - s0,
            None if !e.dur.is_empty() => duration(&e.dur), None if all_day => Duration::days(1), None => Duration::zero(),
        };
        // An all-day event is a date, not a moment, so its window is measured in dates.
        let (a, b) = if all_day { (from.and_time(NaiveTime::MIN).and_utc(), to.and_time(NaiveTime::MIN).and_utc()) } else { (lo, hi) };
        let starts: Vec<DateTime<Utc>> = if e.rules.is_empty() { vec![s0] } else {
            match repeats(e, all_day, a - len, b) { Some(v) => v, None => { out.skipped += 1; continue } }
        };
        let gone = replaced.get(e.uid.as_str()).filter(|_| e.recurrence.is_empty() && !e.rules.is_empty());
        for t in starts {
            if t >= b || t + len.max(Duration::seconds(1)) <= a || gone.is_some_and(|g| g.contains(&t.timestamp())) { continue; }
            let (start, end) = if all_day { (t.naive_utc(), (t + len).naive_utc()) } else { (local(t), local(t + len)) };
            let title = strip_icon(&e.title);
            out.items.push(Item {
                kind: kind_of(&e.title, ""), title: if title.is_empty() { if e.title.trim().is_empty() { "Untitled".into() } else { e.title.clone() } } else { title.to_string() },
                start, end, all_day, detail: [&e.place, &e.detail].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("\n"), source: out.name.clone(), routine: crate::agenda::says_routine(&e.title) || crate::agenda::says_routine(&e.detail),
            });
        }
    }
    out.items.sort_by_key(|i| i.start);
    Ok(out)
}

fn repeats(e: &Ev, all_day: bool, a: DateTime<Utc>, b: DateTime<Utc>) -> Option<Vec<DateTime<Utc>>> {
    // The rule reader wants moments, so a date becomes midnight UTC for the length of the sum.
    let zulu = |l: &str| -> Option<String> { let (h, v) = l.split_once(':')?; Some(format!("{}:{}", h.split(';').next()?, v.split(',').map(|d| format!("{}T000000Z", d.trim())).collect::<Vec<_>>().join(","))) };
    let mut s = if all_day { zulu(&e.start)? } else { e.start.clone() };
    for r in &e.rules {
        let r = if all_day { r.split(';').map(|p| match p.strip_prefix("UNTIL=") { Some(u) => format!("UNTIL={}T000000Z", &u[..8.min(u.len())]), None => p.to_string() }).collect::<Vec<_>>().join(";") } else { r.clone() };
        // Old series that ended before the window cost nothing.
        if let Some(u) = r.split(';').find_map(|p| p.strip_prefix("UNTIL=")) { if NaiveDate::parse_from_str(u.get(..8)?, "%Y%m%d").ok()? < a.date_naive() - Duration::days(1) { return Some(vec![]); } }
        s.push_str("\nRRULE:"); s.push_str(&r);
    }
    for x in &e.exdates { s.push('\n'); s.push_str(&if all_day { zulu(x)? } else { x.clone() }); }
    let set: rrule::RRuleSet = s.parse().ok()?;
    // The library's own window is exclusive at one end, so ask for a second more on each side.
    let u = |t: DateTime<Utc>| t.with_timezone(&rrule::Tz::UTC);
    Some(set.after(u(a - Duration::seconds(1))).before(u(b + Duration::seconds(1))).all(1000).dates.into_iter().map(|d| d.with_timezone(&Utc)).collect())
}
