//! National holidays in the Philippines, as all-day events. They are built in, so they show without an account.
//!
//! 2026: Proclamation 1006 (Sep 3, 2025), with Eid'l Fitr on Mar 20 and Eid'l Adha on May 27 as declared later (Proclamation 1264).
//! 2027: Proclamation 1427 (Sep 8, 2026). The two Eid dates are proclaimed a few days ahead, so until then they are marked as expected.
//! Later years: only the days that the law itself names, until that year's proclamation is out.
use crate::agenda::{Item, Kind};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime};

pub const SOURCE: &str = "Philippine holidays";
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Day { Regular, Special, Working, Expected, ByLaw }
impl Day {
    pub fn text(self) -> &'static str { match self {
        Day::Regular => "Regular holiday", Day::Special => "Special non-working day", Day::Working => "Special working day",
        Day::Expected => "Regular holiday, date not final yet", Day::ByLaw => "Holiday by law, this year's list isn't out yet",
    } }
}
use Day::*;

/// The same date every year: month, day, name.
const REGULAR: [(u32, u32, &str); 7] = [(1, 1, "New Year's Day"), (4, 9, "Araw ng Kagitingan"), (5, 1, "Labor Day"), (6, 12, "Independence Day"), (11, 30, "Bonifacio Day"), (12, 25, "Christmas Day"), (12, 30, "Rizal Day")];
const SPECIAL: [(u32, u32, &str); 4] = [(8, 21, "Ninoy Aquino Day"), (11, 1, "All Saints' Day"), (12, 8, "Immaculate Conception of Mary"), (12, 31, "Last Day of the Year")];
/// What only that year's proclamations say.
const PROCLAIMED: [(i32, u32, u32, &str, Day); 14] = [
    (2026, 2, 17, "Chinese New Year", Special), (2026, 2, 25, "EDSA People Power Anniversary", Working), (2026, 3, 20, "Eid'l Fitr", Regular), (2026, 4, 4, "Black Saturday", Special),
    (2026, 5, 27, "Eid'l Adha", Regular), (2026, 11, 2, "All Souls' Day", Special), (2026, 12, 24, "Christmas Eve", Special),
    (2027, 2, 6, "Chinese New Year", Special), (2027, 2, 25, "EDSA People Power Anniversary", Working), (2027, 3, 10, "Eid'l Fitr", Expected), (2027, 3, 27, "Black Saturday", Special),
    (2027, 5, 17, "Eid'l Adha", Expected), (2027, 11, 2, "All Souls' Day", Special), (2027, 12, 24, "Christmas Eve", Special),
];

fn easter(y: i32) -> NaiveDate {
    let (a, b, c) = (y % 19, y / 100, y % 100);
    let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    let n = h + l - 7 * ((a + 11 * h + 22 * l) / 451) + 114;
    NaiveDate::from_ymd_opt(y, (n / 31) as u32, (n % 31 + 1) as u32).unwrap_or_default()
}
/// The holiday on this day. Nothing before 2026.
pub fn on(d: NaiveDate) -> Option<(&'static str, Day)> {
    let (y, at) = (d.year(), (d.month(), d.day()));
    if y < 2026 { return None; }
    let law = |k| if y > 2027 { ByLaw } else { k };
    if let Some(x) = PROCLAIMED.iter().find(|x| x.0 == y && (x.1, x.2) == at) { return Some((x.3, x.4)); }
    if let Some(x) = REGULAR.iter().find(|x| (x.0, x.1) == at) { return Some((x.2, law(Regular))); }
    if let Some(x) = SPECIAL.iter().find(|x| (x.0, x.1) == at) { return Some((x.2, law(Special))); }
    // The last Monday of August
    if d.month() == 8 && d.weekday() == chrono::Weekday::Mon && d.day() > 24 { return Some(("National Heroes Day", law(Regular))); }
    match (easter(y) - d).num_days() { 3 => Some(("Maundy Thursday", law(Regular))), 2 => Some(("Good Friday", law(Regular))), _ => None }
}
pub fn item(d: NaiveDate) -> Option<Item> {
    let (name, k) = on(d)?;
    let start = d.and_time(NaiveTime::MIN);
    Some(Item { title: name.into(), start, end: start + Duration::days(1), all_day: true, detail: k.text().into(), kind: Kind::Other, source: SOURCE.into(), routine: false })
}
/// Google's own calendar of Philippine holidays, which many people have switched on.
pub fn is_theirs(i: &Item) -> bool { let s = i.source.to_lowercase(); i.all_day && s.contains("holiday") && s.contains("philippine") && i.source != SOURCE }
/// Puts the day's holiday first and takes out the copy from a connected calendar. That calendar follows an Eid date
/// once it's proclaimed, so `theirs`, which says it is connected, keeps the expected dates here away.
pub fn add(v: &mut Vec<Item>, d: NaiveDate, theirs: bool) {
    let Some(h) = item(d).filter(|_| !(theirs && on(d).is_some_and(|x| x.1 == Expected))) else { return };
    v.retain(|i| !(is_theirs(i) || i.all_day && i.title.eq_ignore_ascii_case(&h.title)));
    v.insert(0, h);
}
