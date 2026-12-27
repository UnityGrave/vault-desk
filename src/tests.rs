use crate::{agenda::*, holidays, ics, net, vault::{self, Bk}};
use chrono::{NaiveDate, NaiveDateTime};
fn d(s: &str) -> NaiveDate { NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap() }
fn t(s: &str) -> NaiveDateTime { NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap() }

#[test] fn task_front_matter() {
    let x = vault::parse_task("a-b.md", "---\ntitle: \"Read \\\"Part two\\\" again: now\"\nstatus: open\npriority: high\ndue: 2026-12-04\ncontexts:\n  - career\nprojects: []\n---\nSee [[../x/y|the note]].\n").unwrap();
    assert_eq!((x.title.as_str(), x.due, x.private, x.high, x.text.as_str()), ("Read \"Part two\" again: now", Some(d("2026-12-04")), false, true, "See the note."));
    assert!(vault::parse_task("a.md", "---\ntitle: x\nstatus: done\n---\n").is_none());
    assert!(vault::parse_task("a.md", "---\ntitle: x\nstatus: cancelled\n---\n").is_none());
    let x = vault::parse_task("a-b.md", "---\r\nstatus: in-progress\r\ndue: \"\"\r\ncontexts: [health, x]\r\n---\r\n").unwrap();
    assert_eq!((x.title.as_str(), x.due, x.private), ("a b", None, true));
    assert_eq!(vault::parse_task("no-front.md", "just text").unwrap().title, "no front");
    vault::parse_task("bad.md", "---\ntitle: é: ü\ndue: 2026-99-99\nno end").unwrap();
}
const R: &str = r#"{"updated":"2026-12-25","defaultMode":"break","days":[
 {"name":"Fri","wake":"7:00","bed":"22:00","blocks":[["7:00","8:00","prep","Get ready"]],"break":{"wake":"10:00","bed":"26:00","blocks":[["10:15","11:05","run","Walk + podcast"],["19:00","19:45","prep","Dinner","Then tea"],["16:30","18:00","gen","Story","Genshin"],["24:30","26:00","wind","Reading, wind down"]]}},
 {"name":"Sat","wake":"5:15","bed":"23:00","blocks":[],"break":{"wake":"9:00","bed":"26:00","blocks":[]}}]}"#;
#[test] fn routine_past_midnight_belongs_to_the_day_before() {
    let r = vault::parse_routine(R).unwrap();
    let v = on_day(&r.on(d("2026-12-25")), d("2026-12-25"), 6);
    let names: Vec<_> = v.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(names, ["Walk + podcast", "Genshin story", "Dinner, then tea", "Reading, wind down", "Sleep"]);
    assert_eq!((v[3].start, v[4].start, v[4].end), (t("2026-12-26 00:30"), t("2026-12-26 02:00"), t("2026-12-26 09:00")));
    assert_eq!(day_of(t("2026-12-26 05:59"), 6), d("2026-12-25")); assert_eq!(day_of(t("2026-12-26 06:00"), 6), d("2026-12-26"));
}
#[test] fn times_read_well() {
    assert_eq!(range(t("2026-12-25 13:00"), t("2026-12-25 14:30")), "1:00 to 2:30 PM");
    assert_eq!(range(t("2026-12-25 11:05"), t("2026-12-25 12:00")), "11:05 AM to 12:00 PM");
    assert_eq!(span(chrono::Duration::seconds(3601)), "1 h 1 min"); assert_eq!(span(chrono::Duration::minutes(120)), "2 h");
}
#[test] fn titles_lose_emoji_and_date_prefix_only() {
    assert_eq!(strip_icon("🇯🇵 Japanese"), "Japanese"); assert_eq!(strip_icon("🍽️ Dinner, then tea"), "Dinner, then tea");
    assert_eq!(strip_icon("日本語"), "日本語"); assert_eq!(strip_icon("(Group) x"), "(Group) x");
    assert_eq!(drop_date_prefix("Jan 4: Buy it"), "Buy it"); assert_eq!(drop_date_prefix("Note: Buy it"), "Note: Buy it"); assert_eq!(drop_date_prefix("Marker 3: x"), "x".replace('x', "x"));
}
fn task(title: &str, due: Option<&str>, tdst: bool, private: bool) -> vault::Task { vault::Task { title: title.into(), due: due.map(d), private, high: false, text: String::new(), note: if tdst { String::new() } else { "n.md".into() }, app: if tdst { "Todoist" } else { "" }, todoist: tdst.then(|| "1".into()), list: "School".into(), ..Default::default() } }
#[test] fn the_same_task_in_both_places_shows_once() {
    let v = [task("Print the form for the Jan 8 trip", Some("2027-01-06"), false, true), task("Secret", None, false, true), task("Old", Some("2026-08-01"), false, false)];
    let td = [task("Print the form for the Jan 8 trip", Some("2027-01-05"), true, false)];
    let (g, hidden, _) = merge(&v, &td, d("2026-12-25"), false, &[]);
    assert_eq!(hidden, 2, "private in the vault stays private when Todoist has it too"); assert_eq!(g.iter().map(|x| (x.0, x.1.len())).collect::<Vec<_>>(), [(Group::Old, 1)]);
    let (g, hidden, _) = merge(&v, &td, d("2026-12-25"), true, &[]);
    assert_eq!(hidden, 0); assert_eq!(g.iter().map(|x| (x.0, x.1.len())).collect::<Vec<_>>(), [(Group::Old, 1), (Group::Later, 1), (Group::NoDate, 1)]);
    assert_eq!((g[1].1[0].note.as_str(), g[1].1[0].other_due), ("n.md", Some(d("2027-01-06"))));
}
fn cal(ev: &str) -> String { format!("BEGIN:VCALENDAR\r\nX-WR-CALNAME:Personal/Self-Care\r\n{ev}END:VCALENDAR\r\n") }
#[test] fn calendar_repeats_moves_and_skips() {
    std::env::set_var("TZ", "Asia/Manila");
    let src = cal("BEGIN:VEVENT\r\nDTSTART;TZID=Asia/Manila:20261214T130000\r\nDTEND;TZID=Asia/Manila:20261214T140000\r\nRRULE:FREQ=DAILY;UNTIL=20261227T155959Z\r\nEXDATE;TZID=Asia/Manila:20261226T130000\r\nUID:a\r\nSUMMARY:🇯🇵 Japanese\r\nDESCRIPTION:Lesson\\, words\\nReviews\r\n  first\r\nBEGIN:VALARM\r\nDESCRIPTION:This is an event reminder\r\nEND:VALARM\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;TZID=Asia/Manila:20261225T170000\r\nDTEND;TZID=Asia/Manila:20261225T180000\r\nRECURRENCE-ID;TZID=Asia/Manila:20261225T130000\r\nUID:a\r\nSUMMARY:Japanese\\, moved\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20201225\r\nDTEND;VALUE=DATE:20201226\r\nRRULE:FREQ=YEARLY\r\nUID:b\r\nSUMMARY:Christmas Day\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART:20261225T020000Z\r\nDTEND:20261225T030000Z\r\nUID:c\r\nSTATUS:CANCELLED\r\nSUMMARY:Gone\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART:20261225T120000Z\r\nDURATION:PT1H30M\r\nUID:e\r\nSUMMARY:In UTC\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;TZID=Asia/Manila:20200101T080000\r\nDTEND;TZID=Asia/Manila:20200101T090000\r\nRRULE:FREQ=DAILY;UNTIL=20210101T000000Z\r\nUID:f\r\nSUMMARY:Old series\r\nEND:VEVENT\r\n");
    let c = ics::parse(&src, d("2026-12-24"), d("2026-12-29")).unwrap();
    assert_eq!((c.name.as_str(), c.skipped), ("Personal/Self-Care", 0));
    let v: Vec<(String, String)> = c.items.iter().map(|i| (i.start.format("%d %H:%M").to_string(), i.title.clone())).collect();
    let w = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(v, [w("24 13:00", "Japanese"), w("25 00:00", "Christmas Day"), w("25 17:00", "Japanese, moved"), w("25 20:00", "In UTC"), w("27 13:00", "Japanese")]);
    assert_eq!(c.items[0].detail, "Lesson, words\nReviews first"); assert_eq!(c.items[0].kind, Kind::Jp);
    assert_eq!((c.items[3].end - c.items[3].start).num_minutes(), 90);
    assert!(ics::parse("<html>", d("2026-12-24"), d("2026-12-29")).is_err());
}
#[test] fn sleep_that_started_yesterday_is_kept() {
    std::env::set_var("TZ", "Asia/Manila");
    let c = ics::parse(&cal("BEGIN:VEVENT\r\nDTSTART;TZID=Asia/Manila:20261223T230000\r\nDTEND;TZID=Asia/Manila:20261224T070000\r\nRRULE:FREQ=DAILY\r\nUID:a\r\nSUMMARY:😴 Sleep\r\nEND:VEVENT\r\n"), d("2026-12-24"), d("2026-12-25")).unwrap();
    assert_eq!(c.items.len(), 2);
}
#[test] fn todoist_answer() {
    let v = serde_json::json!({"results":[{"id":"6X","content":"Jan 4: Buy **it**","description":"","checked":false,"priority":4,"due":{"date":"2027-01-04","string":"Jan 4"}},{"id":"7","content":"Done","checked":true,"due":null},{"id":"8","content":"With time","checked":false,"due":{"date":"2027-01-05T09:00:00"}}],"next_cursor":null});
    let x = net::parse_todoist(v["results"].as_array().unwrap(), &[]).0;
    assert_eq!(x.iter().map(|t| (t.title.as_str(), t.due)).collect::<Vec<_>>(), [("Buy it", Some(d("2027-01-04"))), ("With time", Some(d("2027-01-05")))]);
}
#[test] fn only_the_right_addresses_are_accepted() {
    assert!(net::check_calendar_link(" https://calendar.google.com/calendar/ical/x%40example.com/private-0123/basic.ics ").is_ok());
    for bad in ["https://calendar.google.com/calendar/ical/x/public/basic.ics", "http://calendar.google.com/calendar/ical/x/private-1/basic.ics", "https://calendar.google.com.evil.test/calendar/ical/x/basic.ics", "https://evil.test/basic.ics", ""] { assert!(net::check_calendar_link(bad).is_err(), "{bad}"); }
    assert!(net::check_todoist_key("0123456789abcdef0123456789abcdef01234567").is_ok()); assert!(net::check_todoist_key("a b").is_err());
}
#[test] fn notes_as_text_and_links() {
    let x = vault::parse_doc("academic/terms/one.md", "---\ntype: term\n---\n# Term\n> [!warning] Pending\n> Not **final**.\n\n| A | B |\n|---|---|\n| [[../courses/x\\|Course X]] | 3 |\n- [ ] open\n- [x] shut\n  1. sub\nwrapped\n<!-- hidden -->\n```\n# code\n```\n[site](https://e.test) and [[study-plan]]");
    let k: Vec<_> = x.blocks.iter().map(|b| (b.0, b.2.as_str())).collect();
    assert_eq!(k, [(Bk::Title, "Term"), (Bk::Quote, "Pending"), (Bk::Quote, "Not final."), (Bk::Para, ""), (Bk::RowHead, "A\u{1f}B"), (Bk::Row, "Course X\u{1f}3"), (Bk::Bullet, "☐ open"), (Bk::Bullet, "☑ shut"), (Bk::Bullet, "1.  sub wrapped"), (Bk::Code, "# code"), (Bk::Para, "site and study-plan")]);
    assert_eq!(x.links, [("Course X".into(), "academic/courses/x.md".to_string()), ("Study plan".into(), "academic/terms/study-plan.md".to_string())]);
}
#[test] fn private_folders() { for p in ["health/a.md", "personal/x.md", "wiki/health/x.md", "goals/visa-notes.md", "finance/README.md", "people/cards/a.md"] { assert!(vault::is_private(p), "{p}"); } assert!(!vault::is_private("career/_index.md")); }
#[test] fn a_note_outside_the_vault_is_refused() { assert!(vault::open_note(std::path::Path::new("/tmp"), "../etc/passwd").is_err()); assert!(vault::open_note(std::path::Path::new("/tmp"), "/etc/passwd").is_err()); }
#[test] fn tags_count_the_days() {
    let n = d("2026-12-25");
    for (x, a, b) in [("2026-12-25", "Today", "Fri, Dec 25"), ("2026-12-26", "Tomorrow", "Sat, Dec 26"), ("2027-01-04", "in 10 days", "Mon, Jan 4"), ("2026-12-24", "1 day late", "Thu, Dec 24"), ("2026-12-13", "12 days late", "Sun, Dec 13"), ("2027-12-01", "in 341 days", "Dec 1, 2027")] { assert_eq!((due_in(Some(d(x)), n).as_str(), due_on(Some(d(x)), n).as_str()), (a, b)); }
    assert_eq!(due_in(None, n), ""); assert_eq!(due_on(None, n), "");
}
#[test] fn how_long_ago() {
    let n = t("2026-12-25 16:12");
    for (x, g, w) in [("2026-12-25 16:12", 0, "Just now"), ("2026-12-25 15:30", 0, "42 min ago"), ("2026-12-25 09:05", 0, "9:05 AM"), ("2026-12-24 23:50", 1, "11:50 PM"), ("2026-12-20 10:00", 2, "Sunday"), ("2026-12-10 10:00", 3, "Dec 10"), ("2026-12-25 16:20", 0, "Just now")] { assert_eq!(ago(t(x), n), (g, w.to_string()), "{x}"); }
}
#[test] fn the_line_at_the_top() {
    let r = vault::parse_routine(R).unwrap();
    let v = on_day(&r.on(d("2026-12-25")), d("2026-12-25"), 6); // five blocks, the last one is sleep
    let s = |x: &str| { let (a, b) = left_today(&v, t(x)); format!("{a} {b}") };
    assert_eq!((s("2026-12-25 07:00").as_str(), s("2026-12-25 17:00").as_str(), s("2026-12-26 01:00").as_str(), s("2026-12-26 03:00").as_str()), ("3 blocks left today", "2 blocks left today", " Only care and sleep left today", " Nothing left today"));
    assert_eq!(left_today(&[], t("2026-12-25 07:00")).1, "Nothing planned today");
}
#[test] fn file_names_as_titles() {
    for (a, b) in [("aws-s3-notes.md", "AWS S3 notes"), ("t2-sql.md", "T2 SQL"), ("2026-12-25.md", "2026-12-25"), ("_master-index.md", "Master index"), ("study-plan", "Study plan"), ("日本語.md", "日本語"), ("-.md", "")] { assert_eq!(vault::pretty(a), b); }
}
#[test] fn links_both_ways() {
    let root = std::env::temp_dir().join(format!("vaultdesk-test-{}", std::process::id()));
    let put = |p: &str, s: &str| { let f = root.join(p); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, s).unwrap(); };
    put("a/plan.md", "# Plan"); put("a/near.md", "see [[plan]]"); put("b/far.md", "x [[../a/plan|the plan]] y"); put("b/bare.md", "[[plan#Part|p]]"); put("b/word.md", "a plan, no link"); put("b/other.md", "[[../c/plan]]"); put("health/h.md", "[[../a/plan]]");
    let n = vault::notes(&root);
    let mut l = vault::linked_from(&root, &n, "a/plan.md", false); l.sort();
    let all = vault::linked_from(&root, &n, "a/plan.md", true).len();
    let r = (vault::resolve(&root, &n, "b/plan.md"), vault::resolve(&root, &n, "b/none.md"));
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(l, ["a/near.md", "b/bare.md", "b/far.md"]); assert_eq!(all, 4);
    assert_eq!(r, (Some("a/plan.md".into()), None));
}
#[test] fn a_long_quote_is_one_paragraph() {
    let x = vault::parse_doc("a.md", "> one\n> two\n>\n> three\n> - item\n\n> [!note] Title\n> body\n> more\n\n> last");
    let k: Vec<_> = x.blocks.iter().filter(|b| b.0 == Bk::Quote).map(|b| b.2.as_str()).collect();
    assert_eq!(k, ["one two", "three", "- item", "Title", "body more", "last"]);
}
#[test] fn today_comes_first_and_late_stays_together() {
    let v = [task("a", Some("2026-12-20"), false, false), task("b", Some("2026-12-25"), false, false), task("c", Some("2026-09-01"), false, false), task("d", None, false, false)];
    assert_eq!(merge(&v, &[], d("2026-12-25"), false, &[]).0.iter().map(|x| x.0).collect::<Vec<_>>(), [Group::Today, Group::Late, Group::Old, Group::NoDate]);
}
#[test] fn private_labels_and_pill_names() {
    let v = serde_json::json!({"results": [{"id": "1", "content": "x", "labels": ["Health"]}, {"id": "2", "content": "y", "labels": ["school"]}]});
    assert_eq!(net::parse_todoist(v["results"].as_array().unwrap(), &[]).0.iter().map(|t| t.private).collect::<Vec<_>>(), [true, false]);
    assert_eq!(crate::agenda::public_title("Dinner, then tea"), "Dinner"); assert_eq!(crate::agenda::public_title("Reading, wind down"), "Reading, wind down");
}

#[test] fn todoist_projects_name_the_columns() {
    let j = |s: &str| serde_json::from_str::<Vec<serde_json::Value>>(s).unwrap();
    let p = j(r#"[{"id":"b","name":"School","child_order":2},{"id":"a","name":"📥 Inbox","child_order":9,"inbox_project":true},{"id":"c","name":"Gaming","child_order":1},{"id":"z","name":"Old","is_archived":true}]"#);
    let t = j(r#"[{"id":"1","content":"Essay","project_id":"b"},{"id":"2","content":"Outline","project_id":"b","parent_id":"1"},{"id":"3","content":"Doctor","project_id":"a","labels":["health"]},{"id":"4","content":"Forms","project_id":"a","parent_id":"3"},{"id":"5","content":"Lost","project_id":"q"}]"#);
    let (t, projects) = net::parse_todoist(&t, &p);
    let lists: Vec<String> = projects.iter().map(|p| p.1.clone()).collect(); assert_eq!(projects[1].0, "c");
    assert_eq!(lists, ["Inbox", "Gaming", "School"]);
    assert_eq!(t.iter().map(|t| (t.list.as_str(), t.parent.as_str(), t.private)).collect::<Vec<_>>(), [("School", "", false), ("School", "Essay", false), ("Inbox", "", true), ("Inbox", "Doctor", true), ("Todoist", "", false)]);
    let mut v = task("From the vault", Some("2026-12-20"), false, false); v.list = "school".into();
    let mut w = task("Other", None, false, false); w.list = "Career".into();
    let (g, _, _) = merge(&[v, w], &t, d("2026-12-25"), false, &[]);
    let show = |by| board(&g, by, &lists).into_iter().map(|c| (c.0, c.1.len())).collect::<Vec<_>>();
    let w = |v: &[(&str, usize)]| v.iter().map(|x| (x.0.to_string(), x.1)).collect::<Vec<_>>();
    assert_eq!(show(0), w(&[("Inbox", 0), ("Gaming", 0), ("School", 3), ("Todoist", 1), ("Career", 1)]).tap_sorted(&show(0)));
    assert_eq!(show(1), w(&[("Late", 1), ("Today", 0), ("Next 7 days", 0), ("Later", 0), ("No date", 4)]));
    assert_eq!(show(2), w(&[("Essay", 1), ("On their own", 4)]));
}
/// Columns that only the tasks name come in the order of the tasks, which isn't fixed here.
trait Tap { fn tap_sorted(self, like: &Self) -> Self; }
impl Tap for Vec<(String, usize)> { fn tap_sorted(mut self, like: &Self) -> Self { self.sort_by_key(|x| like.iter().position(|y| y.0 == x.0)); self } }
#[test] fn a_wrong_todoist_paste_says_what_is_wrong() {
    let k = "0123456789abcdef0123456789abcdef01234567";
    for good in [k.to_string(), format!("  {k}\r\n"), format!("\"{k}\""), format!("Bearer {k}"), format!("\u{200b}{k}"), format!("{k}{k}"), "td_live-0123456789abcdef.0123456789abcdef".into()] { let r = net::check_todoist_key(&good); assert!(r.is_ok(), "{good:?} {r:?}"); if good.contains(k) { assert_eq!(r.unwrap(), k); } }
    for (bad, says) in [("", "empty"), ("https://app.todoist.com/app/settings/integrations/developer", "web address"), ("me@example.com", "one long word"), ("0123456789", "10 characters")] { let e = net::check_todoist_key(bad).unwrap_err(); assert!(e.contains(says), "{e}"); assert!(bad.is_empty() || !e.contains(bad), "the paste itself stays off the screen"); }
}
#[test] fn the_calendar_starts_on_sunday() {
    let t = d("2026-12-25");
    assert_eq!(weeks(t, false, 3), (d("2026-12-20"), 3)); assert_eq!(weeks_title(d("2026-12-20"), 3, t, false), "Dec 20 to Jan 9, 2027");
    assert_eq!(weeks(t, true, 3), (d("2026-11-29"), 5)); assert_eq!(weeks_title(d("2026-11-29"), 5, t, true), "December 2026");
    assert_eq!(weeks(d("2027-01-31"), true, 3), (d("2026-12-27"), 6)); assert_eq!(weeks(d("2026-02-10"), true, 3), (d("2026-02-01"), 4));
    assert!(found("jap 9", &["Japanese", "9 AM"]) && !found("jap x", &["Japanese"]) && found("", &["a"]));
}

#[test] fn routine_blocks_are_told_from_events() {
    for yes in ["Up at 6\n\n[Term routine] Part of the weekly routine", "[Holiday routine]", "Part of my daily routine"] { assert!(says_routine(yes), "{yes}"); }
    for no in ["Mode: F2F", "Talk about my routine [notes]", "[a very long remark in brackets that happens to have routine in it]", ""] { assert!(!says_routine(no), "{no}"); }
    let ev = |title: &str, day: u32, h: u32, all_day| { let start = d("2026-12-01").and_hms_opt(h, 0, 0).unwrap() + chrono::Duration::days(day as i64); Item { title: title.into(), start, end: start + chrono::Duration::hours(1), all_day, detail: String::new(), kind: kind_of(title, ""), source: String::new(), routine: false } };
    let mut v: Vec<Item> = (0..4).map(|n| ev("Treadmill", n * 2, 10, false)).chain((0..6).map(|n| ev("Networks class", n * 3, 9, false))).chain((0..5).map(|n| ev("Trip", n, 0, true))).collect();
    v.push(ev("Sleep", 0, 23, false)); v.push(ev("Movie", 0, 19, false));
    mark_routine(&mut v);
    let mut on: Vec<&str> = v.iter().filter(|i| i.routine).map(|i| i.title.as_str()).collect(); on.dedup();
    assert_eq!(on, ["Treadmill", "Sleep"], "a class on every third day and a trip are events");
}
#[test] fn a_ticked_task_keeps_its_vault_note_away() {
    let v = [task("Print the form for the trip", Some("2027-01-06"), false, false)];
    let key = ticked_key(&v[0]); assert_eq!(key, "n.md|2027-01-06");
    let m = |v: &[vault::Task], t: &[vault::Task], k: &[String]| { let (g, _, n) = merge(v, t, d("2026-12-25"), false, k); (g.iter().map(|g| g.1.len()).sum::<usize>(), n) };
    assert_eq!(m(&v, &[], &[key.clone()]), (0, 1)); assert_eq!(m(&v, &[], &[]), (1, 0));
    let td = [task("Print the form for the trip", Some("2027-01-06"), true, false)];
    assert_eq!(m(&v, &td, &[key.clone()]), (1, 0), "open again in Todoist, so it shows");
    let mut later = v.clone(); later[0].due = Some(d("2027-02-06")); assert_eq!(m(&later, &[], &[key]), (1, 0));
}
#[test] fn todoist_times_and_ids() {
    std::env::set_var("TZ", "Asia/Manila");
    let v = serde_json::json!([{"id":"6a","content":"Jan 4: x","project_id":"p1","priority":4,"due":{"date":"2027-01-04T23:30:00Z","is_recurring":true,"string":"every day"}},{"id":"../x","content":"y","due":{"date":"2027-01-05T09:00:00"}}]);
    let t = net::parse_todoist(v.as_array().unwrap(), &[]).0;
    let l = t[0].live.as_ref().unwrap();
    assert_eq!((t[0].due, l.time.unwrap().to_string().as_str(), l.fixed, l.repeats.as_str(), l.rank, l.content.as_str()), (Some(d("2027-01-05")), "07:30:00", true, "every day", 4, "Jan 4: x"));
    assert!(t[1].live.is_none(), "an id that could change the address is dropped");
}

#[test] fn shortcuts_pick_themselves() {
    use vault::{Note, Why};
    let at = |n| Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(n));
    let n = |p: &str, m| Note { path: p.into(), name: String::new(), modified: at(m), private: vault::is_private(p) };
    let v = [n("academic/new.md", 9), n("academic/old.md", 1), n("academic/study-plan.md", 2), n("academic/health/x.md", 20), n("career/_index.md", 1), n("games/a.md", 5)];
    let got = |pins: &[&str], dir, rest| vault::shortcuts(&v, &pins.iter().map(|p| p.to_string()).collect::<Vec<_>>(), dir, rest, false);
    assert_eq!(got(&[], "academic", false), [("academic/study-plan.md".into(), Why::Plan), ("academic/new.md".into(), Why::Newest)], "private notes stay out");
    assert_eq!(got(&["academic/old.md"], "academic", false)[0], ("academic/old.md".into(), Why::Pinned));
    assert_eq!(got(&["games/a.md"], "wiki", true), [("games/a.md".into(), Why::Pinned)], "a pin from any other folder has a place");
    assert_eq!(got(&["games/a.md"], "career", false), [("career/_index.md".into(), Why::Index)]);
}

#[test] fn holidays_are_the_ones_in_the_proclamations() {
    use holidays::{on, Day::*};
    let year = |y: i32| -> Vec<String> { let a = NaiveDate::from_ymd_opt(y, 1, 1).unwrap(); (0..366).map(|n| a + chrono::Duration::days(n)).filter(|x| x.format("%Y").to_string() == y.to_string()).filter_map(|x| on(x).map(|h| format!("{} {} {}", x.format("%m-%d"), match h.1 { Regular => "R", Special => "S", Working => "W", Expected => "E", ByLaw => "L" }, h.0))).collect() };
    assert_eq!(year(2026), ["01-01 R New Year's Day", "02-17 S Chinese New Year", "02-25 W EDSA People Power Anniversary", "03-20 R Eid'l Fitr", "04-02 R Maundy Thursday", "04-03 R Good Friday", "04-04 S Black Saturday", "04-09 R Araw ng Kagitingan", "05-01 R Labor Day", "05-27 R Eid'l Adha", "06-12 R Independence Day", "08-21 S Ninoy Aquino Day", "08-31 R National Heroes Day", "11-01 S All Saints' Day", "11-02 S All Souls' Day", "11-30 R Bonifacio Day", "12-08 S Immaculate Conception of Mary", "12-24 S Christmas Eve", "12-25 R Christmas Day", "12-30 R Rizal Day", "12-31 S Last Day of the Year"]);
    assert_eq!(year(2027), ["01-01 R New Year's Day", "02-06 S Chinese New Year", "02-25 W EDSA People Power Anniversary", "03-10 E Eid'l Fitr", "03-25 R Maundy Thursday", "03-26 R Good Friday", "03-27 S Black Saturday", "04-09 R Araw ng Kagitingan", "05-01 R Labor Day", "05-17 E Eid'l Adha", "06-12 R Independence Day", "08-21 S Ninoy Aquino Day", "08-30 R National Heroes Day", "11-01 S All Saints' Day", "11-02 S All Souls' Day", "11-30 R Bonifacio Day", "12-08 S Immaculate Conception of Mary", "12-24 S Christmas Eve", "12-25 R Christmas Day", "12-30 R Rizal Day", "12-31 S Last Day of the Year"]);
    let later = year(2028); assert_eq!(later.len(), 14); assert!(later.iter().all(|x| x.contains(" L ")));
    assert!(later.contains(&"04-13 L Maundy Thursday".into()) && later.contains(&"08-28 L National Heroes Day".into()));
    assert!(year(2025).is_empty());
}
#[test] fn a_holiday_shows_once() {
    let ev = |title: &str, day: &str, source: &str, all_day| { let start = d(day).and_hms_opt(0, 0, 0).unwrap(); Item { title: title.into(), start, end: start + chrono::Duration::days(1), all_day, detail: String::new(), kind: Kind::Other, source: source.into(), routine: false } };
    let names = |v: &[Item]| v.iter().map(|i| i.title.clone()).collect::<Vec<_>>();
    const G: &str = "Holidays in Philippines";
    let mut v = vec![ev("The Day of Valor", "2027-04-09", G, true), ev("Trip", "2027-04-09", "Family", true), ev("Lunch", "2027-04-09", "Family", false)];
    holidays::add(&mut v, d("2027-04-09"), true); assert_eq!(names(&v), ["Araw ng Kagitingan", "Trip", "Lunch"]);
    // A date that isn't final comes from the connected calendar, when it has one.
    let mut v = vec![ev("Eid al-Fitr", "2027-03-10", G, true)];
    holidays::add(&mut v, d("2027-03-10"), true); assert_eq!(names(&v), ["Eid al-Fitr"]);
    let mut v = vec![]; holidays::add(&mut v, d("2027-03-10"), false); assert_eq!((names(&v), v[0].detail.as_str()), (vec!["Eid'l Fitr".into()], "Regular holiday, date not final yet"));
    // Days without one, and what else Google marks, stay as they are.
    let mut v = vec![ev("Easter Sunday", "2027-03-28", G, true)]; holidays::add(&mut v, d("2027-03-28"), true); assert_eq!(names(&v), ["Easter Sunday"]);
    let only = [holidays::item(d("2026-12-30")).unwrap()];
    assert_eq!(left_today(&only, t("2026-12-30 09:00")).1, "Nothing planned today");
}
