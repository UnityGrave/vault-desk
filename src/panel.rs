//! The wide panel beside the widget: a calendar of several weeks, or a board of tasks.
use crate::agenda::{self, board, due_in, due_on, found, public_title, sunday, weeks, weeks_title, Group};
use crate::*;

/// The lists inside the lists. They stay the same objects while their content changes, so an open card stays open.
#[derive(Default)]
pub struct Inner { cal: Rc<VecModel<CalDay>>, chips: Vec<Rc<VecModel<Chip>>>, lanes: Rc<VecModel<Lane>>, jobs: Vec<Rc<VecModel<Job>>>, day: Rc<VecModel<Row>> }

pub struct State { pub kind: i32, at: NaiveDate, pick: Option<NaiveDate>, query: String, m: Inner }
impl Default for State { fn default() -> Self { State { kind: 0, at: NaiveDate::MIN, pick: None, query: String::new(), m: Inner::default() } } }

fn keep<T: Clone + PartialEq + 'static>(n: usize, v: &mut Vec<Rc<VecModel<T>>>) { v.truncate(n); while v.len() < n { v.push(Default::default()); } }

const GAP: f32 = 12.0;
/// Where the dashboard goes when it sits on the desktop: the same place, but never too small for it.
pub fn roomy(area: (i32, i32, i32, i32), w: (i32, i32, i32, i32), k: f32) -> (i32, i32, u32, u32) {
    let (x, y, cw, ch) = place(area, w, k);
    let (cw, ch) = ((cw as i32).max((1180.0 * k) as i32), (ch as i32).max((700.0 * k) as i32).min(area.3 - area.1));
    (x.min(area.2 - cw).max(area.0), y.min(area.3 - ch).max(area.1), cw as u32, ch as u32)
}
/// Where the panel goes: left, top, width and height. It fills the side of the widget that has the most room, which is the left
/// one when the widget stands at the right edge. `area` is the free part of the screen, and `k` the screen's scale.
pub fn place(area: (i32, i32, i32, i32), w: (i32, i32, i32, i32), k: f32) -> (i32, i32, u32, u32) {
    let px = |v: f32| (v * k).round() as i32;
    let (gap, (left, top, right, bottom)) = (px(GAP), area);
    let (room_l, room_r) = (w.0 - left - 2 * gap, right - (w.0 + w.2) - 2 * gap);
    let (mut x, mut wide) = if room_l >= room_r { (left + gap, room_l) } else { (w.0 + w.2 + gap, room_r) };
    // A widget in the middle of a small screen leaves too little on both sides, so the panel then covers it.
    if wide < px(640.0) { x = left + gap; wide = right - left - 2 * gap; }
    // As tall as the widget, unless that is too low to be of use.
    let h = w.3.max(px(520.0)).min(bottom - top - 2 * gap);
    let y = w.1.min(bottom - h).max(top);
    (x, y, wide.max(1) as u32, h.max(1) as u32)
}

impl App {
    /// How many weeks have room for a few events a day.
    fn cal_rows(&self) -> i64 {
        let Some(p) = &self.panel else { return 3 };
        let h = p.window().size().height as f32 / p.window().scale_factor();
        (((h - 90.0) / 290.0).round() as i64).clamp(1, 5)
    }
    /// The calendar can leave the routine blocks out, or show only events or only tasks.
    fn shows(&self, i: &Item) -> bool { match self.cfg.show { 0 => true, 3 => false, _ => !i.routine } }
    /// Everything on one day, and whether the calendar has something to say about it. The weekly routine is a plan
    /// for the days ahead, so without a calendar it shows for two weeks from today and not in the past.
    fn cal_day(&self, d: NaiveDate) -> Vec<Item> {
        let n = (d - self.today()).num_days();
        if self.cal_items().next().is_none() && !(0..14).contains(&n) { return holidays::item(d).filter(|_| self.cfg.holidays && self.cfg.show != 3).into_iter().collect(); }
        let mut v = self.day(d);
        v.retain(|i| self.shows(i)); v
    }

    pub fn draw_panel(&mut self, t: NaiveDateTime, today: NaiveDate, groups: &[(Group, Vec<vault::Task>)]) {
        let Some(p) = &self.panel else { return };
        let g = p.global::<Data>();
        let q = self.side.query.trim().to_string();
        g.set_panel(self.side.kind); g.set_cal_month(self.cfg.month); g.set_cal_show(self.cfg.show); g.set_board(self.cfg.board);
        if self.side.kind == 2 {
            let parts = groups.iter().flat_map(|g| &g.1).any(|k| !k.parent.is_empty());
            let by = if self.cfg.board == 2 && !parts { 0 } else { self.cfg.board };
            let mut lanes = board(groups, by, &self.projects.iter().map(|p| p.1.clone()).chain(self.google.lists.iter().filter(|_| !self.only_todoist()).cloned()).collect::<Vec<_>>());
            let all: usize = lanes.iter().map(|l| l.1.len()).sum();
            if !q.is_empty() { for l in &mut lanes { l.1.retain(|k| found(&q, &[&k.title, &k.text, &k.list, &k.parent, &due_on(k.due, today)])); } }
            let shown: usize = lanes.iter().map(|l| l.1.len()).sum();
            keep(lanes.len(), &mut self.side.m.jobs);
            for ((_, l), m) in lanes.iter().zip(&self.side.m.jobs) {
                sync(m, l.iter().map(|k| {
                    let r = self.task(k, today);
                    let when = if k.due.is_none() { String::new() } else if k.due == Some(today) { "Today".into() } else { format!("{}, {}", due_on(k.due, today), due_in(k.due, today)) };
                    let mut place = vec![];
                    if by != 0 { place.push(k.list.clone()); }
                    if by != 2 && !k.parent.is_empty() { place.push(format!("part of {}", k.parent)); }
                    let mut place = place.join(", ");
                    if place.starts_with("part") { place.replace_range(..1, "P"); }
                    // What the card says when it is open, apart from the text it already shows
                    let note = match k.other_due { Some(d) => format!("The vault says {}.", d.format("%b %-d")), None => String::new() };
                    Job { title: r.title, when: s(when), r#where: s(place), late: r.late, today: r.current, text: s(k.text.trim()), note: s(note), path: r.path, link: r.link, id: r.id, done: r.done }
                }).collect());
            }
            // A new task can go into a Todoist project, or on today.
            let own = |i: usize| self.todoist_on && if by == 0 { i < self.projects.len() } else { by == 1 && i == 1 };
            sync(&self.side.m.lanes, lanes.iter().zip(&self.side.m.jobs).enumerate().map(|(i, ((n, l), m))| Lane { name: s(n), count: l.len() as i32, jobs: ModelRc::from(m.clone()), add: own(i), day: if by == 1 { 0 } else { -9999 } }).collect());
            g.set_board(by); g.set_board_parts(parts);
            g.set_board_line(s(if q.is_empty() { format!("{all} open") } else { format!("{shown} of {all}") }));
            return;
        }
        let month = self.cfg.month;
        let (from, n) = weeks(self.side.at, month, self.cal_rows());
        let tasks: Vec<&vault::Task> = groups.iter().flat_map(|g| &g.1).filter(|k| k.due.is_some() && self.cfg.show != 2).collect();
        keep(n as usize * 7, &mut self.side.m.chips);
        let mut days = vec![];
        for (i, m) in self.side.m.chips.iter().enumerate() {
            let d = from + Duration::days(i as i64);
            let list = self.cal_day(d);
            let ok = |i: &&Item| q.is_empty() || found(&q, &[&i.title, &i.detail, &i.source]);
            let mut v: Vec<Chip> = list.iter().filter(|i| i.all_day).filter(ok).map(|i| Chip { title: s(&i.title), slim: true, hue: i.kind as i32, past: d < today, ..Default::default() }).collect();
            v.extend(tasks.iter().filter(|k| k.due == Some(d) && (q.is_empty() || found(&q, &[&k.title, &k.text]))).map(|k| Chip { title: s(&k.title), slim: true, task: true, past: d < today, ..Default::default() }));
            let slim = v.len() as i32;
            v.extend(list.iter().filter(|i| !i.all_day).filter(ok).map(|i| Chip { title: s(&i.title), time: s(agenda::range(i.start, i.end)), hue: i.kind as i32, past: i.end <= t, current: i.start <= t && t < i.end, ..Default::default() }));
            sync(m, v);
            let name = if d.day() == 1 || i == 0 { d.format("%b %-d").to_string() } else { d.day().to_string() };
            days.push(CalDay { name: s(name), id: (d - today).num_days() as i32, today: d == today, dim: month && d.month() != self.side.at.month(), picked: self.side.pick == Some(d), past: d < today, slim, chips: ModelRc::from(m.clone()) });
        }
        sync(&self.side.m.cal, days);
        g.set_cal_weeks(n as i32); g.set_cal_title(s(weeks_title(from, n, self.side.at, month)));
        g.set_cal_hits(s(if q.is_empty() { String::new() } else {
            let hits = self.hit_days(&q, groups);
            match (hits.len(), hits.iter().find(|d| **d >= from + Duration::days(7 * n))) {
                (0, _) => "No match from today".into(),
                (c, Some(d)) => format!("Found on {c} {}. Enter goes to {}", if c == 1 { "day" } else { "days" }, d.format("%b %-d")),
                (c, None) => format!("Found on {c} {}", if c == 1 { "day" } else { "days" }),
            }
        }));
        g.set_cal_line(s(if self.cfg.show == 3 { "" } else if self.cal_items().next().is_some() { "" } else if self.has_calendar() { "Your calendar hasn't loaded yet." } else if self.cfg.show > 0 { if self.cfg.holidays { "Only the holidays show until you connect Google Calendar." } else { "Your vault only has the routine, so there are no events to show yet. Connect Google Calendar to see them." } } else if self.routine.is_some() { "This is your weekly routine for the next 2 weeks. Connect Google Calendar to see your real events." } else { "Connect Google Calendar to see your events here." }));
        // The day that is open at the side
        let mut r = vec![];
        if let Some(d) = self.side.pick {
            let head = |a: &str, b: String| Row { kind: 0, title: s(a), right: s(b), ..Default::default() };
            let due: Vec<_> = tasks.iter().filter(|k| k.due == Some(d)).collect();
            if !due.is_empty() { r.push(head("Due", due.len().to_string())); r.extend(due.iter().map(|k| self.task(k, today))); }
            let list = self.cal_day(d);
            if !list.is_empty() { if !due.is_empty() { r.push(head("Planned", String::new())); } r.extend(list.iter().map(|i| self.block(i, t))); }
            if r.is_empty() { r.push(Row { kind: 5, title: s(match self.cfg.show { 2 => "No events.", 3 => "No tasks due.", _ => "Nothing planned." }), ..Default::default() }); }
            stack(&mut r);
        }
        sync(&self.side.m.day, r);
        g.set_cal_day_id(self.side.pick.map_or(0, |d| (d - today).num_days() as i32));
        g.set_cal_day_title(s(self.side.pick.map_or(String::new(), |d| due_on(Some(d), today).replacen(&d.format("%a").to_string(), &d.format("%A").to_string(), 1))));
    }

    /// The days from today on that hold a match.
    fn hit_days(&self, q: &str, groups: &[(Group, Vec<vault::Task>)]) -> Vec<NaiveDate> {
        let (today, cut) = (self.today(), self.cfg.cutoff as u32);
        let mut v: Vec<NaiveDate> = groups.iter().filter(|_| self.cfg.show != 2).flat_map(|g| &g.1).filter(|k| found(q, &[&k.title, &k.text])).filter_map(|k| k.due).collect();
        let title = |i: &Item| if self.cfg.private { i.title.clone() } else { public_title(&i.title).to_string() };
        if self.cal_items().next().is_some() {
            v.extend(self.cal_items().filter(|i| self.shows(i) && !(self.cfg.holidays && holidays::is_theirs(i) && holidays::on(i.start.date()).is_some_and(|x| x.1 != holidays::Day::Expected)) && i.end.date() >= today && found(q, &[&title(i), &i.detail, &i.source])).map(|i| if i.all_day { i.start.date() } else { agenda::day_of(i.start, cut) }));
        } else { v.extend((0..14).map(|n| today + Duration::days(n)).filter(|d| self.cal_day(*d).iter().any(|i| found(q, &[&i.title, &i.detail, &i.source])))); }
        if self.cfg.holidays && self.cfg.show != 3 { v.extend((0..400).map(|n| today + Duration::days(n)).filter(|d| holidays::on(*d).is_some() && self.cal_day(*d).first().is_some_and(|i| i.source == holidays::SOURCE && found(q, &[&i.title, &i.detail, &i.source])))); }
        v.retain(|d| *d >= today); v.sort(); v.dedup(); v
    }

    // ---------- what its buttons do ----------
    pub fn show_panel(&mut self, kind: i32) {
        if self.panel.is_some() && self.side.kind == kind { self.close_panel(); return; }
        self.side.query.clear(); self.side.pick = None; self.side.at = self.today(); self.side.kind = kind;
        if let Some(p) = &self.panel { p.global::<Data>().set_panel_query(s("")); p.window().request_redraw(); win::opened(1); win::to_front(p.window()); self.draw(); return; }
        NEXT_IS_WIDGET.set(true);
        let p = match Panel::new() { Ok(p) => p, Err(_) => { self.side.kind = 0; return } };
        bind!(p, self);
        let g = p.global::<Data>(); g.set_here(1);
        g.set_cal(ModelRc::from(self.side.m.cal.clone())); g.set_lanes(ModelRc::from(self.side.m.lanes.clone())); g.set_cal_day(ModelRc::from(self.side.m.day.clone()));
        art!(p);
        p.window().on_close_requested(|| { post(|a| a.close_panel()); slint::CloseRequestResponse::HideWindow });
        self.panel = Some(p);
        self.place_panel();
        self.draw();
        win::opened(1);
        let _ = self.panel.as_ref().unwrap().show();
        #[cfg(feature = "testkit")]
        self.panel.as_ref().unwrap().window().on_winit_window_event({ let mut first = true; move |_, e| {
            if first && matches!(e, winit::event::WindowEvent::RedrawRequested) { first = false; Timer::single_shot(std::time::Duration::ZERO, || mark("panel")); }
            EventResult::Propagate
        }});
        Timer::single_shot(std::time::Duration::ZERO, || { with(|a| { a.place_panel(); a.style(); if let Some(p) = &a.panel { win::to_front(p.window()); } a.draw(); }); });
    }
    /// Gives the window's memory back. Its own buttons call this through the event loop, never while they still run.
    pub fn close_panel(&mut self) {
        if let Some(p) = self.panel.take() { let _ = p.hide(); }
        win::forget(1); self.side.kind = 0; if self.edits.form_on(1) { self.close_form(); } self.draw();
    }
    /// The panel goes where the widget goes.
    pub fn place_panel(&self) {
        let (Some(w), Some(p)) = (&self.widget, &self.panel) else { return };
        let Some(area) = win::area_of(w.window()) else { return };
        let (at, z) = (w.window().position(), w.window().size());
        let (x, y, cw, ch) = place(area, (at.x, at.y, z.width as i32, z.height as i32), w.window().scale_factor());
        let win = p.window();
        if win.size() != slint::PhysicalSize::new(cw, ch) { win.set_size(slint::PhysicalSize::new(cw, ch)); }
        if win.position() != slint::PhysicalPosition::new(x, y) { win.set_position(slint::PhysicalPosition::new(x, y)); }
    }
    /// The dashboard goes along with the widget too, until it gets a place of its own.
    pub fn place_dash(&mut self) {
        let (true, Some(d)) = (self.cfg.desk, &self.dash) else { return };
        let w = self.widget.as_ref().filter(|_| self.cfg.widget).map(|w| w.window());
        let g = match self.cfg.dash_spot.filter(|g| on_screen(g.0, g.1)) {
            Some(g) => g,
            None => {
                let Some(area) = w.and_then(win::area_of).or_else(win::work_area) else { return };
                let at = w.map_or((area.2, area.1, 0, area.3 - area.1), |w| { let (p, z) = (w.position(), w.size()); (p.x, p.y, z.width as i32, z.height as i32) });
                roomy(area, at, w.map_or(1.0, |w| w.scale_factor()))
            }
        };
        self.dash_at = Some(g);
        let win = d.window();
        if win.size() != slint::PhysicalSize::new(g.2, g.3) { win.set_size(slint::PhysicalSize::new(g.2, g.3)); }
        if win.position() != slint::PhysicalPosition::new(g.0, g.1) { win.set_position(slint::PhysicalPosition::new(g.0, g.1)); }
    }
    /// Remembers where the dashboard was moved to.
    pub fn note_dash(&mut self) {
        let (true, Some(d)) = (self.cfg.desk, &self.dash) else { return };
        // A window that is just opening passes through places nobody chose.
        if self.dash_new.elapsed().as_millis() < 500 { return; }
        let (p, z) = (d.window().position(), d.window().size());
        let g = Some((p.x, p.y, z.width, z.height));
        if g != self.dash_at && z.width > 0 && p.x > -30000 { self.dash_at = g; self.cfg.dash_spot = g; self.cfg.save(); }
    }
    pub fn close_dash(&mut self) {
        self.note_dash();
        if self.edits.form_on(2) { self.close_form(); }
        if let Some(d) = self.dash.take() { let _ = d.hide(); }
        win::forget(2);
        self.page = 0; self.pick = 0; self.pill = 0; self.trail.clear();
        if self.cfg.dash_open { self.cfg.dash_open = false; self.cfg.save(); }
        if self.tray.is_none() && !self.cfg.widget { let _ = slint::quit_event_loop(); }
        self.draw();
    }
    /// 1 and -1 are a turn of the wheel, 2 and -2 a press of the arrows, 0 goes back to today.
    pub fn cal_move(&mut self, n: i32) {
        use chrono::Months;
        let (at, today) = (self.side.at, self.today());
        let to = if n == 0 { today } else if self.cfg.month {
            let first = at.with_day(1).unwrap();
            if n > 0 { first + Months::new(1) } else { first - Months::new(1) }
        } else { sunday(at) + Duration::weeks(match n { 2 => self.cal_rows(), -2 => -self.cal_rows(), n => n as i64 }) };
        self.side.at = to.clamp(today - Duration::days(net::BEHIND - 10), today + Duration::days(net::AHEAD - 45));
        self.draw();
    }
    pub fn cal_pick(&mut self, n: i32) {
        let d = (n != -9999).then(|| self.today() + Duration::days(n as i64));
        self.side.pick = if d == self.side.pick { None } else { d };
        self.draw();
    }
    pub fn panel_search(&mut self, q: &str) { self.side.query = q.into(); self.draw(); }
    /// Enter goes to the next match that isn't on the screen, and starts over after the last one.
    pub fn panel_enter(&mut self) {
        let q = self.side.query.trim().to_string();
        if self.side.kind != 1 || q.is_empty() { return; }
        let (groups, _, _) = self.all_tasks();
        let groups = if self.cfg.show == 2 { vec![] } else { groups };
        let hits = self.hit_days(&q, &groups);
        let (from, n) = weeks(self.side.at, self.cfg.month, self.cal_rows());
        if let Some(d) = hits.iter().find(|d| **d >= from + Duration::days(7 * n)).or(hits.first()) { self.side.at = *d; self.draw(); }
    }
}

#[cfg(test)]
mod tests {
    use super::place;
    #[test] fn the_panel_fills_the_width_beside_the_widget() {
        // The screen and the widget of the first PC it ran on
        assert_eq!(place((0, 0, 2560, 1392), (2058, 403, 485, 982), 1.0), (12, 403, 2034, 982));
        // At the left edge it opens to the right
        assert_eq!(place((0, 0, 1920, 1040), (16, 100, 400, 800), 1.0), (428, 100, 1480, 800));
        // A second screen to the left of the main one, at 150 percent
        assert_eq!(place((-2880, 0, 0, 1700), (-700, 100, 600, 1200), 1.5), (-2862, 100, 2144, 1200));
        // No room on either side
        let (x, y, w, h) = place((0, 0, 1366, 720), (500, 500, 360, 200), 1.0);
        assert_eq!((x, w, h), (12, 1342, 520)); assert!(y + h as i32 <= 720 && y >= 0);
    }
}
