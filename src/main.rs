#![cfg_attr(windows, windows_subsystem = "windows")]
//! Vault Desk: a desktop agenda and a dashboard over an Obsidian vault. It only ever reads the vault.
#[cfg(test)]
mod tests;
mod agenda; mod config; mod edit; mod holidays; mod ics; mod net; mod panel; mod scene; mod secret; mod sign; mod vault; mod win;

use agenda::{ago, clock, due_in, due_on, left_today, now_next, on_day, public_title, range, span, Group, Item, Kind};
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime};
use config::Config;
use secret::Slot;
use slint::winit_030::{winit, WinitWindowAccessor, EventResult};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::{Cell as StdCell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

slint::include_modules!();

// ---------- clock ----------
#[cfg(feature = "testkit")]
fn now() -> NaiveDateTime {
    use std::sync::OnceLock;
    static T: OnceLock<Option<(NaiveDateTime, std::time::Instant)>> = OnceLock::new();
    match T.get_or_init(|| std::env::var("VAULTDESK_NOW").ok().and_then(|s| NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S").ok()).map(|n| (n, std::time::Instant::now()))) {
        Some((t, i)) => *t + Duration::from_std(i.elapsed()).unwrap(), None => Local::now().naive_local(),
    }
}
#[cfg(not(feature = "testkit"))]
fn now() -> NaiveDateTime { Local::now().naive_local() }

#[cfg(feature = "testkit")]
fn mark(what: &str) { println!("{what} {}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()); }
#[cfg(not(feature = "testkit"))]
fn mark(_: &str) {}

// ---------- icons ----------
macro_rules! svg { ($n:literal) => { include_bytes!(concat!("../ui/icons/", $n, ".svg")) as &[u8] } }
pub(crate) use svg;
const KIND_ICONS: [&[u8]; 12] = [svg!("moon"), svg!("footprints"), svg!("droplets"), svg!("utensils"), svg!("languages"), svg!("gamepad-2"), svg!("briefcase"), svg!("book-open"), svg!("train-front"), svg!("wrench"), svg!("tv"), svg!("circle")];
fn icon(data: &'static [u8]) -> Image {
    thread_local!(static C: RefCell<HashMap<usize, Image>> = RefCell::default());
    C.with(|c| c.borrow_mut().entry(data.as_ptr() as usize).or_insert_with(|| Image::load_from_svg_data(data).unwrap_or_default()).clone())
}
fn kind_icon(k: Kind) -> Image { icon(KIND_ICONS[k as usize]) }

// ---------- state ----------
/// A topic on the dashboard and its folder in the vault.
const SHELF: [(&str, &str); 4] = [("School", "academic"), ("Career", "career"), ("Japanese", "japanese"), ("Vault", "wiki")];
const LOG_WEEKS: i64 = 24;
/// The pill for late tasks.
const LATE: usize = 1;

#[derive(Default)]
struct Models { widget: Rc<VecModel<Row>>, day: Rc<VecModel<Row>>, tasks: Rc<VecModel<Row>>, tabs: Rc<VecModel<DayTab>>, ribbon: Rc<VecModel<Seg>>, ticks: Rc<VecModel<Tick>>, shelf: Rc<VecModel<Topic>>, pills: Rc<VecModel<Pill>>, backs: Rc<VecModel<NoteRow>>, recent: Rc<VecModel<NoteRow>>, hits: Rc<VecModel<NoteRow>>, log: Rc<VecModel<Cell>>, note: Rc<VecModel<Block>>, links: Rc<VecModel<NoteRow>>, cals: Rc<VecModel<NoteRow>>, topic: Rc<VecModel<NoteRow>>, months: Rc<VecModel<Tick>>, sources: Rc<VecModel<Source>> }

struct App {
    cfg: Config, root: Option<PathBuf>, widget: Option<Widget>, dash: Option<Dash>, tray: Option<Tray>, panel: Option<Panel>, side: panel::State, dash_at: Option<(i32, i32, u32, u32)>, m: Models,
    tasks: vault::Tasks, routine: Option<vault::Routine>, problem: String,
    notes: std::sync::Arc<Vec<vault::Note>>, log: HashMap<NaiveDate, (u8, usize)>,
    /// One entry per connected calendar: its name, its events and what went wrong last time.
    cals: Vec<(String, Vec<Item>, String)>, todoist: Vec<vault::Task>, projects: Vec<(String, String)>, edits: edit::Edits, todoist_on: bool, todoist_err: String,
    /// Everything from the Google account, whether it is signed in, and what went wrong last time.
    google: net::Google, google_on: bool, google_err: String,
    /// The sign-in that waits for the browser: 1 Google, 2 Todoist
    signing: i32, start_err: String,
    /// The words the hits belong to, the words typed last, and whether Enter was pressed before the hits came.
    hits_for: String, asked: String, eager: bool, topic: String, topic_line: String, notes_at: std::time::Instant, dash_new: std::time::Instant,
    pick: i64, pill: usize, page: i32, trail: Vec<String>, note_path: String, search_line: String, vault_err: String, cal_err: String, last_net: StdCell<Option<std::time::SystemTime>>,
}
thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; static NEXT_IS_WIDGET: StdCell<bool> = const { StdCell::new(false) }; }
static SIGN: AtomicU64 = AtomicU64::new(0);
static SEARCH: AtomicU64 = AtomicU64::new(0);

/// Runs on the window thread. Every callback goes through here, so the state is never borrowed twice.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }
fn post(f: impl FnOnce(&mut App) + Send + 'static) { let _ = slint::invoke_from_event_loop(move || { with(f); }); }

/// Changes only the rows that differ, so open rows stay open and little is redrawn.
fn sync<T: Clone + PartialEq + 'static>(m: &VecModel<T>, v: Vec<T>) {
    if m.row_count() != v.len() { m.set_vec(v); return; }
    for (i, x) in v.into_iter().enumerate() { if m.row_data(i).as_ref() != Some(&x) { m.set_row_data(i, x); } }
}
/// Marks the first and last row of each stack, which get the round corners. A plain heading starts a new stack.
fn stack(v: &mut [Row]) {
    let plain = |r: &Row| r.kind == 0 && r.fold.is_empty();
    for i in 0..v.len() {
        if plain(&v[i]) { continue; }
        let first = i == 0 || v[i].kind == 0 || plain(&v[i - 1]);
        let last = i + 1 == v.len() || v[i + 1].kind == 0;
        v[i].pos = first as i32 + 2 * last as i32;
    }
}
fn round(m: &VecModel<NoteRow>) { let mut v: Vec<NoteRow> = m.iter().collect(); stack_notes(&mut v); m.set_vec(v); }
fn stack_notes(v: &mut [NoteRow]) {
    for i in 0..v.len() { v[i].pos = (i == 0 || v[i - 1].heading) as i32 + 2 * (i + 1 == v.len() || v[i + 1].heading) as i32; }
}
/// Notes under Today, Yesterday, Past week and Earlier.
fn by_day(notes: &[&vault::Note], t: NaiveDateTime) -> Vec<NoteRow> {
    let mut v: Vec<NoteRow> = vec![];
    let mut under = u8::MAX;
    for n in notes {
        let Some(at) = n.modified.map(|m| chrono::DateTime::<Local>::from(m).naive_local()) else { continue };
        let (g, when) = ago(at, t);
        if g != under { under = g; v.push(NoteRow { title: s(["Today", "Yesterday", "Past week", "Earlier"][g as usize]), heading: true, ..Default::default() }); }
        v.push(NoteRow { right: s(when), ..note_row(&n.path) });
    }
    stack_notes(&mut v); v
}
fn note_row(path: &str) -> NoteRow { NoteRow { title: s(vault::pretty(path.rsplit('/').next().unwrap_or(path))), sub: s(folder(path)), path: s(path), ..Default::default() } }
fn s(x: impl Into<SharedString>) -> SharedString { x.into() }

impl App {
    fn today(&self) -> NaiveDate { agenda::day_of(now(), self.cfg.cutoff as u32) }
    fn cal_items(&self) -> impl Iterator<Item = &Item> { self.cals.iter().flat_map(|c| &c.1).chain(self.google.cals.iter().flat_map(|c| &c.items)) }
    fn their_holidays(&self) -> bool { self.cal_items().any(holidays::is_theirs) }
    fn has_calendar(&self) -> bool { self.cfg.calendars > 0 || self.google_on }
    /// The tasks that come from other apps.
    fn apps(&self) -> Vec<vault::Task> { [&self.open_todoist()[..], &self.google.tasks[..]].concat() }
    /// Every open task, grouped. With "Todoist only" the vault and Google Tasks stay out, as long as Todoist is connected.
    fn all_tasks(&self) -> (Vec<(Group, Vec<vault::Task>)>, usize, usize) {
        let (today, private) = (self.today(), self.cfg.private);
        if !self.only_todoist() { return agenda::merge(&self.tasks.open, &self.apps(), today, private, &self.cfg.ticked); }
        // The vault still says which of them are private, and which note belongs to which task.
        let (mut g, _, _) = agenda::merge(&self.tasks.open, &self.open_todoist(), today, true, &[]);
        let mut hidden = 0;
        for (_, l) in &mut g { l.retain(|t| t.app == "Todoist" && (private || !t.private || { hidden += 1; false })); }
        g.retain(|g| !g.1.is_empty());
        (g, hidden, 0)
    }
    fn only_todoist(&self) -> bool { self.cfg.source == 1 && self.todoist_on }
    /// The calendar when one is connected, otherwise the weekly routine in the vault.
    fn day(&self, d: NaiveDate) -> Vec<Item> {
        let cut = self.cfg.cutoff as u32;
        let mut v = match (self.cal_items().next(), &self.routine) {
            (Some(_), _) => on_day(self.cal_items(), d, cut),
            (None, Some(r)) => { let all: Vec<Item> = [r.on(d - Duration::days(1)), r.on(d), r.on(d + Duration::days(1))].concat(); on_day(&all, d, cut) }
            _ => vec![],
        };
        if self.cfg.holidays { holidays::add(&mut v, d, self.their_holidays()); }
        if !self.cfg.private { for i in &mut v { let n = public_title(&i.title).len(); i.title.truncate(n); } }
        v
    }
    fn block(&self, i: &Item, t: NaiveDateTime) -> Row {
        if i.all_day { return Row { kind: 3, title: s(&i.title), sub: s(if i.source == holidays::SOURCE { &i.detail } else { "" }), ..Default::default() }; }
        let (cur, past) = (i.start <= t && t < i.end, i.end <= t);
        let len = (i.end - i.start).num_seconds().max(1) as f32;
        let p = if cur { ((t - i.start).num_seconds() as f32 / len * 500.0).round() / 500.0 } else { 0.0 };
        let detail = if !i.source.is_empty() && self.cals.len() + self.google.cals.iter().filter(|c| c.shown).count() > 1 { format!("{}\n{}", i.source, i.detail) } else { i.detail.clone() };
        Row { kind: 1, title: s(&i.title), sub: s(range(i.start, i.end)), right: s(if cur { format!("{} left", span(i.end - t)) } else { span(i.end - i.start) }), hue: i.kind as i32, icon: kind_icon(i.kind), past, current: cur, progress: p, detail: s(detail.trim()), ..Default::default() }
    }
    fn task(&self, k: &vault::Task, today: NaiveDate) -> Row {
        let mut detail = k.text.trim().to_string();
        if let Some(d) = k.other_due { detail = format!("The vault says {}.\n{detail}", d.format("%b %-d")); }
        let late = matches!(Group::of(k.due, today), Group::Late | Group::Old);
        let live = k.live.as_ref();
        let from = match (k.app, k.note.is_empty()) { ("", _) => if self.todoist_on || self.google_on { "In the vault.".into() } else { String::new() }, (a, false) => format!("In {a} and the vault."), (a, true) => format!("In {a}.") };
        let mut from = from;
        if let Some(l) = live { if l.rank > 1 { from.push_str(&format!(" Priority {}.", 5 - l.rank)); } if !l.repeats.is_empty() { from.push_str(&format!(" Repeats {}.", l.repeats)); } }
        if !from.is_empty() { detail = format!("{from}\n{detail}").trim().to_string(); }
        let link = k.todoist.as_ref().filter(|i| !i.is_empty()).map(|i| format!("https://app.todoist.com/app/task/{i}")).unwrap_or_default();
        Row { kind: 4, title: s(&k.title), right: s(due_in(k.due, today)), sub: s(format!("{}{}", due_on(k.due, today), live.and_then(|l| l.time).map_or(String::new(), |x| format!(", {}", clock(today.and_time(x)))))), late, current: k.due == Some(today), id: s(live.map_or("", |l| &l.id)), done: live.is_some_and(|l| self.is_leaving(&l.id)), detail: s(detail), path: s(&k.note), link: s(link), ..Default::default() }
    }
    fn day_name(&self, d: NaiveDate) -> String { match (d - self.today()).num_days() { 0 => "Today".into(), 1 => "Tomorrow".into(), _ => d.format("%A").to_string() } }

    fn draw(&mut self) {
        let (t, today) = (now(), self.today());
        let (groups, hidden, ticked) = self.all_tasks();
        let head = |a: &str, b: String| Row { kind: 0, title: s(a), right: s(b), ..Default::default() };
        let text = |a: String, link: &str| Row { kind: 5, title: s(a), link: s(link), ..Default::default() };
        let today_items = self.day(today);
        let nn = { let mut v = self.day(today - Duration::days(1)); v.extend(today_items.clone()); v.extend(self.day(today + Duration::days(1))); now_next(&v, t) };

        // widget: the card on top already shows the current block, so the list starts after it
        let mut w = vec![];
        let shut = |id: &str| self.cfg.folded.iter().any(|f| f == id);
        let fold = |id: String, a: &str, b: String| Row { kind: 0, title: s(a), right: s(b), folded: shut(&id), fold: s(id), ..Default::default() };
        if self.cfg.tasks {
            let all: Vec<&vault::Task> = groups.iter().flat_map(|g| &g.1).collect();
            let near: Vec<_> = all.iter().filter(|k| k.due.is_some_and(|d| (-30..=14).contains(&(d - today).num_days()))).take(6).collect();
            if !all.is_empty() {
                let late = all.iter().filter(|k| k.due.is_some_and(|d| d < today)).count();
                w.push(fold("tasks".into(), "To do", if late > 0 { format!("{late} late, {} open", all.len()) } else { format!("{} open", all.len()) }));
                if !shut("tasks") {
                    w.extend(near.iter().map(|k| self.task(k, today)));
                    let more = all.len() - near.len();
                    if more > 0 { w.push(text(if near.is_empty() { format!("Nothing due soon. See all {more} in the dashboard") } else { format!("{more} more in the dashboard") }, "dashboard")); }
                }
            }
        }
        for n in 0..self.cfg.days as i64 {
            let d = today + Duration::days(n);
            w.push(fold(n.to_string(), &self.day_name(d), d.format("%a, %b %-d").to_string()));
            if shut(&n.to_string()) { continue; }
            let list = self.day(d);
            let before = w.len() + list.iter().filter(|i| i.source == holidays::SOURCE).count();
            for i in &list {
                let on_card = nn.cur.as_ref().is_some_and(|c| c.start == i.start && c.title == i.title);
                if n == 0 && !i.all_day && !self.cfg.past && (i.end <= t || on_card) { continue; }
                w.push(self.block(i, t));
            }
            if w.len() == before { w.push(text(if self.routine.is_none() && !self.has_calendar() { "No agenda yet. Connect a calendar in the dashboard.".into() } else if list.iter().all(|i| i.source == holidays::SOURCE) { "Nothing planned.".into() } else { "Nothing else today.".into() }, "")); }
        }
        stack(&mut w);
        sync(&self.m.widget, w);

        // dashboard: tasks
        let mut k = vec![];
        const PILLS: [(&str, &[Group]); 5] = [("All", &[]), ("Late", &[Group::Late, Group::Old]), ("Next 7 days", &[Group::Today, Group::Week]), ("Later", &[Group::Later]), ("No date", &[Group::NoDate])];
        let count = |p: usize| groups.iter().filter(|g| p == 0 || PILLS[p].1.contains(&g.0)).map(|g| g.1.len()).sum::<usize>();
        let pill = if count(self.pill) > 0 { self.pill } else { 0 };
        sync(&self.m.pills, (0..PILLS.len()).filter(|p| *p == 0 || count(*p) > 0).map(|p| Pill { id: p as i32, name: s(PILLS[p].0), count: count(p) as i32, selected: p == pill, late: p == LATE }).collect());
        // Tasks that are over a month late stand folded under the late ones, so both count as late.
        let old_open = shut("old-open");
        for (g, list) in groups.iter().filter(|g| pill == 0 || PILLS[pill].1.contains(&g.0)) {
            if *g == Group::Old {
                if pill == 0 && !groups.iter().any(|g| g.0 == Group::Late) { k.push(head("Late", count(LATE).to_string())); }
                k.push(text(format!("{} {} over a month late", if old_open { "Hide" } else { "Show" }, list.len()), "old-open"));
                if !old_open { continue; }
            } else if pill == 0 { k.push(head(g.title(), if *g == Group::Late { count(LATE) } else { list.len() }.to_string())); }
            k.extend(list.iter().map(|x| self.task(x, today)));
        }
        let ends = k.len();
        if k.is_empty() { k.push(text("Nothing to do.".into(), "")); }
        let one = |n: usize, a: &str, b: &str| format!("{n} {}", if n == 1 { a } else { b });
        if hidden > 0 { k.push(text(format!("{} hidden. You can show them in Settings.", one(hidden, "health or money task is", "health and money tasks are")), "")); }
        if self.tasks.unread > 0 && !self.only_todoist() { k.push(text(format!("{} skipped, because OneDrive keeps them online only.", one(self.tasks.unread, "task note was", "task notes were")), "")); }
        if ticked > 0 { k.push(text(format!("{} still open in the vault, though you ticked {} off here. Show {}", one(ticked, "task is", "tasks are"), if ticked == 1 { "it" } else { "them" }, if ticked == 1 { "it" } else { "them" }), "ticked")); }
        if self.todoist_on && !self.todoist_err.is_empty() { k.push(text(self.todoist_err.clone(), "")); }
        // The remarks at the end stand apart from the last group.
        if ends > 0 && k.len() > ends { k.insert(ends, head("", String::new())); }
        stack(&mut k);
        sync(&self.m.tasks, k);

        // dashboard: the picked day
        let d = today + Duration::days(self.pick);
        let mut r: Vec<Row> = vec![];
        let mut last: Option<NaiveDateTime> = None;
        let list = self.day(d);
        let gone = list.iter().filter(|i| !i.all_day && i.end <= t).count();
        if self.pick == 0 && gone > 0 { r.push(text(format!("{} {}", if self.cfg.past { "Hide" } else { "Show" }, one(gone, "earlier block", "earlier blocks")), "past")); }
        for i in &list {
            if self.pick == 0 && !self.cfg.past && !i.all_day && i.end <= t { last = Some(last.map_or(i.end, |l| l.max(i.end))).filter(|l| *l > t - Duration::hours(6) && list.iter().all(|x| x.end <= t || x.start > t)); continue; }
            if self.pick == 0 && !self.cfg.past && nn.cur.as_ref().is_some_and(|c| c.start == i.start && c.title == i.title) { last = Some(last.map_or(i.end, |l| l.max(i.end))); continue; } // it is on the card above
            if !i.all_day {
                if let Some(l) = last.filter(|l| i.start - *l >= Duration::minutes(20)) {
                    if !(l <= t && t < i.start) { r.push(Row { kind: 6, title: s(format!("Free, {}", span(i.start - l))), past: i.start <= t, ..Default::default() }); }
                }
                last = Some(last.map_or(i.end, |l| l.max(i.end)));
            }
            r.push(self.block(i, t));
        }
        if r.iter().all(|x| x.kind == 5) { r.push(text(if list.is_empty() { "Nothing planned." } else { "Nothing else today." }.into(), "")); }
        sync(&self.m.day, r);
        sync(&self.m.tabs, (0..7).map(|n| { let d = today + Duration::days(n); DayTab { name: s(if n == 0 { "Today".into() } else { d.format("%a").to_string() }), number: s(d.day().to_string()), selected: n == self.pick } }).collect());

        // the ribbon
        let zero = today.and_hms_opt(self.cfg.cutoff as u32, 0, 0).unwrap();
        let pos = |x: NaiveDateTime| ((x - zero).num_seconds() as f32 / 86400.0).clamp(0.0, 1.0);
        let mut seg: Vec<Item> = self.day(today - Duration::days(1)).into_iter().filter(|i| i.end > zero).chain(today_items).filter(|i| !i.all_day).collect();
        seg.sort_by_key(|i| (i.start, std::cmp::Reverse(i.end)));
        sync(&self.m.ribbon, seg.iter().map(|i| Seg { x: pos(i.start), w: pos(i.end) - pos(i.start), hue: i.kind as i32, title: s(&i.title), icon: kind_icon(i.kind), past: i.end <= t, current: i.start <= t && t < i.end }).collect());
        sync(&self.m.ticks, (0..8).map(|n| { let h = (self.cfg.cutoff + n * 3) % 24; Tick { x: n as f32 / 8.0, text: s(match h { 0 => "12 AM".into(), 12 => "Noon".into(), h if h < 12 => format!("{h} AM"), h => format!("{} PM", h - 12) }) } }).collect());

        // notes
        if let Some(root) = &self.root { if self.m.shelf.row_count() == 0 {
            let mut n = 0;
            sync(&self.m.shelf, SHELF.iter().filter_map(|(name, dir)| {
                let l: Vec<NoteRow> = vault::shortcuts(&self.notes, &self.cfg.pins, dir, *dir == "wiki", self.cfg.private).into_iter().filter(|x| root.join(&x.0).is_file()).map(|(p, why)| { n += 1; NoteRow { title: s(match vault::pretty(p.rsplit('/').next().unwrap_or(&p)) { t if t == "Index" => format!("{name} index"), t => t }), icon: icon(match why { vault::Why::Pinned => svg!("pin"), vault::Why::Plan => svg!("flag"), vault::Why::Index => svg!("library"), vault::Why::Newest => svg!("file-text") }), right: s(if n < 10 { n.to_string() } else { String::new() }), path: s(p), ..Default::default() } }).collect();
                (!l.is_empty()).then(|| Topic { name: s(*name), notes: ModelRc::new(VecModel::from(l)) })
            }).collect());
        } }
        let mut recent: Vec<&vault::Note> = self.notes.iter().filter(|n| (self.cfg.private || !n.private) && !n.path.starts_with("TaskNotes/") && !n.path.starts_with("daily/")).collect();
        recent.sort_by_key(|n| std::cmp::Reverse(n.modified));
        let rn = by_day(&recent[..recent.len().min(12)], t);
        sync(&self.m.recent, rn);
        let first = today - Duration::days(today.weekday().num_days_from_monday() as i64 + 7 * (LOG_WEEKS - 1));
        sync(&self.m.log, (0..LOG_WEEKS * 7).map(|n| {
            let d = first + Duration::days(n);
            match self.log.get(&d) { _ if d > today => Cell { level: -1, ..Default::default() }, None => Cell { today: d == today, ..Default::default() }, Some((l, c)) => Cell { today: d == today, level: *l as i32, title: s(format!("{}, {}", d.format("%b %-d"), match c { 0 => "daily note".into(), 1 => "1 session".into(), c => format!("{c} sessions") })), path: s(format!("daily/{d}.md")) } }
        }).collect());
        // A month's name stands under its first full week, and the next one keeps its distance.
        let mut col = -9;
        sync(&self.m.months, (0..LOG_WEEKS).filter_map(|w| { let d = first + Duration::days(7 * w); (d.day() <= 7 && w - col >= 3 && w < LOG_WEEKS - 1).then(|| { col = w; Tick { x: w as f32 / LOG_WEEKS as f32, text: s(d.format("%b").to_string()) } }) }).collect());
        sync(&self.m.cals, self.cals.iter().map(|c| NoteRow { title: s(if c.0.is_empty() { "Calendar" } else { &c.0 }), sub: s(if c.2.is_empty() { format!("{} in the next 2 weeks", one(c.1.iter().filter(|i| i.end > t && i.start < t + Duration::days(14)).count(), "event", "events")) } else { c.2.clone() }), ..Default::default() }).collect());

        let head_now = match (&nn.cur, &nn.next) {
            (Some(c), n) => Now { title: s(&c.title), line: s(range(c.start, c.end)), left: s(format!("{} left, until {}", span(c.end - t), clock(c.end))), hue: c.kind as i32, icon: kind_icon(c.kind), next: s(n.as_ref().map_or("", |n| &n.title)), next_line: s(n.as_ref().map_or(String::new(), |n| clock(n.start))), progress: (((t - c.start).num_seconds() as f32 / (c.end - c.start).num_seconds().max(1) as f32) * 300.0).round().max(1.0) / 300.0 },
            (None, Some(n)) => Now { title: s("Free time"), line: s(format!("until {}", clock(n.start))), left: s(format!("{} until {}", span(n.start - t), clock(n.start))), hue: Kind::Other as i32, icon: kind_icon(Kind::Other), next: s(&n.title), next_line: s(clock(n.start)), progress: 0.0 },
            _ => Now { title: s(t.format("%A").to_string()), line: s(if nn.prev.is_some() { "Nothing else planned" } else { "No agenda yet" }), hue: Kind::Other as i32, icon: kind_icon(Kind::Other), ..Default::default() },
        };
        let source = if self.cal_items().next().is_some() { "From your Google Calendar.".into() } else if let Some(r) = &self.routine {
            let upd = vault::date_of(&r.updated).map(|d| format!(", updated {}", d.format("%b %-d"))).unwrap_or_default();
            format!("From the weekly routine in your vault ({} week{upd}). It can't show one-off changes. Connect Google Calendar in Settings for those.", r.mode)
        } else { String::new() };
        let mut trouble: Vec<String> = [(&self.problem, true), (&self.todoist_err, self.todoist_on), (&self.google_err, self.google_on)].into_iter().filter(|x| x.1 && !x.0.is_empty()).map(|x| x.0).cloned().collect();
        trouble.extend(self.cals.iter().map(|c| c.2.clone()).filter(|e| !e.is_empty()));
        trouble.dedup();
        let opts = Opts { days: self.cfg.days, cutoff: self.cfg.cutoff, past: self.cfg.past, tasks: self.cfg.tasks, private: self.cfg.private, opacity: self.cfg.opacity, place: self.cfg.place, locked: self.cfg.locked, source: self.cfg.source, holidays: self.cfg.holidays, widget: self.cfg.widget && self.widget.is_some(), desk: self.cfg.desk, dash: self.dash.is_some(), autostart: self.dash.is_some() && win::autostart(), theme: self.cfg.theme, hue: self.cfg.hue, scene: self.cfg.scene };
        let (big, big_line) = if self.routine.is_none() && !self.has_calendar() { (String::new(), "No agenda yet".to_string()) } else { left_today(&self.day(today), t) };
        let due = |f: &dyn Fn(i64) -> bool| groups.iter().flat_map(|g| &g.1).filter(|k| k.due.is_some_and(|d| f((d - today).num_days()))).count();
        let late = due(&|n| n < 0);
        let late_line = if late > 0 { format!("{} late", one(late, "task", "tasks")) } else { String::new() };
        let under_line = [(due(&|n| n == 0), "due today"), (due(&|n| (1..=7).contains(&n)), "due this week")].iter().filter(|x| x.0 > 0).enumerate().map(|(i, x)| if i == 0 && late == 0 { format!("{} {}", one(x.0, "task", "tasks"), x.1) } else { format!("{} {}", x.0, x.1) }).collect::<Vec<_>>().join(", ");
        let google_app = self.dash.is_some() && secret::get(Slot::GoogleApp).is_some();
        sync(&self.m.sources, self.google.cals.iter().map(|c| Source { name: s(&c.name), on: c.shown }).collect());
        let writes = self.todoist_on && self.dash.is_some() && sign::todoist_writes();
        let page = if self.root.is_none() { 3 } else { self.page };
// The day runs past midnight, so 1 AM still belongs to the night of the day before.
        let when = if t.date() == today { format!("{}, {}", today.format("%A"), clock(t)) } else { format!("{} night, {}", today.format("%A"), clock(t)) };

        macro_rules! push { ($w:expr, $small:expr) => {{
            let g = $w.global::<Data>();
            $w.global::<Theme>().set_pref(self.cfg.theme); $w.global::<Theme>().set_hue(self.cfg.hue);
            if let Some(x) = scene::scene(self.cfg.scene, self.cfg.hue, $w.global::<Theme>().get_dark(), $small) { let a = $w.global::<Art>(); a.set_scene(x.ground); a.set_sky(x.sky); a.set_top(x.top); a.set_bottom(x.bottom); }
            g.set_date(s(today.format("%a, %b %-d").to_string())); g.set_day(s(today.format("%-d").to_string())); g.set_month(s(today.format("%b").to_string())); g.set_late_line(s(&late_line)); g.set_topic_name(s(&self.topic)); g.set_topic_line(s(&self.topic_line)); g.set_count(s(&big)); g.set_count_line(s(&big_line)); g.set_under_line(s(&under_line)); g.set_clock(s(&when)); g.set_now(head_now.clone()); g.set_needle((pos(t) * 1440.0).round() / 1440.0);
            g.set_opts(opts.clone()); g.set_problem(s(trouble.join(" "))); g.set_page(page); g.set_source_line(s(&source));
            g.set_note_path(s(&self.note_path)); g.set_note_pinned(self.cfg.pins.contains(&self.note_path)); g.set_can_go_back(self.trail.len() > 1); g.set_search_line(s(&self.search_line));
            g.set_vault(s(self.root.as_ref().map_or(String::new(), |r| r.display().to_string()))); g.set_vault_error(s(&self.vault_err));
            g.set_calendar_error(s(&self.cal_err)); g.set_todoist_error(s(&self.todoist_err));
            g.set_calendar_line(s("Or one calendar without a client file: in Google Calendar on the web, open Settings, pick the calendar, then Integrate calendar, and copy the Secret address in iCal format. Anyone who has that address can read the calendar, so paste it only here."));
            g.set_todoist_on(self.todoist_on); g.set_todoist_writes(writes); g.set_signing(self.signing); g.set_start_error(s(&self.start_err));
            g.set_google_state(if self.google_on { 2 } else if google_app { 1 } else { 0 }); g.set_google_error(s(&self.google_err));
            g.set_google_line(s(if self.google_on && self.google.cals.is_empty() && self.google_err.is_empty() { "Connected. Reading your calendars.".into() } else if self.google_on { format!("Connected: {} and {}. {}", one(self.google.cals.len(), "calendar", "calendars"), one(self.google.tasks.len(), "open Google task", "open Google tasks"), self.google.note) } else if google_app { "The client file is in place. Sign in, and tick both boxes on Google's page: calendars and tasks.".into() } else { "Brings in every calendar in your account and your Google tasks. Google wants a client file for that, made once:\n1. In Google Cloud, make a project and enable the Google Calendar API and the Google Tasks API.\n2. In Google Auth Platform, choose External and add yourself as a test user.\n3. Under Clients, create one of the type Desktop app and download its JSON file.\nThe README has these steps in full.".to_string() }));
            g.set_todoist_line(s(if self.todoist_on { format!("Connected, {}. {}", one(self.todoist.len(), "open task", "open tasks"), if writes { "You can tick off, add and edit them in every window." } else { "So far the app can only read them. Sign in once more to tick off, add and edit them here." }) } else { "Sign in on Todoist's own page. The app asks to read and change your tasks, so you can tick them off, add and edit them here. It can't delete them.".into() }));
            g.set_version(s(concat!("Vault Desk ", env!("CARGO_PKG_VERSION"), ". Made with Slint. Icons by Lucide, font Google Sans Flex.")));
        }} }
        if let Some(w) = &self.widget { push!(w, true); w.global::<Data>().set_panel(self.side.kind); }
        if let Some(p) = &self.panel { push!(p, false); }
        self.draw_panel(t, today, &groups);
        if let Some(d) = &self.dash { push!(d, false); }
        self.show_edits();
        // Only what changed reaches the menu.
        #[cfg(windows)]
        if let Some(t) = &self.tray { t.set_shown(self.cfg.widget && self.widget.is_some()); t.set_locked(self.cfg.locked); t.set_only_todoist(self.only_todoist()); t.set_todoist(self.todoist_on); }
    }

    // ---------- opening and closing windows ----------
    fn show_widget(&mut self) {
        if self.widget.is_none() {
            NEXT_IS_WIDGET.set(true);
            let Ok(w) = Widget::new() else { return };
            bind!(w, self);
            w.global::<Data>().set_here(0); w.global::<Data>().set_widget_rows(ModelRc::from(self.m.widget.clone()));
            art!(w);
            w.set_i_lock(icon(svg!("lock"))); w.set_i_unlock(icon(svg!("lock-open"))); w.set_i_cal(icon(svg!("calendar-days")));
            w.set_i_tasks(icon(svg!("clipboard-list"))); w.set_i_theme(icon(svg!("sun-moon"))); w.set_i_refresh(icon(svg!("refresh-cw"))); w.set_i_dash(icon(svg!("layout-dashboard")));
            self.widget = Some(w);
        }
        let w = self.widget.as_ref().unwrap();
        match self.cfg.geo {
            Some((x, y, cw, ch)) if on_screen(x, y) => { w.window().set_size(slint::PhysicalSize::new(cw, ch)); w.window().set_position(slint::PhysicalPosition::new(x, y)); }
            _ => if let Some((x, y, cw, ch)) = first_place() { w.window().set_size(slint::PhysicalSize::new(cw, ch)); w.window().set_position(slint::PhysicalPosition::new(x, y)); }
        }
        self.cfg.widget = true;
        self.draw();
        let w = self.widget.as_ref().unwrap();
        let _ = w.show();
        w.window().on_winit_window_event({ let mut first = true; move |_, e| {
            if matches!(e, winit::event::WindowEvent::Moved(_) | winit::event::WindowEvent::Resized(_)) { Timer::single_shot(std::time::Duration::ZERO, || { with(|a| { a.place_panel(); if a.cfg.dash_spot.is_none() { a.place_dash(); } }); }); }
            if first && matches!(e, winit::event::WindowEvent::RedrawRequested) { first = false; Timer::single_shot(std::time::Duration::ZERO, || mark("frame")); }
            EventResult::Propagate
        }});
        Timer::single_shot(std::time::Duration::ZERO, || { with(|a| a.style()); });
    }
    /// Back to the saved place, or to the one the widget had the first time.
    fn reset_place(&mut self) {
        if self.widget.is_none() || !self.cfg.widget { self.show_widget(); }
        let Some((x, y, cw, ch)) = self.cfg.home.filter(|h| on_screen(h.0, h.1)).or_else(first_place) else { return };
        let w = self.widget.as_ref().unwrap();
        w.window().set_size(slint::PhysicalSize::new(cw, ch)); w.window().set_position(slint::PhysicalPosition::new(x, y));
        self.cfg.geo = Some((x, y, cw, ch)); self.cfg.dash_spot = None; self.cfg.save(); self.style(); self.place_panel(); self.place_dash();
    }
    fn win(&self, n: i32) -> Option<&slint::Window> { match n { 2 => self.dash.as_ref().map(|d| d.window()), 1 => self.panel.as_ref().map(|p| p.window()), _ => self.widget.as_ref().map(|w| w.window()) } }
    fn keep_place(&mut self) {
        if let Some(w) = &self.widget { let (p, z) = (w.window().position(), w.window().size()); self.cfg.geo = Some((p.x, p.y, z.width, z.height)); self.cfg.home = self.cfg.geo; self.cfg.save(); }
    }
    fn style(&self) { self.style_soon(40); }
    /// A window that was only just opened can take a moment to exist for Windows, so this tries again until it does.
    /// Without it, the panel would get lost after Show desktop.
    fn style_soon(&self, tries: u32) {
        let (p, o) = (self.cfg.place, self.cfg.opacity);
        let mut ok = self.widget.as_ref().filter(|_| self.cfg.widget).is_none_or(|w| win::style_widget(w.window(), 0, p, o));
        ok &= self.panel.as_ref().is_none_or(|w| win::style_widget(w.window(), 1, p, o));
        ok &= self.dash.as_ref().filter(|_| self.cfg.desk).is_none_or(|w| win::style_widget(w.window(), 2, p, o));
        if !ok && tries > 0 { Timer::single_shot(std::time::Duration::from_millis(25), move || { with(|a| a.style_soon(tries - 1)); }); }
    }
    fn show_dash(&mut self) {
        // Notes change outside the app, so the lists are read again when the dashboard comes up.
        if self.notes_at.elapsed().as_secs() > 5 && !self.notes.is_empty() { self.load_notes(); }
        let desk = self.cfg.desk;
        // In the same place the dashboard would cover the calendar while its button still says it's open.
        if desk && self.dash.is_none() && self.panel.is_some() && !self.cfg.dash_spot.zip(self.win(1).map(|w| (w.position(), w.size()))).is_some_and(|(d, (p, z))| d.0 >= p.x + z.width as i32 || p.x >= d.0 + d.2 as i32 || d.1 >= p.y + z.height as i32 || p.y >= d.1 + d.3 as i32) { post(|a| a.close_panel()); }
        if desk { win::opened(2); } else { win::in_front(false); }
        if let Some(d) = &self.dash { let _ = d.show(); win::to_front(d.window()); return; }
        NEXT_IS_WIDGET.set(desk);
        let Ok(d) = Dash::new() else { return };
        bind!(d, self);
        let g = d.global::<Data>(); g.set_here(2);
        macro_rules! m { ($($set:ident $f:ident),*) => { $( g.$set(ModelRc::from(self.m.$f.clone())); )* } }
        m!(set_day_rows day, set_task_rows tasks, set_tabs tabs, set_ribbon ribbon, set_ticks ticks, set_shelf shelf, set_pills pills, set_note_back backs, set_recent recent, set_hits hits, set_log log, set_note note, set_note_links links, set_calendars cals, set_topic topic, set_months months, set_google_cals sources);
        art!(d);
        d.set_i_refresh(icon(svg!("refresh-cw"))); d.set_i_settings(icon(svg!("settings"))); d.set_i_theme(icon(svg!("sun-moon")));
        // Closing gives the dashboard's memory back. The widget and the tray icon stay.
        d.window().on_close_requested(|| { post(|a| a.close_dash()); slint::CloseRequestResponse::HideWindow });
        self.dash = Some(d); self.dash_new = std::time::Instant::now();
        if !self.cfg.dash_open { self.cfg.dash_open = true; self.cfg.save(); }
        self.draw();
        self.place_dash();
        let _ = self.dash.as_ref().unwrap().show();
        if desk { Timer::single_shot(std::time::Duration::ZERO, || { with(|a| { a.place_dash(); a.style(); }); }); }
    }

    // ---------- reading ----------
    fn load_vault(&self) {
        let Some(root) = self.root.clone() else { return };
        std::thread::spawn(move || {
            SIGN.store(vault::signature(&root), Ordering::Relaxed);
            let (tasks, routine) = (vault::tasks(&root), vault::routine(&root));
            post(move |a| {
                a.problem.clear();
                match tasks { Ok(t) => { a.tasks = t; let n = a.cfg.ticked.len(); let open = &a.tasks.open; a.cfg.ticked.retain(|k| open.iter().any(|v| agenda::ticked_key(v) == *k)); if a.cfg.ticked.len() != n { a.cfg.save(); } } Err(e) => a.problem = e }
                match routine { Ok(r) => a.routine = Some(r), Err(e) => { a.routine = None; if !a.has_calendar() { a.problem = format!("{} {e}", a.problem).trim().into(); } } }
                a.draw(); mark("data");
            });
        });
    }
    fn load_notes(&self) {
        let Some(root) = self.root.clone() else { return };
        std::thread::spawn(move || {
            let (n, l) = (vault::notes(&root), vault::daily_log(&root));
            post(move |a| { a.notes = std::sync::Arc::new(n); a.notes_at = std::time::Instant::now(); a.log = l; a.m.shelf.set_vec(vec![]); if a.page == 4 { let p = a.topic.clone(); a.fill_topic(&p); } a.draw(); mark("notes"); });
        });
    }
    fn load_net(&mut self) {
        self.last_net.set(Some(std::time::SystemTime::now()));
        let today = self.today();
        for n in 0..self.cfg.calendars {
            std::thread::spawn(move || {
                let r = secret::get(Slot::Calendar(n)).ok_or("The key for this calendar is gone. Connect it again in Settings.".to_string()).and_then(|k| net::calendar(&k, today));
                post(move |a| { if let Some(c) = a.cals.get_mut(n as usize) { match r { Ok(x) => *c = (x.name, x.items, String::new()), Err(e) => c.2 = e } } a.draw(); mark("calendar"); });
            });
        }
        if self.google_on {
            let (on, off) = (self.cfg.cal_on.clone(), self.cfg.cal_off.clone());
            std::thread::spawn(move || {
                let r = sign::google_access().and_then(|k| net::google(&k, today, &on, &off));
                post(move |a| { if !a.google_on { return; } match r { Ok(g) => { a.google = g; a.google_err.clear(); } Err(e) => a.google_err = e } a.draw(); mark("google"); });
            });
        }
        self.load_todoist();
    }
    fn load_todoist(&mut self) {
        if !self.todoist_on { return; }
        // While a change is on its way the list would come back without it, so it is read afterwards.
        if self.edits.waiting() { self.edits.again = true; return; }
        let at = self.edits.done;
        std::thread::spawn(move || {
            let r = sign::todoist_access().and_then(|k| net::todoist(&k));
            post(move |a| {
                if !a.todoist_on { return; }
                if a.edits.waiting() || a.edits.done != at { a.load_todoist(); return; }
                match r { Ok((t, l)) => { a.todoist = t; a.projects = l; a.todoist_err.clear(); a.fresh(); } Err(e) => a.todoist_err = e }
                a.draw(); mark("todoist");
            });
        });
    }
    fn tick(&mut self) {
        if let Some(root) = self.root.clone() {
            std::thread::spawn(move || { let n = vault::signature(&root); if n != SIGN.swap(n, Ordering::Relaxed) { post(|a| { a.load_vault(); a.load_notes(); }); } });
        }
        win::check_place(); self.note_dash();
        if self.dash.is_some() && self.notes_at.elapsed().as_secs() > 300 { self.notes_at = std::time::Instant::now(); self.load_notes(); }
        if let Some(w) = self.widget.as_ref().filter(|_| self.cfg.widget) {
            let (p, z) = (w.window().position(), w.window().size());
            let g = Some((p.x, p.y, z.width, z.height));
            if g != self.cfg.geo && z.width > 0 && p.x > -30000 { self.cfg.geo = g; self.cfg.save(); }
        }
        // Every 15 minutes by the clock, so it also catches up right after sleep. Once a minute while something can't be reached.
        let age = self.last_net.get().and_then(|t| t.elapsed().ok()).map_or(u64::MAX, |d| d.as_secs());
        // A key that was refused stays refused, so only a lost connection is tried again soon.
        let failing = [&self.todoist_err, &self.google_err].into_iter().chain(self.cals.iter().map(|c| &c.2)).any(|e| e.contains("right now"));
        if age >= if failing { 60 } else { 15 * 60 } { self.load_net(); }
        self.draw();
    }

    // ---------- what the buttons do ----------
    fn open(&mut self, path: &str, back: bool) {
        let Some(root) = self.root.clone() else { return };
        self.show_dash(); self.end_search();
        if let Some(name) = path.strip_prefix("topic:") {
            if back { self.trail.pop(); } else { self.trail.clear(); self.trail.push(path.into()); }
            self.fill_topic(name); self.page = 4; self.draw(); return;
        }
        if back { self.trail.pop(); } else if self.trail.last().is_none_or(|p| p != path) { self.trail.push(path.into()); }
        let doc = vault::open_note(&root, path).unwrap_or_else(|e| vault::Doc { blocks: vec![(vault::Bk::Title, 0, vault::pretty(path.rsplit('/').next().unwrap_or(path))), (vault::Bk::Para, 0, e)], links: vec![] });
        self.m.note.set_vec(doc.blocks.into_iter().map(|(k, d, t)| Block { kind: k as i32, depth: d, cells: if matches!(k, vault::Bk::Row | vault::Bk::RowHead) { ModelRc::new(VecModel::from(t.split('\u{1f}').map(s).collect::<Vec<_>>())) } else { ModelRc::default() }, text: s(t) }).collect::<Vec<_>>());
        self.m.links.set_vec(doc.links.into_iter().filter_map(|(n, p)| vault::resolve(&root, &self.notes, &p).filter(|p| self.cfg.private || !vault::is_private(p)).map(|p| NoteRow { title: s(if n.contains(' ') { n } else { vault::pretty(&n) }), ..note_row(&p) })).collect::<Vec<_>>());
        round(&self.m.links); self.m.backs.set_vec(vec![]);
        let (notes, private, p) = (self.notes.clone(), self.cfg.private, path.to_string());
        std::thread::spawn(move || {
            let l = vault::linked_from(&root, &notes, &p, private);
            post(move |a| if a.note_path == p { let mut v: Vec<NoteRow> = l.iter().take(40).map(|p| note_row(p)).collect(); stack_notes(&mut v); a.m.backs.set_vec(v); mark("backlinks"); });
        });
        self.note_path = path.into(); self.page = 1; self.draw();
    }
    fn fill_topic(&mut self, name: &str) {
        let Some((_, dir)) = SHELF.iter().find(|x| x.0 == name) else { return };
        let start = format!("{dir}/");
        let mut l: Vec<&vault::Note> = self.notes.iter().filter(|n| n.path.starts_with(&start) && (self.cfg.private || !n.private)).collect();
        l.sort_by_key(|n| std::cmp::Reverse(n.modified));
        const MOST: usize = 80;
        self.topic_line = match l.len() { 1 => "1 note".into(), n if n > MOST => format!("{n} notes, newest {MOST} shown"), n => format!("{n} notes, newest first") };
        self.topic = name.into();
        self.m.topic.set_vec(by_day(&l[..l.len().min(MOST)], now()));
    }
    fn end_search(&mut self) {
        SEARCH.fetch_add(1, Ordering::Relaxed); // a search that is still running no longer counts
        self.asked.clear(); self.hits_for.clear(); self.eager = false; self.m.hits.set_vec(vec![]); self.search_line.clear();
        if let Some(d) = &self.dash { d.global::<Data>().set_query(s("")); }
    }
    /// Enter opens the first hit of the words that stand in the box, also when they are still being looked up.
    fn open_first(&mut self) {
        if self.asked.is_empty() { return; }
        if self.asked != self.hits_for { self.eager = true; return; }
        if let Some(h) = self.m.hits.row_data(0) { self.open(&h.path, false); }
    }
    fn set_opt(&mut self, k: &str, v: i32) {
        if k == "desk" {
            // Closed before the switch: a window's size and place are never taken for the ones on the desktop.
            self.close_dash(); self.cfg.desk = v != 0; self.cfg.save();
            post(|a| { a.show_dash(); a.page = 2; a.draw(); }); return;
        }
        let c = &mut self.cfg;
        match k {
            "days" => c.days = v.clamp(1, 7), "cutoff" => c.cutoff = v.clamp(0, 8), "past" => c.past = v != 0, "tasks" => c.tasks = v != 0, "private" => c.private = v != 0,
            "opacity" => c.opacity = v.clamp(40, 100), "place" => c.place = v.clamp(0, 2), "locked" => c.locked = v != 0, "theme" => c.theme = v.clamp(0, 2), "hue" => c.hue = v.clamp(0, 3), "month" => { c.month = v != 0; } "board" => c.board = v.clamp(0, 2), "scene" => c.scene = v.clamp(0, 3), "show" => c.show = v.clamp(0, 3), "source" => c.source = v.clamp(0, 1), "ticked" => c.ticked.clear(), "holidays" => c.holidays = v != 0,
            "autostart" => { self.start_err = win::set_autostart(v != 0).err().unwrap_or_default(); #[cfg(windows)] if let Some(t) = &self.tray { t.set_starts(win::autostart()); } } _ => {}
        }
        c.save(); self.draw(); self.style();
    }
    fn set_vault(&mut self, p: &str) {
        let p = PathBuf::from(p.trim().trim_matches('"'));
        if !vault::looks_like_vault(&p) { self.vault_err = "That folder isn't an Obsidian vault: it has no .obsidian or TaskNotes folder inside.".into(); self.draw(); return; }
        self.vault_err.clear(); self.cfg.vault = p.display().to_string(); self.cfg.save();
        self.root = Some(p); self.tasks = Default::default(); self.routine = None; self.notes = Default::default(); self.log.clear(); self.m.shelf.set_vec(vec![]);
        self.load_vault(); self.load_notes(); self.draw();
    }
    fn search(&mut self, q: &str) {
        let id = SEARCH.fetch_add(1, Ordering::Relaxed) + 1;
        let (Some(root), q) = (self.root.clone(), q.trim().to_string()) else { return };
        self.asked = q.clone(); self.eager = false;
        if q.is_empty() { self.end_search(); self.draw(); return; }
        let (notes, private) = (self.notes.clone(), self.cfg.private);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(90)); // wait for the typing to pause
            if SEARCH.load(Ordering::Relaxed) != id { return; }
            let hits = vault::search(&root, &notes, &q, private);
            post(move |a| {
                if SEARCH.load(Ordering::Relaxed) != id { return; }
                a.search_line = match hits.len() { 0 => format!("No note matches “{q}”."), 30 => "The 30 best matches".into(), 1 => "1 match".into(), n => format!("{n} matches") };
                if !private { a.search_line.push_str(if hits.is_empty() { " Private notes are left out." } else { ", private notes left out" }); }
                a.m.hits.set_vec(hits.into_iter().map(|h| { let n = note_row(&h.path); if h.snippet.is_empty() { n } else { NoteRow { right: s(n.sub.split(',').next().unwrap_or("")), sub: s(h.snippet), ..n } } }).collect::<Vec<_>>()); a.hits_for = q.clone(); round(&a.m.hits);
                a.draw(); mark("search"); if a.eager { a.eager = false; a.open_first(); }
            });
        });
    }
    fn add_calendar(&mut self, link: &str) {
        match net::check_calendar_link(link) {
            Err(e) => self.cal_err = e,
            Ok(_) if self.cfg.calendars >= 9 => self.cal_err = "Nine calendars is the most this version takes.".into(),
            Ok(k) => if secret::set(Slot::Calendar(self.cfg.calendars), &k) { self.cal_err.clear(); self.cfg.calendars += 1; self.cals.push(("Reading".into(), vec![], String::new())); self.cfg.save(); self.load_net(); } else { self.cal_err = "Windows wouldn't store that key.".into() },
        }
        self.draw();
    }
    fn remove_calendar(&mut self, i: usize) {
        if i >= self.cals.len() { return; }
        // Move the later ones down by one, so the slots stay in a row.
        for n in i as u8..self.cfg.calendars - 1 { if let Some(k) = secret::get(Slot::Calendar(n + 1)) { secret::set(Slot::Calendar(n), &k); } }
        self.cfg.calendars -= 1; secret::delete(Slot::Calendar(self.cfg.calendars)); self.cals.remove(i); self.cfg.save(); self.draw();
    }
    // ---------- signing in ----------
    fn pick_google_file(&mut self) {
        std::thread::spawn(|| {
            let Some(p) = win::pick_json() else { return };
            let r = std::fs::metadata(&p).ok().filter(|m| m.len() < 20_000).and_then(|_| std::fs::read_to_string(&p).ok()).ok_or("That file couldn't be read.".to_string()).and_then(|x| sign::google_file(&x));
            post(move |a| {
                match r { Ok(k) => { a.google_err = if secret::set(Slot::GoogleApp, &k) { String::new() } else { "Windows wouldn't store that client.".into() }; } Err(e) => a.google_err = e }
                a.draw();
            });
        });
    }
    /// `who` is 1 for Google and 2 for Todoist. The rest happens in the browser.
    fn sign_in(&mut self, who: i32) {
        self.signing = who; if who == 1 { self.google_err.clear(); } else { self.todoist_err.clear(); }
        std::thread::spawn(move || {
            let r = if who == 1 { sign::google() } else { sign::todoist() };
            post(move |a| {
                // An empty message means that a newer sign-in or Cancel took over.
                if r.as_ref().is_err_and(|e| e.is_empty()) { return; }
                a.signing = 0;
                match r {
                    Ok(()) if who == 1 => a.google_on = true, Ok(()) => { a.todoist_on = true; secret::delete(Slot::Todoist); }
                    Err(e) if who == 1 => a.google_err = e, Err(e) => a.todoist_err = e,
                }
                mark("signed"); a.load_net(); a.draw(); if let Some(d) = &a.dash { win::to_front(d.window()); }
            });
        });
        self.draw();
    }
    fn google_cal(&mut self, i: usize, on: bool) {
        let Some(c) = self.google.cals.get_mut(i) else { return };
        let id = c.id.clone(); c.shown = on; if !on { c.items.clear(); }
        self.cfg.cal_on.retain(|x| *x != id); self.cfg.cal_off.retain(|x| *x != id);
        if on { self.cfg.cal_on.push(id); } else { self.cfg.cal_off.push(id); }
        self.cfg.save(); if on { self.load_net(); } self.draw();
    }
    fn set_todoist(&mut self, key: &str) {
        match net::check_todoist_key(key) { Err(e) => self.todoist_err = e, Ok(k) => if secret::set(Slot::Todoist, &k) { self.todoist_err.clear(); self.todoist_on = true; self.load_net(); } else { self.todoist_err = "Windows wouldn't store that key.".into() } }
        self.draw();
    }
}
/// First run: a tall strip at the right edge, like the widget it takes after.
fn first_place() -> Option<(i32, i32, u32, u32)> {
    let (_, top, right, bottom) = win::work_area()?;
    let h = ((bottom - top) * 7 / 10).max(420); let cw = (h / 2).clamp(360, 520);
    Some((right - cw - 16, bottom - h - 16, cw as u32, h as u32))
}
fn folder(p: &str) -> String { p.rsplit_once('/').map_or("Vault".into(), |x| x.0.replace('/', ", ").replace(['-', '_'], " ")) }

#[cfg(windows)]
fn on_screen(x: i32, y: i32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let g = |i| unsafe { GetSystemMetrics(i) };
    let (l, t) = (g(SM_XVIRTUALSCREEN), g(SM_YVIRTUALSCREEN));
    x > l - 200 && y > t - 20 && x < l + g(SM_CXVIRTUALSCREEN) - 60 && y < t + g(SM_CYVIRTUALSCREEN) - 60
}
#[cfg(not(windows))]
fn on_screen(_: i32, _: i32) -> bool { true }

macro_rules! art { ($w:expr) => {{ let a = $w.global::<Art>(); a.set_scallop(icon(svg!("scallop"))); a.set_wave(icon(svg!("wave"))); a.set_search(icon(svg!("search"))); a.set_chevron(icon(svg!("chevron-right"))); a.set_down(icon(svg!("chevron-down"))); a.set_back(icon(svg!("arrow-left"))); a.set_close(icon(svg!("x"))); a.set_check(icon(svg!("check"))); a.set_plus(icon(svg!("plus"))); a.set_chevron_left(icon(svg!("chevron-left"))); a.set_home(icon(svg!("house"))); }} }
use art;
/// Both windows offer the same actions.
macro_rules! bind { ($w:expr, $app:expr) => {{
    let g = $w.global::<Act>();
    g.on_open_note(|p| { with(|a| a.open(&p, false)); });
    g.on_open_link(|l| if l.starts_with("https://app.todoist.com/") || l == "https://console.cloud.google.com/auth/clients" { win::open(&l) });
    g.on_open_in_obsidian(|| { with(|a| if let Some(r) = &a.root {
        let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_./".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
        win::open(&format!("obsidian://open?vault={}&file={}", enc(&r.file_name().unwrap_or_default().to_string_lossy()), enc(a.note_path.trim_end_matches(".md"))));
    }); });
    g.on_back(|| { with(|a| if a.trail.len() > 1 { let p = a.trail[a.trail.len() - 2].clone(); a.open(&p, true); }); });
    g.on_pin_note(|| { with(|a| { let p = a.note_path.clone(); if a.cfg.pins.contains(&p) { a.cfg.pins.retain(|x| *x != p); } else { a.cfg.pins.push(p); } a.cfg.save(); a.m.shelf.set_vec(vec![]); a.draw(); }); });
    g.on_close_note(|| { with(|a| { a.page = 0; a.trail.clear(); a.draw(); }); });
    g.on_pick_day(|i| { with(|a| { a.pick = i as i64; a.draw(); }); });
    g.on_pick_pill(|i| { with(|a| { a.pill = i as usize; a.draw(); }); });
    g.on_fold(|id| { with(|a| { if a.cfg.folded.iter().any(|f| f == id.as_str()) { a.cfg.folded.retain(|f| f != id.as_str()); } else { a.cfg.folded.push(id.to_string()); } a.cfg.save(); a.draw(); }); });
    g.on_open_first(|| { with(|a| a.open_first()); });
    g.on_open_topic(|n| { with(|a| a.open(&format!("topic:{n}"), false)); });
    g.on_show_late(|| { with(|a| { a.end_search(); a.pill = LATE; a.page = 0; a.trail.clear(); a.draw(); }); });
    g.on_open_shelf(|n| { with(|a| { let p = a.m.shelf.iter().flat_map(|t| t.notes.iter().collect::<Vec<_>>()).nth((n - 1).max(0) as usize).map(|x| x.path); if let Some(p) = p { a.open(&p, false); } }); });
    g.on_refresh(|| { with(|a| { a.load_vault(); a.load_notes(); a.load_net(); }); });
    g.on_dashboard(|| { with(|a| a.show_dash()); });
    g.on_toggle_dash(|| post(|a| if a.dash.is_some() && a.cfg.desk { a.close_dash(); } else { a.show_dash(); }));
    g.on_repaint(|| { with(|a| a.draw()); });
    g.on_settings(|| { with(|a| { a.end_search(); a.page = if a.page == 2 { 0 } else { 2 }; a.draw(); }); });
    g.on_search(|q| { with(|a| a.search(&q)); });
    g.on_set_opt(|k, v| { with(|a| a.set_opt(&k, v)); });
    g.on_set_vault(|p| { with(|a| a.set_vault(&p)); });
    g.on_add_calendar(|l| { with(|a| a.add_calendar(&l)); });
    g.on_remove_calendar(|i| { with(|a| a.remove_calendar(i as usize)); });
    g.on_set_todoist(|k| { with(|a| a.set_todoist(&k)); });
    g.on_drop_todoist(|| { with(|a| { sign::todoist_out(); a.todoist_on = false; a.todoist.clear(); a.projects.clear(); a.close_form(); a.todoist_err.clear(); a.draw(); }); });
    g.on_drag(|n, shift| { with(|a| if shift || !a.cfg.locked { if let Some(w) = a.win(n) { w.with_winit_window(|w: &winit::window::Window| { let _ = w.drag_window(); }); } }); });
    g.on_resize(|n| { with(|a| if !a.cfg.locked { if let Some(w) = a.win(n) { w.with_winit_window(|w: &winit::window::Window| { let _ = w.drag_resize_window(winit::window::ResizeDirection::SouthEast); }); } }); });
    g.on_hide_widget(|| toggle_widget());
    g.on_google_file(|| { with(|a| a.pick_google_file()); });
    g.on_sign_in(|n| { with(|a| a.sign_in(n)); });
    g.on_sign_cancel(|| { with(|a| { sign::cancel(); a.signing = 0; a.draw(); }); });
    g.on_google_out(|| { with(|a| { sign::google_out(); a.google_on = false; a.google = Default::default(); a.google_err.clear(); a.draw(); }); });
    g.on_google_cal(|i, on| { with(|a| a.google_cal(i as usize, on)); });
    g.on_reset_place(|| post(|a| a.reset_place()));
    g.on_keep_place(|| { with(|a| a.keep_place()); });
    g.on_show_panel(|k| post(move |a| a.show_panel(k)));
    g.on_close_panel(|| post(|a| a.close_panel()));
    g.on_cal_move(|n| { with(|a| a.cal_move(n)); });
    g.on_cal_pick(|n| { with(|a| a.cal_pick(n)); });
    g.on_panel_search(|q| { with(|a| a.panel_search(&q)); });
    g.on_panel_enter(|| { with(|a| a.panel_enter()); });
    g.on_open_settings(|| { with(|a| { a.show_dash(); a.end_search(); a.page = 2; a.draw(); }); });
    g.on_tick(|w, i| { with(|a| a.tick_off(w, &i)); });
    g.on_edit(|w, i| { with(|a| a.edit(w, &i)); });
    g.on_new_task(|w, p, d, up| { with(|a| a.new_task(w, &p, d, &up)); });
    g.on_save_form(|| { with(|a| a.save_form()); });
    // The form goes away while its own button still runs, so that waits for the next turn.
    g.on_close_form(|| post(|a| a.close_form()));
    g.on_toast_act(|| { with(|a| a.toast_act()); });
    g.on_hush(|| { with(|a| a.hush()); });
    g.on_quit(|| { let _ = slint::quit_event_loop(); });
}} }
use bind;
fn toggle_widget() { with(|a| { if a.cfg.widget && a.widget.is_some() { let _ = a.widget.as_ref().unwrap().hide(); a.cfg.widget = false; a.close_panel(); } else { a.show_widget(); } a.cfg.save(); a.draw(); }); }

fn main() -> Result<(), slint::PlatformError> {
    mark("main");
    if !win::only_one(|| post(|a| a.show_dash())) { return Ok(()); }
    let quiet = std::env::args().any(|a| a == "--startup");
    // Drawn by the processor: no graphics driver to load, which is most of the memory a small window costs.
    slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into())
        .with_winit_window_attributes_hook(|a| {
            #[cfg(windows)]
            if NEXT_IS_WIDGET.get() { use winit::platform::windows::WindowAttributesExtWindows; return a.with_skip_taskbar(true).with_undecorated_shadow(true); }
            a
        }).select()?;
    // After an update from another folder, Windows still starts this copy and not the old one.
    if win::autostart() { let _ = win::set_autostart(true); }
    let mut cfg = Config::load();
    let saved = PathBuf::from(&cfg.vault);
    let root = if !cfg.vault.is_empty() && vault::looks_like_vault(&saved) { Some(saved) } else { vault::find_vault() };
    if let Some(r) = &root { cfg.vault = r.display().to_string(); }
    let (widget, n) = (cfg.widget, cfg.calendars);
    let app = App {
        cfg, root, widget: None, dash: None, tray: None, panel: None, side: Default::default(), dash_at: None, m: Models::default(), tasks: Default::default(), routine: None, problem: String::new(), notes: Default::default(), log: HashMap::new(),
        cals: (0..n).map(|_| ("Reading".into(), vec![], String::new())).collect(), todoist: vec![], projects: vec![], edits: Default::default(), todoist_on: secret::get(Slot::Todoist).is_some() || secret::get(Slot::TodoistSign).is_some(), todoist_err: String::new(),
        google: Default::default(), google_on: secret::get(Slot::Google).is_some(), google_err: String::new(), signing: 0, start_err: String::new(),
        hits_for: String::new(), asked: String::new(), eager: false, topic: String::new(), topic_line: String::new(), notes_at: std::time::Instant::now(), dash_new: std::time::Instant::now(),
        pick: 0, pill: 0, page: 0, trail: vec![], note_path: String::new(), search_line: String::new(), vault_err: String::new(), cal_err: String::new(), last_net: StdCell::new(None),
    };
    APP.with(|a| *a.borrow_mut() = Some(app));
    with(|a| {
        a.load_vault();
        if widget { a.show_widget(); }
        if !quiet || !widget || a.root.is_none() || (a.cfg.desk && a.cfg.dash_open) { a.show_dash(); }
        if quiet { win::in_front(false); }
        a.load_notes(); a.load_net();
    });
    #[cfg(windows)]
    if cfg!(feature = "testkit") && std::env::var_os("VAULTDESK_NOTRAY").is_some() {} else if let Ok(t) = Tray::new() {
        t.on_dashboard(|| { with(|a| a.show_dash()); }); t.on_widget(toggle_widget); t.on_reset(|| { with(|a| a.reset_place()); }); t.set_starts(win::autostart());
        t.set_shown(widget); t.set_locked(with(|a| a.cfg.locked).unwrap_or(true)); t.on_source(|| { with(|a| { let v = 1 - a.cfg.source; a.set_opt("source", v); }); }); t.on_lock(|| { with(|a| { let l = !a.cfg.locked; a.set_opt("locked", l as i32); }); });
        t.on_start(|| { with(|a| { let on = !win::autostart(); a.set_opt("autostart", on as i32); if !a.start_err.is_empty() { a.show_dash(); a.page = 2; a.draw(); } }); }); t.on_refresh(|| { with(|a| { a.load_vault(); a.load_notes(); a.load_net(); }); }); t.on_quit(|| { let _ = slint::quit_event_loop(); });
        if t.show().is_ok() { with(|a| a.tray = Some(t)); }
    }
    let beat = Timer::default();
    beat.start(TimerMode::Repeated, std::time::Duration::from_secs(10), || { with(|a| a.tick()); });
    let r = slint::run_event_loop_until_quit();
    with(|a| { a.note_dash(); a.cfg.save(); });
    APP.with(|a| a.borrow_mut().take());
    r
}
