//! Calendar rules: which events appear on which day of a given year.
//! Key dates (birthdays, anniversaries...), UK bank holidays by region,
//! and optional "extras" such as Mother's Day and clock changes.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Birthday,
    Anniversary,
    Event,
    Once,
    Holiday,
    Extra,
}

impl Kind {
    pub fn order(self) -> u8 {
        match self {
            Kind::Birthday => 0,
            Kind::Anniversary => 1,
            Kind::Once => 2,
            Kind::Event => 3,
            Kind::Holiday => 4,
            Kind::Extra => 5,
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "birthday" => Kind::Birthday,
            "anniversary" => Kind::Anniversary,
            "event" => Kind::Event,
            "once" => Kind::Once,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Region {
    UnitedStates,
    EnglandWales,
    Scotland,
    NorthernIreland,
}

impl Region {
    /// Anything unrecognised (or not set yet) means the United States.
    pub fn parse(s: &str) -> Region {
        match s {
            "england-wales" => Region::EnglandWales,
            "scotland" => Region::Scotland,
            "northern-ireland" => Region::NorthernIreland,
            _ => Region::UnitedStates,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Region::UnitedStates => "us",
            Region::EnglandWales => "england-wales",
            Region::Scotland => "scotland",
            Region::NorthernIreland => "northern-ireland",
        }
    }
}

/// A stored key date, as the rules need it.
#[derive(Debug, Clone)]
pub struct KeyDate {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub month: u32,
    pub day: u32,
    pub start_year: Option<i32>,
    pub colour: Option<String>,
    pub show: bool,
    /// Per-year override for the year being built: (label, hidden)
    pub override_label: Option<String>,
    pub override_hidden: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DayEvent {
    /// The key date it comes from; None for holidays and other days.
    pub id: Option<String>,
    pub label: String,
    pub kind: Kind,
    pub colour: Option<String>,
}

/// Events for a whole year, keyed by (month, day).
pub type YearEvents = BTreeMap<(u32, u32), Vec<DayEvent>>;

pub fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    let next = if m == 12 { NaiveDate::from_ymd_opt(y + 1, 1, 1) } else { NaiveDate::from_ymd_opt(y, m + 1, 1) };
    (next.unwrap() - NaiveDate::from_ymd_opt(y, m, 1).unwrap()).num_days() as u32
}

pub fn ordinal(n: i32) -> String {
    let v = n % 100;
    let suf = if (11..=13).contains(&v) {
        "th"
    } else {
        match n % 10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        }
    };
    format!("{n}{suf}")
}

/// Anonymous Gregorian algorithm.
pub fn easter(y: i32) -> NaiveDate {
    let a = y % 19;
    let b = y / 100;
    let c = y % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = ((h + l - 7 * m + 114) % 31) + 1;
    NaiveDate::from_ymd_opt(y, month as u32, day as u32).unwrap()
}

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

/// nth (1-based) given weekday of a month.
fn nth_weekday(y: i32, m: u32, wd: Weekday, n: u32) -> NaiveDate {
    let first = d(y, m, 1);
    let offset = (7 + wd.num_days_from_monday() as i64 - first.weekday().num_days_from_monday() as i64) % 7;
    first + Duration::days(offset + 7 * (n as i64 - 1))
}

fn last_weekday(y: i32, m: u32, wd: Weekday) -> NaiveDate {
    let last = d(y, m, days_in_month(y, m));
    let back = (7 + last.weekday().num_days_from_monday() as i64 - wd.num_days_from_monday() as i64) % 7;
    last - Duration::days(back)
}

fn is_weekend(date: NaiveDate) -> bool {
    matches!(date.weekday(), Weekday::Sat | Weekday::Sun)
}

/// US federal holidays. Each shows on its real date (as printed US wall calendars do),
/// not on the weekday it is "observed" when it lands on a weekend.
pub fn us_holidays(y: i32) -> Vec<(NaiveDate, String)> {
    let mut v = vec![
        (d(y, 1, 1), "New Year's Day".to_string()),
        (nth_weekday(y, 1, Weekday::Mon, 3), "Martin Luther King Jr. Day".to_string()),
        (nth_weekday(y, 2, Weekday::Mon, 3), "Presidents' Day".to_string()),
        (last_weekday(y, 5, Weekday::Mon), "Memorial Day".to_string()),
        (d(y, 7, 4), "Independence Day".to_string()),
        (nth_weekday(y, 9, Weekday::Mon, 1), "Labor Day".to_string()),
        (nth_weekday(y, 10, Weekday::Mon, 2), "Columbus Day".to_string()),
        (d(y, 11, 11), "Veterans Day".to_string()),
        (nth_weekday(y, 11, Weekday::Thu, 4), "Thanksgiving".to_string()),
        (d(y, 12, 25), "Christmas Day".to_string()),
    ];
    // Juneteenth became a federal holiday in 2021.
    if y >= 2021 {
        v.push((d(y, 6, 19), "Juneteenth".to_string()));
    }
    v.sort_by_key(|(dt, _)| *dt);
    v
}

/// Holidays for a region: US federal holidays, or UK bank holidays with substitute days.
/// UK: holidays on a weekday keep their date; any that fall at a weekend move,
/// in order, to the next weekday that is not already a holiday.
pub fn bank_holidays(y: i32, region: Region) -> Vec<(NaiveDate, String)> {
    if region == Region::UnitedStates {
        return us_holidays(y);
    }
    let e = easter(y);
    // (date, name, substitutable)
    let mut fixed: Vec<(NaiveDate, &str, bool)> = vec![(d(y, 1, 1), "New Year's Day", true)];
    if region == Region::Scotland {
        fixed.push((d(y, 1, 2), "2nd January", true));
    }
    if region == Region::NorthernIreland {
        fixed.push((d(y, 3, 17), "St Patrick's Day", true));
    }
    fixed.push((e - Duration::days(2), "Good Friday", false));
    if region != Region::Scotland {
        fixed.push((e + Duration::days(1), "Easter Monday", false));
    }
    fixed.push((nth_weekday(y, 5, Weekday::Mon, 1), "Early May bank holiday", false));
    fixed.push((last_weekday(y, 5, Weekday::Mon), "Spring bank holiday", false));
    if region == Region::NorthernIreland {
        fixed.push((d(y, 7, 12), "Battle of the Boyne", true));
    }
    if region == Region::Scotland {
        fixed.push((nth_weekday(y, 8, Weekday::Mon, 1), "Summer bank holiday", false));
    } else {
        fixed.push((last_weekday(y, 8, Weekday::Mon), "Summer bank holiday", false));
    }
    if region == Region::Scotland {
        fixed.push((d(y, 11, 30), "St Andrew's Day", true));
    }
    fixed.push((d(y, 12, 25), "Christmas Day", true));
    fixed.push((d(y, 12, 26), "Boxing Day", true));

    let mut out: Vec<(NaiveDate, String)> = Vec::new();
    let mut taken: HashSet<NaiveDate> = HashSet::new();
    // The holiday itself always shows on its own date.
    for (date, name, _) in &fixed {
        out.push((*date, name.to_string()));
        if !is_weekend(*date) {
            taken.insert(*date);
        }
    }
    // Then substitute weekdays for those at a weekend.
    for (date, _, sub) in &fixed {
        if *sub && is_weekend(*date) {
            let mut c = *date + Duration::days(1);
            while is_weekend(c) || taken.contains(&c) {
                c += Duration::days(1);
            }
            taken.insert(c);
            out.push((c, "Bank holiday".to_string()));
        }
    }
    out.sort_by_key(|(dt, _)| *dt);
    out
}

/// Well-known days that aren't public holidays, for the region's calendar.
pub fn extras(y: i32, region: Region) -> Vec<(NaiveDate, String)> {
    let e = easter(y);
    if region == Region::UnitedStates {
        let mut v = vec![
            (d(y, 2, 2), "Groundhog Day".to_string()),
            (d(y, 2, 14), "Valentine's Day".to_string()),
            (nth_weekday(y, 3, Weekday::Sun, 2), "Daylight saving begins".to_string()),
            (d(y, 3, 17), "St. Patrick's Day".to_string()),
            (e, "Easter Sunday".to_string()),
            (nth_weekday(y, 5, Weekday::Sun, 2), "Mother's Day".to_string()),
            (nth_weekday(y, 6, Weekday::Sun, 3), "Father's Day".to_string()),
            (d(y, 10, 31), "Halloween".to_string()),
            (nth_weekday(y, 11, Weekday::Sun, 1), "Daylight saving ends".to_string()),
            (d(y, 12, 24), "Christmas Eve".to_string()),
            (d(y, 12, 31), "New Year's Eve".to_string()),
        ];
        v.sort_by_key(|(dt, _)| *dt);
        return v;
    }
    let mut v = vec![
        (d(y, 2, 14), "Valentine's Day".to_string()),
        (e - Duration::days(47), "Pancake Day".to_string()),
        (e - Duration::days(21), "Mother's Day".to_string()),
        (e, "Easter Sunday".to_string()),
        (last_weekday(y, 3, Weekday::Sun), "Clocks go forward".to_string()),
        (nth_weekday(y, 6, Weekday::Sun, 3), "Father's Day".to_string()),
        (last_weekday(y, 10, Weekday::Sun), "Clocks go back".to_string()),
        (d(y, 10, 31), "Halloween".to_string()),
        (d(y, 11, 5), "Bonfire Night".to_string()),
        (d(y, 12, 24), "Christmas Eve".to_string()),
        (d(y, 12, 31), "New Year's Eve".to_string()),
    ];
    v.sort_by_key(|(dt, _)| *dt);
    v
}

pub fn possessive(name: &str) -> String {
    format!("{name}'s")
}

/// The label a key date shows in a given year, or None if it doesn't appear.
pub fn label_for(k: &KeyDate, year: i32) -> Option<(u32, u32, String)> {
    if !k.show || k.override_hidden {
        return None;
    }
    if k.kind == Kind::Once && k.start_year != Some(year) {
        return None;
    }
    if k.kind != Kind::Once {
        if let Some(sy) = k.start_year {
            if sy > year {
                return None;
            }
        }
    }
    let (m, mut day) = (k.month, k.day);
    if m == 2 && day == 29 && !is_leap(year) {
        day = 28;
    }
    if day > days_in_month(year, m) {
        return None;
    }
    if let Some(l) = &k.override_label {
        if !l.trim().is_empty() {
            return Some((m, day, l.trim().to_string()));
        }
    }
    let label = match (k.kind, k.start_year) {
        (Kind::Birthday, Some(sy)) if year > sy => format!("{} {}", possessive(&k.name), ordinal(year - sy)),
        (Kind::Birthday, _) => format!("{} birthday", possessive(&k.name)),
        (Kind::Anniversary, Some(sy)) if year > sy => format!("{} · {} yrs", k.name, year - sy),
        _ => k.name.clone(),
    };
    Some((m, day, label))
}

pub fn year_events(year: i32, dates: &[KeyDate], holidays: bool, region: Region, show_extras: bool) -> YearEvents {
    let mut map: YearEvents = BTreeMap::new();
    for k in dates {
        if let Some((m, day, label)) = label_for(k, year) {
            map.entry((m, day)).or_default().push(DayEvent { id: Some(k.id.clone()), label, kind: k.kind, colour: k.colour.clone() });
        }
    }
    if holidays {
        for (dt, name) in bank_holidays(year, region) {
            map.entry((dt.month(), dt.day())).or_default().push(DayEvent { id: None, label: name, kind: Kind::Holiday, colour: None });
        }
    }
    if show_extras {
        for (dt, name) in extras(year, region) {
            map.entry((dt.month(), dt.day())).or_default().push(DayEvent { id: None, label: name, kind: Kind::Extra, colour: None });
        }
    }
    for v in map.values_mut() {
        v.sort_by_key(|e| e.kind.order());
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ew(y: i32) -> Vec<(String, String)> {
        bank_holidays(y, Region::EnglandWales).into_iter().map(|(d, n)| (d.format("%Y-%m-%d").to_string(), n)).collect()
    }
    fn has(list: &[(String, String)], date: &str, name: &str) -> bool {
        list.iter().any(|(d, n)| d == date && n == name)
    }

    #[test]
    fn easter_dates() {
        assert_eq!(easter(2024), d(2024, 3, 31));
        assert_eq!(easter(2025), d(2025, 4, 20));
        assert_eq!(easter(2026), d(2026, 4, 5));
        assert_eq!(easter(2027), d(2027, 3, 28));
        assert_eq!(easter(2028), d(2028, 4, 16));
        assert_eq!(easter(2030), d(2030, 4, 21));
        assert_eq!(easter(2038), d(2038, 4, 25));
    }

    #[test]
    fn england_wales_2027() {
        // GOV.UK published list for 2027
        let l = ew(2027);
        assert!(has(&l, "2027-01-01", "New Year's Day"));
        assert!(has(&l, "2027-03-26", "Good Friday"));
        assert!(has(&l, "2027-03-29", "Easter Monday"));
        assert!(has(&l, "2027-05-03", "Early May bank holiday"));
        assert!(has(&l, "2027-05-31", "Spring bank holiday"));
        assert!(has(&l, "2027-08-30", "Summer bank holiday"));
        // Christmas Day is a Saturday, Boxing Day a Sunday
        assert!(has(&l, "2027-12-27", "Bank holiday"));
        assert!(has(&l, "2027-12-28", "Bank holiday"));
    }

    #[test]
    fn christmas_on_sunday_2022() {
        let l = ew(2022);
        assert!(has(&l, "2022-12-26", "Boxing Day"));
        assert!(has(&l, "2022-12-27", "Bank holiday"));
        assert!(!l.iter().any(|(d, _)| d == "2022-12-28"));
    }

    #[test]
    fn new_year_on_saturday_2022() {
        let l = ew(2022);
        assert!(has(&l, "2022-01-03", "Bank holiday"));
        let s: Vec<_> = bank_holidays(2022, Region::Scotland).into_iter().map(|(d, n)| (d.format("%Y-%m-%d").to_string(), n)).collect();
        // Scotland 2022: 3 and 4 January
        assert!(has(&s, "2022-01-03", "Bank holiday"));
        assert!(has(&s, "2022-01-04", "Bank holiday"));
    }

    #[test]
    fn scotland_rules() {
        let s: Vec<_> = bank_holidays(2027, Region::Scotland).into_iter().map(|(d, n)| (d.format("%Y-%m-%d").to_string(), n)).collect();
        assert!(has(&s, "2027-01-04", "Bank holiday")); // 2 Jan is a Saturday
        assert!(has(&s, "2027-08-02", "Summer bank holiday"));
        assert!(has(&s, "2027-11-30", "St Andrew's Day"));
        assert!(!s.iter().any(|(_, n)| n == "Easter Monday"));
    }

    #[test]
    fn northern_ireland_rules() {
        let s: Vec<_> = bank_holidays(2026, Region::NorthernIreland).into_iter().map(|(d, n)| (d.format("%Y-%m-%d").to_string(), n)).collect();
        assert!(has(&s, "2026-03-17", "St Patrick's Day"));
        assert!(has(&s, "2026-07-12", "Battle of the Boyne")); // a Sunday
        assert!(has(&s, "2026-07-13", "Bank holiday"));
    }

    #[test]
    fn ordinals() {
        for (n, s) in [(1, "1st"), (2, "2nd"), (3, "3rd"), (4, "4th"), (11, "11th"), (12, "12th"), (13, "13th"), (21, "21st"), (22, "22nd"), (101, "101st"), (111, "111th")] {
            assert_eq!(ordinal(n), s);
        }
    }

    fn kd(name: &str, kind: Kind, m: u32, day: u32, sy: Option<i32>) -> KeyDate {
        KeyDate { id: "x".into(), name: name.into(), kind, month: m, day, start_year: sy, colour: None, show: true, override_label: None, override_hidden: false }
    }

    #[test]
    fn labels() {
        assert_eq!(label_for(&kd("Tom", Kind::Birthday, 4, 3, Some(2019)), 2027).unwrap().2, "Tom's 8th");
        assert_eq!(label_for(&kd("Tom", Kind::Birthday, 4, 3, None), 2027).unwrap().2, "Tom's birthday");
        assert_eq!(label_for(&kd("Mum & Dad", Kind::Anniversary, 4, 20, Some(1991)), 2027).unwrap().2, "Mum & Dad · 36 yrs");
        assert!(label_for(&kd("Baby", Kind::Birthday, 4, 3, Some(2028)), 2027).is_none());
        assert!(label_for(&kd("Trip", Kind::Once, 6, 1, Some(2026)), 2027).is_none());
        assert_eq!(label_for(&kd("Trip", Kind::Once, 6, 1, Some(2027)), 2027).unwrap().2, "Trip");
        let mut h = kd("Nan", Kind::Birthday, 1, 5, Some(1947));
        h.override_label = Some("Nan's 80th!!".into());
        assert_eq!(label_for(&h, 2027).unwrap().2, "Nan's 80th!!");
        h.override_hidden = true;
        assert!(label_for(&h, 2027).is_none());
    }

    #[test]
    fn leap_day() {
        let k = kd("Leap", Kind::Birthday, 2, 29, Some(2000));
        let (m, day, _) = label_for(&k, 2027).unwrap();
        assert_eq!((m, day), (2, 28));
        assert_eq!(label_for(&k, 2028).unwrap().1, 29);
    }

    #[test]
    fn extras_2027() {
        let x: Vec<_> = extras(2027, Region::EnglandWales).into_iter().map(|(d, n)| (d.format("%Y-%m-%d").to_string(), n)).collect();
        assert!(has(&x, "2027-03-07", "Mother's Day"));
        assert!(has(&x, "2027-03-28", "Clocks go forward"));
        assert!(has(&x, "2027-06-20", "Father's Day"));
        assert!(has(&x, "2027-10-31", "Clocks go back"));
        assert!(has(&x, "2027-02-09", "Pancake Day"));
    }

    fn us(y: i32) -> Vec<(String, String)> {
        us_holidays(y).into_iter().map(|(d, n)| (d.format("%Y-%m-%d").to_string(), n)).collect()
    }

    #[test]
    fn us_holidays_2027() {
        // OPM federal holiday schedule for 2027 (actual dates)
        let l = us(2027);
        assert!(has(&l, "2027-01-01", "New Year's Day"));
        assert!(has(&l, "2027-01-18", "Martin Luther King Jr. Day"));
        assert!(has(&l, "2027-02-15", "Presidents' Day"));
        assert!(has(&l, "2027-05-31", "Memorial Day"));
        assert!(has(&l, "2027-06-19", "Juneteenth")); // a Saturday: still printed on the 19th
        assert!(has(&l, "2027-07-04", "Independence Day"));
        assert!(has(&l, "2027-09-06", "Labor Day"));
        assert!(has(&l, "2027-10-11", "Columbus Day"));
        assert!(has(&l, "2027-11-11", "Veterans Day"));
        assert!(has(&l, "2027-11-25", "Thanksgiving"));
        assert!(has(&l, "2027-12-25", "Christmas Day"));
        assert_eq!(l.len(), 11);
        // none of the UK days
        assert!(!l.iter().any(|(_, n)| n.contains("Bank holiday") || n == "Boxing Day" || n == "Good Friday"));
    }

    #[test]
    fn us_holidays_2026_and_juneteenth_start() {
        let l = us(2026);
        assert!(has(&l, "2026-11-26", "Thanksgiving"));
        assert!(has(&l, "2026-09-07", "Labor Day"));
        assert!(has(&l, "2026-05-25", "Memorial Day"));
        assert!(has(&l, "2026-01-19", "Martin Luther King Jr. Day"));
        assert!(!us(2020).iter().any(|(_, n)| n == "Juneteenth"));
        assert_eq!(us(2020).len(), 10);
    }

    #[test]
    fn us_extras_2027() {
        let x: Vec<_> = extras(2027, Region::UnitedStates).into_iter().map(|(d, n)| (d.format("%Y-%m-%d").to_string(), n)).collect();
        assert!(has(&x, "2027-03-14", "Daylight saving begins"));
        assert!(has(&x, "2027-11-07", "Daylight saving ends"));
        assert!(has(&x, "2027-05-09", "Mother's Day")); // second Sunday of May, not Mothering Sunday
        assert!(has(&x, "2027-06-20", "Father's Day"));
        assert!(has(&x, "2027-03-28", "Easter Sunday"));
        assert!(has(&x, "2027-03-17", "St. Patrick's Day"));
        assert!(!x.iter().any(|(_, n)| n == "Pancake Day" || n == "Bonfire Night" || n.starts_with("Clocks")));
    }

    #[test]
    fn region_defaults_to_us() {
        assert_eq!(Region::parse(""), Region::UnitedStates);
        assert_eq!(Region::parse("us"), Region::UnitedStates);
        assert_eq!(Region::parse("scotland"), Region::Scotland);
        assert_eq!(Region::parse("england-wales"), Region::EnglandWales);
        assert_eq!(Region::UnitedStates.as_str(), "us");
    }

    #[test]
    fn ordering_in_a_day() {
        let dates = vec![kd("Sam", Kind::Birthday, 12, 25, Some(2000))];
        let ev = year_events(2027, &dates, true, Region::EnglandWales, true);
        let day = &ev[&(12, 25)];
        assert_eq!(day[0].kind, Kind::Birthday);
        assert_eq!(day[1].kind, Kind::Holiday);
    }
}
