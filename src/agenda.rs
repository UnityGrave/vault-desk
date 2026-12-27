//! Turns blocks and tasks into what the windows show. No drawing and no file access here, so it can be tested.
use crate::vault::Task;
use chrono::{Duration, NaiveDate, NaiveDateTime, Timelike};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum Kind { Sleep, Move, Care, Food, Jp, Game, Work, Class, Travel, Make, Show, Other }

#[derive(Clone, Debug, PartialEq)]
pub struct Item { pub title: String, pub start: NaiveDateTime, pub end: NaiveDateTime, pub all_day: bool, pub detail: String, pub kind: Kind, pub source: String,
    /// A block of the usual day, and not something that happens once.
    pub routine: bool }

/// Words first, because the routine file labels a shower and a dinner the same way.
pub fn kind_of(title: &str, label: &str) -> Kind {
    let t = title.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| t.contains(w));
    if has(&["sleep"]) && !has(&["asleep"]) { return Kind::Sleep; }
    if has(&["treadmill", "workout", "gym"]) || title.contains('🏃') { return Kind::Move; }
    if has(&["dinner", "lunch", "brunch", "breakfast"]) && !has(&["shower"]) { return Kind::Food; }
    if has(&["shower", "dose", "skincare", "clinic", "check-up", "wind down"]) || title.contains(['💧', '🧴', '🚿', '💊']) { return Kind::Care; }
    if has(&["japanese", "jlpt", "wanikani"]) { return Kind::Jp; }
    if has(&["genshin", "valorant", "story", "honkai", "hsr"]) { return Kind::Game; }
    if has(&["commute", "head home", "flight"]) { return Kind::Travel; }
    if has(&["hobby", "chorale", "choir", "rehearsal"]) { return Kind::Make; }
    if has(&["class", "exam", "quiz"]) { return Kind::Class; }
    if has(&["career", "academic", "deep work", "study", "meeting", "interview", "review"]) { return Kind::Work; }
    match label { "sleep" => Kind::Sleep, "f2f" | "online" => Kind::Class, "run" => Kind::Move, "jp" => Kind::Jp, "gen" | "game" => Kind::Game, "work" => Kind::Work, "commute" => Kind::Travel, "prep" | "wind" => Kind::Care, "show" => Kind::Show, _ => Kind::Other }
}

/// Calendar titles often open with an emoji. The app draws its own icon, so the emoji goes.
pub fn strip_icon(s: &str) -> &str {
    s.trim_start_matches(|c: char| { let u = c as u32; c.is_whitespace() || u == 0xFE0F || u == 0x200D || (0x2190..=0x2BFF).contains(&u) || (0x1F000..=0x1FAFF).contains(&u) })
}

/// A block says so itself, as in "[Holiday routine]" or "Part of the weekly routine".
pub fn says_routine(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("weekly routine") || t.contains("daily routine") || t.split('[').skip(1).any(|x| x.split_once(']').is_some_and(|x| x.0.len() < 40 && x.0.contains("routine")))
}
/// Marks what has the same title on four days or more within a week, and sleep. A class twice a week stays an event.
pub fn mark_routine(items: &mut [Item]) {
    let mut days: std::collections::HashMap<String, Vec<NaiveDate>> = Default::default();
    for i in items.iter().filter(|i| !i.all_day) { days.entry(i.title.clone()).or_default().push(i.start.date()); }
    days.retain(|_, v| { v.sort(); v.dedup(); v.windows(4).any(|w| (w[3] - w[0]).num_days() < 7) });
    for i in items.iter_mut().filter(|i| !i.all_day) { i.routine |= i.kind == Kind::Sleep || days.contains_key(&i.title); }
}

/// The day that a moment belongs to when the day ends at `cutoff` o'clock instead of midnight.
pub fn day_of(t: NaiveDateTime, cutoff: u32) -> NaiveDate { (t - Duration::hours(cutoff as i64)).date() }

/// Items of one such day. An item belongs to the day it starts in.
pub fn on_day<'a>(items: impl IntoIterator<Item = &'a Item>, day: NaiveDate, cutoff: u32) -> Vec<Item> {
    let mut v: Vec<Item> = items.into_iter().filter(|i| if i.all_day { i.start.date() <= day && day < i.end.date() } else { day_of(i.start, cutoff) == day }).cloned().collect();
    v.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.cmp(&b.start)).then(a.end.cmp(&b.end)));
    v.dedup_by(|a, b| a.title == b.title && a.start == b.start);
    v
}

pub struct NowNext { pub cur: Option<Item>, pub next: Option<Item>, pub prev: Option<Item> }
pub fn now_next(items: &[Item], now: NaiveDateTime) -> NowNext {
    let t = || items.iter().filter(|i| !i.all_day);
    NowNext {
        cur: t().filter(|i| i.start <= now && now < i.end).max_by_key(|i| i.start).cloned(),
        next: t().filter(|i| i.start > now).min_by_key(|i| i.start).cloned(),
        prev: t().filter(|i| i.end <= now).max_by_key(|i| i.end).cloned(),
    }
}

pub fn clock(t: NaiveDateTime) -> String {
    let (pm, h) = t.hour12();
    format!("{h}:{:02} {}", t.minute(), if pm { "PM" } else { "AM" })
}
pub fn range(a: NaiveDateTime, b: NaiveDateTime) -> String {
    let (x, y) = (clock(a), clock(b));
    if x[x.len() - 2..] == y[y.len() - 2..] && b - a < Duration::hours(12) { format!("{} to {y}", &x[..x.len() - 3]) } else { format!("{x} to {y}") }
}
/// Rounded up, so that a block with 30 seconds left still says 1 min.
pub fn span(d: Duration) -> String {
    let m = ((d.num_seconds() + 59) / 60).max(1);
    match (m / 60, m % 60) { (0, m) => format!("{m} min"), (h, 0) => format!("{h} h"), (h, m) => format!("{h} h {m} min") }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Group { Today, Late, Old, Week, Later, NoDate }
impl Group {
    pub fn title(self) -> &'static str { match self { Group::Today => "Today", Group::Late => "Late", Group::Week => "Next 7 days", Group::Later => "Later", Group::NoDate => "No date", Group::Old => "Over a month late" } }
    pub fn of(due: Option<NaiveDate>, today: NaiveDate) -> Group {
        match due.map(|d| (d - today).num_days()) { None => Group::NoDate, Some(n) if n < -30 => Group::Old, Some(n) if n < 0 => Group::Late, Some(0) => Group::Today, Some(n) if n <= 7 => Group::Week, _ => Group::Later }
    }
}
/// How far away a date is, short enough for a tag. The date itself stands beside it.
pub fn due_in(due: Option<NaiveDate>, today: NaiveDate) -> String {
    let Some(d) = due else { return String::new() };
    match (d - today).num_days() { 0 => "Today".into(), 1 => "Tomorrow".into(), -1 => "1 day late".into(), n if n < 0 => format!("{} days late", -n), n => format!("in {n} days") }
}
pub fn due_on(due: Option<NaiveDate>, today: NaiveDate) -> String {
    use chrono::Datelike;
    let Some(d) = due else { return String::new() };
    if d.year() != today.year() && (d - today).num_days().abs() > 200 { d.format("%b %-d, %Y").to_string() } else { d.format("%a, %b %-d").to_string() }
}
/// How long ago a note changed, and the heading it goes under: 0 today, 1 yesterday, 2 this week, 3 earlier.
pub fn ago(then: NaiveDateTime, now: NaiveDateTime) -> (u8, String) {
    let days = (now.date() - then.date()).num_days();
    let m = (now - then).num_minutes();
    match days {
        d if d <= 0 => (0, match m { m if m < 1 => "Just now".into(), m if m < 60 => format!("{m} min ago"), _ => clock(then) }),
        1 => (1, clock(then)), 2..=6 => (2, then.format("%A").to_string()), _ => (3, then.format("%b %-d").to_string()),
    }
}
/// The big line at the top: a number and what it counts. Sleep and care are not something to get through.
pub fn left_today(items: &[Item], now: NaiveDateTime) -> (String, String) {
    let ahead = || items.iter().filter(|i| !i.all_day && i.end > now);
    match ahead().filter(|i| !matches!(i.kind, Kind::Sleep | Kind::Care)).count() {
        _ if items.iter().all(|i| i.source == crate::holidays::SOURCE) => (String::new(), "Nothing planned today".into()),
        0 if ahead().any(|i| i.kind == Kind::Care) => (String::new(), "Only care and sleep left today".into()),
        0 => (String::new(), "Nothing left today".into()), 1 => ("1".into(), "block left today".into()), n => (n.to_string(), "blocks left today".into()),
    }
}

fn words(s: &str) -> Vec<String> {
    let mut out = String::new(); let mut depth = 0;
    for c in s.chars() { match c { '(' => depth += 1, ')' => depth = (depth - 1).max(0), c if depth == 0 => out.push(c), _ => {} } }
    let mut v: Vec<String> = out.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| w.len() > 1).map(String::from).collect();
    v.sort(); v.dedup(); v
}
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (words(a), words(b));
    let n = a.iter().filter(|x| b.contains(x)).count();
    n >= 3 && n as f32 / (a.len() + b.len() - n) as f32 >= 0.7
}
/// Titles of dated Todoist tasks may open with "Jan 4: ", a habit from widgets that hide due dates. This app shows the date itself.
pub fn drop_date_prefix(s: &str) -> &str {
    let Some((head, rest)) = s.split_once(':') else { return s };
    let mut p = head.split_whitespace();
    let (Some(m), Some(d), None) = (p.next(), p.next(), p.next()) else { return s };
    let ok = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().any(|x| m.to_lowercase().starts_with(x));
    if ok && d.parse::<u32>().is_ok_and(|d| (1..=31).contains(&d)) { rest.trim_start() } else { s }
}

/// One list from the vault and Todoist, grouped and sorted. A task that is in both shows once.
/// `ticked` names the vault tasks that were ticked off in Todoist from here. They stay away, and the last number counts them.
pub fn merge(vault: &[Task], todoist: &[Task], today: NaiveDate, show_private: bool, ticked: &[String]) -> (Vec<(Group, Vec<Task>)>, usize, usize) {
    let mut left = 0;
    let mut all: Vec<Task> = todoist.to_vec();
    let mut hidden = 0;
    for v in vault {
        if let Some(t) = all.iter_mut().find(|t| t.todoist.is_some() && t.note.is_empty() && same(&t.title, &v.title)) {
            t.note = v.note.clone();
            if t.text.is_empty() { t.text = v.text.clone(); }
            if v.due.is_some() && v.due != t.due { t.other_due = v.due; }
            t.private |= v.private;
        } else if ticked.contains(&ticked_key(v)) { left += (show_private || !v.private) as usize; } else { all.push(v.clone()); }
    }
    if !show_private { all.retain(|t| { hidden += t.private as usize; !t.private }); }
    let mut out = vec![];
    for g in [Group::Today, Group::Late, Group::Old, Group::Week, Group::Later, Group::NoDate] {
        let mut l: Vec<Task> = all.iter().filter(|t| Group::of(t.due, today) == g).cloned().collect();
        l.sort_by(|a, b| match g { Group::Late | Group::Old => b.due.cmp(&a.due), _ => a.due.cmp(&b.due) }.then(b.high.cmp(&a.high)).then(a.title.cmp(&b.title)));
        if !l.is_empty() { out.push((g, l)); }
    }
    (out, hidden, left)
}
/// Its note and its date, so a task that gets a new date in the vault shows again.
pub fn ticked_key(v: &Task) -> String { format!("{}|{}", v.note, v.due.map_or(String::new(), |d| d.to_string())) }
/// A pill named after a meal ("Dinner, then ...") stays off the screen while private things are hidden.
pub fn public_title(s: &str) -> &str { s.split_once(", then ").map_or(s, |x| x.0) }

// ---------- the wide panel ----------
/// The task board: 0 a column per list, 1 per due date, 2 per task that has parts.
/// `lists` are Todoist's projects in their own order; they show even when empty. The vault's areas come after them.
pub fn board(groups: &[(Group, Vec<Task>)], by: i32, lists: &[String]) -> Vec<(String, Vec<Task>)> {
    if by == 1 {
        let g = |names: &[Group]| groups.iter().filter(|g| names.contains(&g.0)).flat_map(|g| g.1.clone()).collect();
        return vec![("Late".into(), g(&[Group::Late, Group::Old])), ("Today".into(), g(&[Group::Today])), ("Next 7 days".into(), g(&[Group::Week])), ("Later".into(), g(&[Group::Later])), ("No date".into(), g(&[Group::NoDate]))];
    }
    let mut out: Vec<(String, Vec<Task>)> = if by == 0 { lists.iter().map(|l| (l.clone(), vec![])).collect() } else { vec![] };
    let mut rest = vec![];
    for t in groups.iter().flat_map(|g| &g.1) {
        let name = if by == 0 { &t.list } else { &t.parent };
        if name.is_empty() { rest.push(t.clone()); continue; }
        match out.iter_mut().find(|c| c.0.eq_ignore_ascii_case(name)) { Some(c) => c.1.push(t.clone()), None => out.push((name.clone(), vec![t.clone()])) }
    }
    if !rest.is_empty() { out.push(("On their own".into(), rest)); }
    out
}
/// Every typed word has to stand somewhere in the fields.
pub fn found(q: &str, fields: &[&str]) -> bool {
    let all = fields.join("\n").to_lowercase();
    q.to_lowercase().split_whitespace().all(|w| all.contains(w))
}
pub fn sunday(d: NaiveDate) -> NaiveDate { use chrono::Datelike; d - Duration::days(d.weekday().num_days_from_sunday() as i64) }
/// First day and number of weeks that the calendar shows around `at`: the whole month, or `rows` weeks from that one on.
pub fn weeks(at: NaiveDate, month: bool, rows: i64) -> (NaiveDate, i64) {
    use chrono::{Datelike, Months};
    if !month { return (sunday(at), rows); }
    let first = at.with_day(1).unwrap();
    let last = first + Months::new(1) - Duration::days(1);
    let from = sunday(first);
    (from, (last - from).num_days() / 7 + 1)
}
pub fn weeks_title(from: NaiveDate, n: i64, at: NaiveDate, month: bool) -> String {
    use chrono::Datelike;
    let to = from + Duration::days(7 * n - 1);
    if month || (from.month(), from.year()) == (to.month(), to.year()) { at.format("%B %Y").to_string() } else { format!("{} to {}", from.format("%b %-d"), to.format("%b %-d, %Y")) }
}
