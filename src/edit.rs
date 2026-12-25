//! Changing Todoist from the windows: ticking off, adding and editing a task. The vault is never written to.
use crate::agenda::{self, due_on, ticked_key};
use crate::net::{self, Change, Due};
use crate::*;
use std::sync::mpsc;
use std::time::Instant;

type Work = Box<dyn FnOnce() + Send>;
/// The message at the foot of a window. `win` is that window: 0 the widget, 1 the panel, 2 the dashboard.
#[derive(Default)]
struct Toast { win: i32, text: String, act: &'static str, bad: bool, id: u64 }
struct Gone { id: String, at: Instant, /// It repeats, so it comes back with its next date.
    back: bool }
/// What the open form is about. With an empty id it makes a new task.
#[derive(Clone, Default)]
struct Form { win: i32, id: String, live: vault::Live, due: Option<NaiveDate>, parent: String, /// The project that the form showed first.
    first: String, busy: bool, error: String }
#[derive(Default)]
pub struct Edits {
    /// One change after the other, in the order they were made.
    queue: Option<mpsc::Sender<Work>>, pending: usize, pub done: u64, pub again: bool,
    gone: Vec<Gone>, leaving: Vec<String>, undo: Vec<String>, undo_note: String, toast: Toast, form: Option<Form>,
}
impl Edits {
    pub fn waiting(&self) -> bool { self.pending > 0 }
    pub fn form_on(&self, win: i32) -> bool { self.form.as_ref().is_some_and(|f| f.win == win) }
}

/// The data of one window, when it is open.
macro_rules! at { ($a:expr, $n:expr, $g:ident => $b:expr) => { match $n {
    1 => $a.panel.as_ref().map(|w| { let $g = w.global::<Data>(); $b }), 2 => $a.dash.as_ref().map(|w| { let $g = w.global::<Data>(); $b }), _ => $a.widget.as_ref().map(|w| { let $g = w.global::<Data>(); $b }) } } }

fn short(t: &str) -> String { if t.chars().count() > 46 { format!("{}…", t.chars().take(45).collect::<String>().trim_end()) } else { t.into() } }

/// A title as the lists show it, without the date in front.
fn name(t: &str) -> String { short(&vault::plain(agenda::drop_date_prefix(agenda::strip_icon(t)))) }

/// What the form changes, compared with the task as it was. `pick` is 0 nothing, 1 today, 2 tomorrow, 3 next Monday, 4 no date.
pub fn changes(old: &vault::Live, due: Option<NaiveDate>, today: NaiveDate, title: &str, text: &str, words: &str, pick: i32, rank: u8, project: &str) -> Change {
    let (title, words) = (title.trim(), words.trim());
    let mut c = Change::default();
    if title != old.content.trim() && !title.is_empty() { c.content = Some(title.into()); }
    if text.trim_end() != old.text.replace("\r\n", "\n").trim_end() { c.text = Some(text.trim_end().into()); }
    if rank != old.rank { c.rank = Some(rank); }
    if !project.is_empty() && project != old.project { c.project = Some(project.into()); }
    // A repeating task keeps its pattern: one date would end it.
    if old.repeats.is_empty() {
        let day = match pick { 1 => Some(today), 2 => Some(today + Duration::days(1)), 3 => Some(today + Duration::days(7 - today.weekday().num_days_from_monday() as i64)), _ => None };
        c.due = if !words.is_empty() { Some(Due::Words(words.into())) } else if pick == 4 { due.map(|_| Due::None) } else { day.filter(|d| Some(*d) != due).map(|d| Due::On(d, old.time, old.fixed)) };
    }
    c
}

impl App {
    /// Runs `job` beside the windows and `then` back on them.
    fn change<T: Send + 'static>(&mut self, job: impl FnOnce(&str) -> Result<T, String> + Send + 'static, then: impl FnOnce(&mut App, Result<T, String>) + Send + 'static) {
        self.edits.pending += 1;
        let q = self.edits.queue.get_or_insert_with(|| { let (tx, rx) = mpsc::channel::<Work>(); std::thread::spawn(move || for w in rx { w() }); tx });
        let _ = q.send(Box::new(move || {
            let r = sign::todoist_access().and_then(|k| job(&k));
            post(move |a| {
                a.edits.pending -= 1; a.edits.done += 1;
                if r.is_err() { a.edits.again = true; }
                then(a, r);
                if a.edits.pending == 0 && std::mem::take(&mut a.edits.again) { a.load_todoist(); }
                a.draw(); mark("changed");
            });
        }));
    }
    /// The open Todoist tasks, without the ones that were just ticked off.
    pub fn open_todoist(&self) -> Vec<vault::Task> {
        self.todoist.iter().filter(|t| t.live.as_ref().is_none_or(|l| self.edits.leaving.contains(&l.id) || !self.edits.gone.iter().any(|g| g.id == l.id))).cloned().collect()
    }
    pub fn is_leaving(&self, id: &str) -> bool { self.edits.leaving.iter().any(|x| x == id) }
    /// A list that was read after the last change: what is gone from it no longer has to be hidden here.
    pub fn fresh(&mut self) {
        let t = &self.todoist;
        self.edits.gone.retain(|g| !g.back && g.at.elapsed().as_secs() < 90 && t.iter().any(|x| x.live.as_ref().is_some_and(|l| l.id == g.id)));
    }
    fn live(&self, id: &str) -> Option<(&vault::Task, &vault::Live)> { self.todoist.iter().find_map(|t| t.live.as_ref().filter(|l| l.id == id).map(|l| (t, l))) }

    fn say(&mut self, win: i32, text: String, act: &'static str, bad: bool) {
        let id = self.edits.toast.id + 1;
        // The window can be closed by the time an answer comes.
        let win = if (win == 1 && self.panel.is_none()) || (win == 2 && self.dash.is_none()) { 0 } else { win };
        self.edits.toast = Toast { win, text, act, bad, id };
        Timer::single_shot(std::time::Duration::from_secs(if act.is_empty() && !bad { 4 } else { 10 }), move || { with(|a| if a.edits.toast.id == id { a.hush(); }); });
    }
    pub fn hush(&mut self) { self.edits.toast = Toast { id: self.edits.toast.id + 1, ..Default::default() }; self.show_edits(); }
    /// Todoist has to be connected with the right to change things. If not, the message offers it.
    fn may_write(&mut self, win: i32) -> bool {
        if sign::todoist_writes() { return true; }
        self.say(win, "So far Todoist lets this app only read. Sign in once more to allow changes.".into(), "Allow changes", false);
        self.draw(); false
    }

    pub fn tick_off(&mut self, win: i32, id: &str) {
        if self.edits.gone.iter().any(|g| g.id == id) || !self.may_write(win) { return; }
        let Some((t, l)) = self.live(id) else { return };
        let (title, back) = (t.title.clone(), !l.repeats.is_empty());
        // Todoist closes the parts along with the task. When it repeats, they open again with it.
        let mut ids = vec![id.to_string()];
        if !back { let mut n = 0; while n < ids.len() { let up = ids[n].clone(); ids.extend(self.todoist.iter().filter_map(|t| t.live.as_ref()).filter(|l| l.above == up && !ids.contains(&l.id)).map(|l| l.id.clone()).collect::<Vec<_>>()); n += 1; } }
        // The same task can also be a note in the vault, which this app doesn't touch.
        let (groups, _, _) = agenda::merge(&self.tasks.open, &self.open_todoist(), self.today(), true, &self.cfg.ticked);
        let note = groups.iter().flat_map(|g| &g.1).find(|t| t.live.as_ref().is_some_and(|l| l.id == id)).map(|t| t.note.clone()).unwrap_or_default();
        let note = if back { String::new() } else { self.tasks.open.iter().find(|v| !note.is_empty() && v.note == note).map(ticked_key).unwrap_or_default() };
        if !note.is_empty() { self.cfg.ticked.push(note.clone()); self.cfg.save(); }
        let mut text = format!("Completed “{}”", short(&title));
        match ids.len() { 1 => {} 2 => text.push_str(" and its subtask"), n => text.push_str(&format!(" and its {} subtasks", n - 1)) }
        if back { text.push_str(". It repeats, so it comes back with its next date."); } else if !note.is_empty() { text.push_str(". Its note in the vault still says open."); }
        self.edits.gone.extend(ids.iter().map(|i| Gone { id: i.clone(), at: Instant::now(), back }));
        self.edits.leaving.extend(ids.iter().cloned());
        (self.edits.undo, self.edits.undo_note) = if back { Default::default() } else { (ids.clone(), note.clone()) };
        self.say(win, text, if back { "" } else { "Undo" }, false);
        // The tick shows for a moment before the row goes.
        let gone = ids.clone();
        Timer::single_shot(std::time::Duration::from_millis(420), move || { with(|a| { a.edits.leaving.retain(|x| !gone.contains(x)); a.draw(); }); });
        let i = id.to_string();
        self.change(move |k| net::close(k, &i), move |a, r| match r {
            Ok(()) => if back { a.edits.again = true; },
            Err(e) => { a.bring_back(&ids, &note); a.edits.undo.clear(); a.say(win, format!("“{}” is still open. {e}", short(&title)), "", true); }
        });
        self.draw();
    }
    fn bring_back(&mut self, ids: &[String], note: &str) {
        self.edits.gone.retain(|g| !ids.contains(&g.id)); self.edits.leaving.retain(|x| !ids.contains(x));
        if !note.is_empty() { self.cfg.ticked.retain(|x| x != note); self.cfg.save(); }
    }
    pub fn toast_act(&mut self) {
        let (act, win) = (self.edits.toast.act, self.edits.toast.win);
        self.hush();
        if act == "Allow changes" { self.say(win, "Agree on Todoist's page in your browser. After that you can change tasks here.".into(), "", false); self.sign_in(2); return; }
        let (ids, note) = (std::mem::take(&mut self.edits.undo), std::mem::take(&mut self.edits.undo_note));
        if act != "Undo" || ids.is_empty() { return; }
        self.bring_back(&ids, &note);
        // The list may have been read without them already, so it is read again afterwards.
        self.change(move |k| ids.iter().try_for_each(|i| net::reopen(k, i)), move |a, r| { a.edits.again = true; if let Err(e) = r { a.say(win, format!("That couldn't be undone. {e}"), "", true); } });
        self.draw();
    }

    // ---------- the form ----------
    pub fn edit(&mut self, win: i32, id: &str) {
        if !self.may_write(win) { return; }
        let Some((t, l)) = self.live(id) else { return };
        let f = Form { win, id: id.into(), live: l.clone(), due: t.due, ..Default::default() };
        let line = if !l.repeats.is_empty() { format!("Repeats {}, next on {}. Change its dates in Todoist.", l.repeats, due_on(t.due, self.today())) } else { match t.due { None => "It has no date yet.".into(), Some(_) => format!("Now it's due {}{}.", due_on(t.due, self.today()), l.time.map_or(String::new(), |x| format!(", {}", clock(self.today().and_time(x))))) } };
        self.open_form(f, "", line);
    }
    /// `project` is a column's name, `day` counts from today, and `parent` is the task that gets a subtask.
    pub fn new_task(&mut self, win: i32, project: &str, day: i32, parent: &str) {
        if !self.may_write(win) { return; }
        let up = self.live(parent).map(|(t, l)| (t.title.clone(), l.project.clone()));
        let project = up.as_ref().map(|u| u.1.clone()).or_else(|| self.projects.iter().find(|p| p.1.eq_ignore_ascii_case(project)).map(|p| p.0.clone())).unwrap_or_default();
        let f = Form { win, live: vault::Live { rank: 1, project, ..Default::default() }, parent: if up.is_some() { parent.into() } else { String::new() }, ..Default::default() };
        let date = if day == -9999 { String::new() } else { (self.today() + Duration::days(day as i64)).format("%b %-d, %Y").to_string() };
        self.open_form(f, &date, up.map_or("You can also type the date, #project or p1 in the title.".into(), |u| format!("Part of “{}”.", short(&u.0))));
    }
    fn open_form(&mut self, f: Form, date: &str, line: String) {
        self.close_form();
        let at = self.projects.iter().position(|p| p.0 == f.live.project).unwrap_or(0);
        let names = ModelRc::new(VecModel::from(self.projects.iter().map(|p| s(&p.1)).collect::<Vec<_>>()));
        at!(self, f.win, g => {
            g.set_form_title(s(&f.live.content)); g.set_form_text(s(&f.live.text)); g.set_form_date(s(date)); g.set_form_pick(0); g.set_form_rank(5 - f.live.rank.clamp(1, 4) as i32);
            g.set_form_projects(names); g.set_form_project(at as i32); g.set_form_line(s(line)); g.set_form_repeats(!f.live.repeats.is_empty()); g.set_form_part(!f.parent.is_empty()); g.set_form(if f.id.is_empty() { 2 } else { 1 });
        });
        self.edits.form = Some(Form { first: self.projects.get(at).map_or(String::new(), |p| p.0.clone()), ..f });
        self.hush();
    }
    pub fn close_form(&mut self) { if let Some(f) = self.edits.form.take() { at!(self, f.win, g => g.set_form(0)); } }
    pub fn save_form(&mut self) {
        let today = self.today();
        let Some(f) = self.edits.form.clone().filter(|f| !f.busy) else { return };
        let Some((title, text, date, pick, rank, project)) = at!(self, f.win, g => (g.get_form_title().trim().to_string(), g.get_form_text().to_string(), g.get_form_date().to_string(), g.get_form_pick(), (5 - g.get_form_rank()).clamp(1, 4) as u8, g.get_form_project())) else { return };
        let project = self.projects.get(project.max(0) as usize).map_or(String::new(), |p| p.0.clone());
        let set = |a: &mut App, busy: bool, e: String| { if let Some(f) = &mut a.edits.form { f.busy = busy; f.error = e; } a.show_edits(); };
        if title.is_empty() { set(self, false, "The task needs a title.".into()); return; }
        let win = f.win;
        if !f.id.is_empty() {
            let c = changes(&f.live, f.due, today, &title, &text, &date, pick, rank, &project);
            if c == Change::default() { self.close_form(); return; }
            set(self, true, String::new());
            self.change(move |k| net::change(k, &f.id, &f.live.content, &c), move |a, r| match r {
                Ok(()) => { a.edits.again = true; a.close_form(); a.say(win, format!("Saved “{}”", name(&title)), "", false); }
                Err(e) => set(a, false, e),
            });
            return;
        }
        set(self, true, String::new());
        self.change(move |k| {
            let (id, content, inbox) = net::add(k, &title)?;
            // What the words in the title already set stays, unless the form says otherwise.
            let mut c = changes(&vault::Live { content: content.clone(), rank: 1, project: inbox.clone(), ..Default::default() }, None, today, &content, &text, &date, pick, rank, "");
            if !f.parent.is_empty() { c.parent = Some(f.parent.clone()); }
            else if project != f.first || !(f.live.project.is_empty() || title.contains('#')) { c.project = Some(project).filter(|p| *p != inbox); }
            // The task is there now, so a mistake from here on must not add it a second time.
            Ok((net::change(k, &id, &content, &c).err(), content))
        }, move |a, r| match r {
            Ok((e, shown)) => { let shown = name(&shown); a.edits.again = true; a.close_form(); match e { None => a.say(win, format!("Added “{shown}”"), "", false), Some(e) => a.say(win, format!("Added “{shown}”, but not all of its details. {e}"), "", true) } }
            Err(e) => set(a, false, e),
        });
    }

    /// Puts the message and the state of the form on the windows.
    pub fn show_edits(&self) {
        let t = &self.edits.toast;
        for n in 0..3 { at!(self, n, g => { let on = t.win == n; g.set_toast(s(if on { t.text.as_str() } else { "" })); g.set_toast_act(s(if on { t.act } else { "" })); g.set_toast_bad(on && t.bad); }); }
        if let Some(f) = &self.edits.form { at!(self, f.win, g => { g.set_form_busy(f.busy); g.set_form_error(s(&f.error)); }); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(x: &str) -> NaiveDate { x.parse().unwrap() }
    #[test] fn only_what_was_changed_is_sent() {
        let t = d("2026-12-25"); // a Friday
        let l = vault::Live { id: "1".into(), content: "Jan 4: Buy it".into(), text: "a\r\nb".into(), rank: 2, project: "p".into(), ..Default::default() };
        let due = Some(d("2027-01-04"));
        let f = |pick, words: &str| changes(&l, due, t, "Jan 4: Buy it", "a\nb", words, pick, 2, "p");
        assert_eq!(f(0, ""), Change::default());
        assert_eq!(f(1, "").due, Some(Due::On(t, None, false))); assert_eq!(f(3, "").due, Some(Due::On(d("2026-12-28"), None, false)));
        assert_eq!(f(4, "").due, Some(Due::None)); assert_eq!(f(1, " next Friday ").due, Some(Due::Words("next Friday".into())));
        assert_eq!(changes(&l, None, t, "Jan 4: Buy it", "a\nb", "", 4, 2, "p").due, None, "it had no date to begin with");
        let c = changes(&l, due, t, " New ", "", "", 0, 4, "q");
        assert_eq!(c, Change { content: Some("New".into()), text: Some(String::new()), rank: Some(4), project: Some("q".into()), ..Default::default() });
        assert_eq!(net::change_body(&c), serde_json::json!({ "content": "New", "description": "", "priority": 4 }));
        let r = vault::Live { repeats: "every day".into(), ..l.clone() };
        assert_eq!(changes(&r, due, t, "Jan 4: Buy it", "a\nb", "tomorrow", 1, 2, "p").due, None, "a repeating task keeps its pattern");
    }
    #[test] fn a_time_stays_when_the_day_changes() {
        std::env::set_var("TZ", "Asia/Manila");
        let at = chrono::NaiveTime::from_hms_opt(9, 0, 0);
        let b = |fixed| net::change_body(&Change { due: Some(Due::On(d("2027-01-05"), at, fixed)), ..Default::default() })["due_datetime"].clone();
        assert_eq!(b(false), "2027-01-05T09:00:00"); assert_eq!(b(true), "2027-01-05T01:00:00Z");
        assert_eq!(net::change_body(&Change { due: Some(Due::None), ..Default::default() }), serde_json::json!({ "due_string": "no date" }));
    }
    #[test] fn a_date_in_the_title_follows_the_real_one() {
        assert_eq!(net::redate("Jan 4: Buy it", Some(d("2027-01-09"))).as_deref(), Some("Jan 9: Buy it"));
        assert_eq!(net::redate("🎁 Jan 4: Buy it", Some(d("2027-02-01"))).as_deref(), Some("🎁 Feb 1: Buy it"));
        assert_eq!(net::redate("Jan 4: Buy it", None).as_deref(), Some("Buy it"));
        for same in ["Jan 4: Buy it", "Buy it", "Note: buy it"] { assert_eq!(net::redate(same, Some(d("2027-01-04"))), None, "{same}"); }
    }
}
