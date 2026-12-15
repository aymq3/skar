//! Reads ICS calendars from files and web addresses into a day-by-day list of events.

use crate::state::AppStateHandle;
use chrono::{
    DateTime, Datelike, Days, Duration as Span, Local, NaiveDate, NaiveDateTime, NaiveTime,
    TimeZone, Utc,
};
use chrono_tz::Tz;
use icalendar::parser::{read_components, unfold, Component, Property};
use rrule::{RRule, RRuleSet, Unvalidated};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const REFRESH_EVERY: Duration = Duration::from_secs(15 * 60);
const MAX_BYTES: u64 = 16 * 1024 * 1024;
/// Enough for a daily event across the whole window; stops runaway rules.
const MAX_REPEATS: u16 = 1500;

/// All times are local wall-clock times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarEvent {
    pub title: String,
    pub location: String,
    pub start: NaiveDateTime,
    /// Exclusive. Equal to `start` for events without a length.
    pub end: NaiveDateTime,
    pub all_day: bool,
}

impl CalendarEvent {
    fn last_day(&self) -> NaiveDate {
        let last = if self.end > self.start {
            self.end - Span::seconds(1)
        } else {
            self.start
        };
        last.date()
    }
}

#[derive(Debug, Clone, Default)]
pub struct CalendarState {
    /// Events on each day, all-day ones first. Longer events appear on every day they cover.
    pub days: BTreeMap<NaiveDate, Vec<Arc<CalendarEvent>>>,
    /// Calendars that couldn't be read, by address.
    pub errors: HashMap<String, &'static str>,
}

impl CalendarState {
    pub fn on(&self, day: NaiveDate) -> &[Arc<CalendarEvent>] {
        self.days.get(&day).map_or(&[], Vec::as_slice)
    }

    /// Events that haven't ended yet, soonest first, each listed once.
    pub fn upcoming(&self, now: NaiveDateTime, limit: usize) -> Vec<(NaiveDate, Arc<CalendarEvent>)> {
        let today = now.date();
        self.days
            .range(today..)
            .flat_map(|(day, events)| events.iter().map(move |event| (*day, event)))
            .filter(|(day, event)| {
                event.end.max(event.start) >= now && event.start.date().max(today) == *day
            })
            .take(limit)
            .map(|(day, event)| (day, event.clone()))
            .collect()
    }
}

static REFRESH: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
static LAST_READ: Mutex<Option<Instant>> = Mutex::new(None);

/// Reads every calendar again now, after the list of calendars changed.
pub fn refresh_now() {
    if let Ok(mut wanted) = REFRESH.0.lock() {
        *wanted = true;
        REFRESH.1.notify_all();
    }
}

/// Reads the calendars again when they are about to be looked at, at most once a minute.
pub fn refresh_if_stale() {
    let fresh = LAST_READ
        .lock()
        .is_ok_and(|at| at.is_some_and(|at| at.elapsed() < Duration::from_secs(60)));
    if !fresh {
        refresh_now();
    }
}

pub fn spawn_calendar_service(state: AppStateHandle) {
    thread::Builder::new()
        .name("calendar".into())
        .spawn(move || {
            // A calendar that can't be reached keeps the events it had.
            let mut known: HashMap<String, Vec<CalendarEvent>> = HashMap::new();
            loop {
                let Ok(sources) = state.lock().map(|st| st.config.widgets.calendars.clone()) else {
                    return;
                };
                let today = Local::now().date_naive();
                let from = today - Days::new(400);
                let to = today + Days::new(800);
                let mut errors = HashMap::new();
                known.retain(|source, _| sources.contains(source));
                for source in &sources {
                    match read_source(source)
                        .and_then(|text| events_in(&text, &Local, from, to).ok_or("Not an ICS calendar"))
                    {
                        Ok(events) => {
                            known.insert(source.clone(), events);
                        }
                        Err(error) => {
                            errors.insert(source.clone(), error);
                        }
                    }
                }
                let days = by_day(known.values().flatten().cloned(), from, to);
                if let Ok(mut at) = LAST_READ.lock() {
                    *at = Some(Instant::now());
                }
                if let Ok(mut st) = state.lock() {
                    st.calendar = CalendarState { days, errors };
                }
                super::wake_ui();

                let Ok(wanted) = REFRESH.0.lock() else {
                    return;
                };
                let waited = if sources.is_empty() {
                    REFRESH.1.wait_while(wanted, |wanted| !*wanted).ok()
                } else {
                    REFRESH
                        .1
                        .wait_timeout_while(wanted, REFRESH_EVERY, |wanted| !*wanted)
                        .ok()
                        .map(|(wanted, _)| wanted)
                };
                let Some(mut wanted) = waited else {
                    return;
                };
                *wanted = false;
            }
        })
        .ok();
}

fn read_source(source: &str) -> Result<String, &'static str> {
    let source = source.trim();
    let mut bytes = Vec::new();
    if let Some(url) = web_address(source) {
        super::https_agent(20)
            .get(&url)
            .call()
            .map_err(|error| {
                crate::services::log::error(format!(
                    "calendar: network request failed: {:?}",
                    error.kind()
                ));
                match error {
                    ureq::Error::Status(..) => "The calendar's address was refused",
                    ureq::Error::Transport(_) => "Couldn't reach this calendar",
                }
            })?
            .into_reader()
            .take(MAX_BYTES)
            .read_to_end(&mut bytes)
            .map_err(|_| "Couldn't reach this calendar")?;
    } else {
        let path = source.strip_prefix("file://").unwrap_or(source);
        let path = match path.strip_prefix("~/") {
            Some(rest) => dirs::home_dir().unwrap_or_default().join(rest),
            None => PathBuf::from(path),
        };
        std::fs::File::open(path)
            .and_then(|file| file.take(MAX_BYTES).read_to_end(&mut bytes))
            .map_err(|_| "Couldn't read this file")?;
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The address to download, or `None` when `source` is a file on this computer.
pub fn web_address(source: &str) -> Option<String> {
    let (scheme, rest) = source.trim().split_once("://")?;
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => Some(source.trim().to_owned()),
        "webcal" | "webcals" => Some(format!("https://{rest}")),
        _ => None,
    }
}

fn by_day(
    events: impl Iterator<Item = CalendarEvent>,
    from: NaiveDate,
    to: NaiveDate,
) -> BTreeMap<NaiveDate, Vec<Arc<CalendarEvent>>> {
    let mut days: BTreeMap<NaiveDate, Vec<Arc<CalendarEvent>>> = BTreeMap::new();
    for event in events {
        let event = Arc::new(event);
        let last = event.last_day().min(to);
        for day in event.start.date().max(from).iter_days().take_while(|d| *d <= last) {
            days.entry(day).or_default().push(event.clone());
        }
    }
    for events in days.values_mut() {
        events.sort_by(|a, b| {
            (!a.all_day, a.start, &a.title).cmp(&(!b.all_day, b.start, &b.title))
        });
        // The same event can be in two calendars.
        events.dedup();
    }
    days
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Zone {
    /// No zone given: the same clock time everywhere.
    Floating,
    Named(Tz),
}

/// A start, end or exception time as written in the calendar.
#[derive(Debug, Clone, Copy, PartialEq)]
struct When {
    at: NaiveDateTime,
    zone: Zone,
    all_day: bool,
}

impl When {
    fn read(value: &str, tzid: Option<&str>) -> Option<Self> {
        let value = value.trim();
        if let Ok(day) = NaiveDate::parse_from_str(value, "%Y%m%d") {
            return Some(Self {
                at: day.and_time(NaiveTime::MIN),
                zone: Zone::Floating,
                all_day: true,
            });
        }
        let (clock, zone) = match value.strip_suffix(['Z', 'z']) {
            Some(clock) => (clock, Zone::Named(Tz::UTC)),
            None => (value, tzid.map_or(Zone::Floating, zone_named)),
        };
        let at = NaiveDateTime::parse_from_str(clock, "%Y%m%dT%H%M%S").ok()?;
        Some(Self {
            at,
            zone,
            all_day: false,
        })
    }

    fn from_property(property: &Property) -> Option<Self> {
        Self::read(property.val.as_str(), tzid(property))
    }

    fn utc(self) -> Option<DateTime<Utc>> {
        match self.zone {
            Zone::Floating => None,
            Zone::Named(tz) => Some(resolve(&tz, self.at)),
        }
    }

    /// The clock time in `zone`.
    fn clock_in(self, zone: Zone) -> NaiveDateTime {
        match (self.utc(), zone) {
            (Some(utc), Zone::Named(tz)) => utc.with_timezone(&tz).naive_local(),
            _ => self.at,
        }
    }

    fn local<L: TimeZone>(self, local: &L) -> NaiveDateTime {
        self.utc()
            .map_or(self.at, |utc| utc.with_timezone(local).naive_local())
    }
}

/// Clock times skipped when clocks go forward move to the hour after.
fn resolve(tz: &Tz, at: NaiveDateTime) -> DateTime<Utc> {
    tz.from_local_datetime(&at)
        .earliest()
        .or_else(|| tz.from_local_datetime(&(at + Span::hours(1))).earliest())
        .map_or_else(|| at.and_utc(), |at| at.with_timezone(&Utc))
}

fn tzid<'a>(property: &'a Property) -> Option<&'a str> {
    property
        .params
        .iter()
        .find(|p| p.key.as_str().eq_ignore_ascii_case("TZID"))
        .and_then(|p| p.val.as_ref())
        .map(|v| v.as_str().trim_matches('"'))
}

fn zone_named(id: &str) -> Zone {
    if let Ok(tz) = id.parse() {
        return Zone::Named(tz);
    }
    // Some apps write "/vendor.example/Europe/London".
    let tail = id
        .match_indices('/')
        .find_map(|(at, _)| id[at + 1..].parse().ok());
    if let Some(tz) = tail {
        return Zone::Named(tz);
    }
    // Outlook and Exchange use Windows names.
    WINDOWS_ZONES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(id))
        .map_or(Zone::Floating, |(_, tz)| Zone::Named(*tz))
}

const WINDOWS_ZONES: &[(&str, Tz)] = &[
    ("UTC", Tz::UTC),
    ("GMT Standard Time", Tz::Europe__London),
    ("Greenwich Standard Time", Tz::Atlantic__Reykjavik),
    ("W. Europe Standard Time", Tz::Europe__Berlin),
    ("Romance Standard Time", Tz::Europe__Paris),
    ("Central Europe Standard Time", Tz::Europe__Budapest),
    ("Central European Standard Time", Tz::Europe__Warsaw),
    ("E. Europe Standard Time", Tz::Europe__Chisinau),
    ("FLE Standard Time", Tz::Europe__Kyiv),
    ("GTB Standard Time", Tz::Europe__Bucharest),
    ("Turkey Standard Time", Tz::Europe__Istanbul),
    ("Russian Standard Time", Tz::Europe__Moscow),
    ("Israel Standard Time", Tz::Asia__Jerusalem),
    ("Egypt Standard Time", Tz::Africa__Cairo),
    ("South Africa Standard Time", Tz::Africa__Johannesburg),
    ("W. Central Africa Standard Time", Tz::Africa__Lagos),
    ("E. Africa Standard Time", Tz::Africa__Nairobi),
    ("Arab Standard Time", Tz::Asia__Riyadh),
    ("Arabian Standard Time", Tz::Asia__Dubai),
    ("Iran Standard Time", Tz::Asia__Tehran),
    ("Pakistan Standard Time", Tz::Asia__Karachi),
    ("India Standard Time", Tz::Asia__Kolkata),
    ("Sri Lanka Standard Time", Tz::Asia__Colombo),
    ("Nepal Standard Time", Tz::Asia__Kathmandu),
    ("Bangladesh Standard Time", Tz::Asia__Dhaka),
    ("SE Asia Standard Time", Tz::Asia__Bangkok),
    ("China Standard Time", Tz::Asia__Shanghai),
    ("Singapore Standard Time", Tz::Asia__Singapore),
    ("Taipei Standard Time", Tz::Asia__Taipei),
    ("Tokyo Standard Time", Tz::Asia__Tokyo),
    ("Korea Standard Time", Tz::Asia__Seoul),
    ("W. Australia Standard Time", Tz::Australia__Perth),
    ("Cen. Australia Standard Time", Tz::Australia__Adelaide),
    ("E. Australia Standard Time", Tz::Australia__Brisbane),
    ("AUS Eastern Standard Time", Tz::Australia__Sydney),
    ("New Zealand Standard Time", Tz::Pacific__Auckland),
    ("Hawaiian Standard Time", Tz::Pacific__Honolulu),
    ("Alaskan Standard Time", Tz::America__Anchorage),
    ("Pacific Standard Time", Tz::America__Los_Angeles),
    ("US Mountain Standard Time", Tz::America__Phoenix),
    ("Mountain Standard Time", Tz::America__Denver),
    ("Central Standard Time", Tz::America__Chicago),
    ("Central Standard Time (Mexico)", Tz::America__Mexico_City),
    ("Eastern Standard Time", Tz::America__New_York),
    ("Atlantic Standard Time", Tz::America__Halifax),
    ("Newfoundland Standard Time", Tz::America__St_Johns),
    ("SA Pacific Standard Time", Tz::America__Bogota),
    ("E. South America Standard Time", Tz::America__Sao_Paulo),
    ("Argentina Standard Time", Tz::America__Buenos_Aires),
];

/// Every event between two days, with repeating ones written out. `None` if it isn't a calendar.
fn events_in<L: TimeZone>(
    text: &str,
    local: &L,
    from: NaiveDate,
    to: NaiveDate,
) -> Option<Vec<CalendarEvent>> {
    if !text.contains("BEGIN:VCALENDAR") {
        return None;
    }
    let text = unfold(text);
    // Read events one at a time, so a broken one doesn't hide the rest.
    let events: Vec<Component> = text
        .split("BEGIN:VEVENT")
        .skip(1)
        .filter_map(|rest| {
            let end = rest.find("END:VEVENT")? + "END:VEVENT".len();
            // `rest` is a slice of `text`, so the event including its first line is too.
            let start = rest.as_ptr() as usize - text.as_ptr() as usize;
            read_components(&text[start - "BEGIN:VEVENT".len()..start + end])
                .ok()?
                .pop()
        })
        .collect();

    // Occurrences that were moved or cancelled are separate events with the same UID.
    let mut replaced: HashMap<&str, Vec<When>> = HashMap::new();
    for event in &events {
        if let (Some(uid), Some(id)) = (event.find_prop("UID"), event.find_prop("RECURRENCE-ID")) {
            if let Some(when) = When::from_property(id) {
                replaced.entry(uid.val.as_str()).or_default().push(when);
            }
        }
    }

    let mut out = Vec::new();
    for event in &events {
        let text_of = |name: &str| {
            event
                .find_prop(name)
                .map(|p| unescape(p.val.as_str()))
                .unwrap_or_default()
        };
        if text_of("STATUS").eq_ignore_ascii_case("CANCELLED") {
            continue;
        }
        let Some(start) = event.find_prop("DTSTART").and_then(When::from_property) else {
            continue;
        };
        let length = length_of(event, start);
        let title = Some(text_of("SUMMARY"))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| "Untitled event".into());
        let location = text_of("LOCATION");

        let starts = if event.find_prop("RECURRENCE-ID").is_some() {
            vec![start.at]
        } else {
            let skip = event
                .find_prop("UID")
                .and_then(|uid| replaced.get(uid.val.as_str()))
                .map_or(&[][..], Vec::as_slice);
            occurrences(event, start, length, skip, from, to)
        };
        for at in starts {
            let begins = When { at, ..start }.local(local);
            // Days keep their length in days; other events keep their length in time.
            let ends = begins + length;
            if begins.date() <= to && ends.date() >= from {
                out.push(CalendarEvent {
                    title: title.clone(),
                    location: location.clone(),
                    start: begins,
                    end: ends,
                    all_day: start.all_day,
                });
            }
        }
    }
    Some(out)
}

fn length_of(event: &Component, start: When) -> Span {
    let end = event.find_prop("DTEND").and_then(When::from_property);
    let length = match end {
        Some(end) => match (start.utc(), end.utc()) {
            (Some(start), Some(end)) => end - start,
            _ => end.at - start.at,
        },
        None => event
            .find_prop("DURATION")
            .and_then(|p| read_duration(p.val.as_str()))
            .unwrap_or_default(),
    };
    let shortest = if start.all_day { Span::days(1) } else { Span::zero() };
    length.max(shortest)
}

/// Reads `P1DT2H30M` or `P2W`.
fn read_duration(text: &str) -> Option<Span> {
    let text = text.trim().trim_start_matches('+').strip_prefix('P')?;
    let mut total = Span::zero();
    let mut digits = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if c == 'T' {
            continue;
        }
        let n: i64 = std::mem::take(&mut digits).parse().ok()?;
        let seconds = match c {
            'W' => 7 * 86_400,
            'D' => 86_400,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        total = total.checked_add(&Span::try_seconds(n.checked_mul(seconds)?)?)?;
    }
    Some(total)
}

/// Start times in the event's own zone, so a 9:00 meeting stays at 9:00 when the clocks change.
fn occurrences(
    event: &Component,
    start: When,
    length: Span,
    replaced: &[When],
    from: NaiveDate,
    to: NaiveDate,
) -> Vec<NaiveDateTime> {
    let listed = |name: &str| -> Vec<When> {
        event
            .properties
            .iter()
            .filter(|p| p.name.as_str() == name)
            .flat_map(|p| {
                let zone = tzid(p);
                // Some RDATEs are periods written "start/end".
                p.val
                    .as_str()
                    .split(',')
                    .filter_map(move |v| When::read(v.split('/').next()?, zone))
            })
            .collect()
    };
    let mut starts = vec![start.at];
    if let Some(rule) = event.find_prop("RRULE") {
        // A rule Skar can't read still shows the first occurrence.
        if let Some(repeats) = repeat(rule.val.as_str(), start, length, from, to) {
            starts = repeats;
        }
    }
    starts.extend(listed("RDATE").into_iter().map(|w| w.clock_in(start.zone)));

    let mut skip_days = HashSet::new();
    let mut skip = HashSet::new();
    for when in listed("EXDATE").iter().chain(replaced) {
        if when.all_day {
            skip_days.insert(when.at.date());
        } else {
            skip.insert(when.clock_in(start.zone));
        }
    }
    starts.retain(|at| !skip.contains(at) && !skip_days.contains(&at.date()));
    starts.sort_unstable();
    starts.dedup();
    starts
}

/// Writes out a repeat rule. The rule runs on clock times labelled as UTC; zones come later.
fn repeat(
    rule: &str,
    start: When,
    length: Span,
    from: NaiveDate,
    to: NaiveDate,
) -> Option<Vec<NaiveDateTime>> {
    let mut until = None;
    let parts: Vec<&str> = rule
        .split(';')
        .filter(|part| match part.trim().split_once('=') {
            Some((key, value)) if key.eq_ignore_ascii_case("UNTIL") => {
                until = When::read(value, None).map(|when| {
                    if when.all_day {
                        when.at + Span::seconds(86_399)
                    } else {
                        when.clock_in(start.zone)
                    }
                });
                false
            }
            _ => !part.trim().is_empty(),
        })
        .collect();
    let mut rule: RRule<Unvalidated> = parts.join(";").parse().ok()?;
    let utc = |at: NaiveDateTime| rrule::Tz::UTC.from_utc_datetime(&at);
    if let Some(until) = until {
        if until < start.at {
            return Some(vec![start.at]);
        }
        rule = rule.until(utc(until));
    }
    let begins = utc(start.at);
    let set: RRuleSet = rule.build(begins).ok()?;
    // A day of slack on both sides covers any zone difference.
    let after = from.and_time(NaiveTime::MIN) - length - Span::days(1);
    let before = to.and_time(NaiveTime::MIN) + Span::days(2);
    let dates = set.after(utc(after)).before(utc(before)).all(MAX_REPEATS).dates;
    Some(dates.into_iter().map(|at| at.naive_utc()).collect())
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(other) => out.push(other),
                None => {}
            },
            '\r' | '\n' => out.push(' '),
            _ => out.push(c),
        }
    }
    out.trim().to_owned()
}

/// The first day shown for a month: the Monday or Sunday on or before the 1st.
pub fn first_shown_day(month: NaiveDate, week_starts_sunday: bool) -> NaiveDate {
    let first = month.with_day(1).unwrap_or(month);
    let back = if week_starts_sunday {
        first.weekday().num_days_from_sunday()
    } else {
        first.weekday().num_days_from_monday()
    };
    first - Days::new(u64::from(back))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    /// Events from the given VEVENT lines as "start|end|title", seen from `local`.
    fn read(local: Tz, events: &[&str]) -> Vec<String> {
        let body: String = events
            .iter()
            .map(|e| format!("BEGIN:VEVENT\r\n{}\r\nEND:VEVENT\r\n", e.replace('\n', "\r\n")))
            .collect();
        let text = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{body}END:VCALENDAR\r\n");
        let mut out: Vec<String> = events_in(&text, &local, day("2026-01-01"), day("2026-12-31"))
            .unwrap()
            .iter()
            .map(|e| {
                let f = if e.all_day { "%m-%d" } else { "%m-%d %H:%M" };
                format!("{}|{}|{}", e.start.format(f), e.end.format(f), e.title)
            })
            .collect();
        out.sort();
        out
    }

    #[test]
    fn reads_times_days_and_text() {
        assert_eq!(
            read(
                Tz::Europe__Berlin,
                &[
                    "UID:1\nSUMMARY:Lunch\\, with\n  Sam\nDTSTART:20260610T100000Z\nDTEND:20260610T110000Z",
                    "UID:2\nSUMMARY:Trip\nDTSTART;VALUE=DATE:20260701\nDTEND;VALUE=DATE:20260704",
                    "UID:3\nDTSTART;TZID=America/New_York:20260110T090000\nDURATION:PT1H30M",
                    "UID:4\nSUMMARY:Floating\nDTSTART:20260111T080000",
                ],
            ),
            [
                "01-10 15:00|01-10 16:30|Untitled event",
                "01-11 08:00|01-11 08:00|Floating",
                "06-10 12:00|06-10 13:00|Lunch, with Sam",
                "07-01|07-04|Trip",
            ]
        );
    }

    #[test]
    fn repeats_keep_their_clock_time_when_clocks_change() {
        // New York changes on 8 March 2026, Berlin on 29 March.
        assert_eq!(
            read(
                Tz::Europe__Berlin,
                &["UID:1\nSUMMARY:Call\nDTSTART;TZID=America/New_York:20260302T090000\nDTEND;TZID=America/New_York:20260302T093000\nRRULE:FREQ=WEEKLY;COUNT=5"],
            ),
            [
                "03-02 15:00|03-02 15:30|Call",
                "03-09 14:00|03-09 14:30|Call",
                "03-16 14:00|03-16 14:30|Call",
                "03-23 14:00|03-23 14:30|Call",
                "03-30 15:00|03-30 15:30|Call",
            ]
        );
    }

    #[test]
    fn exceptions_moves_and_cancellations_replace_occurrences() {
        let base = "UID:1\nSUMMARY:Standup\nDTSTART;TZID=GMT Standard Time:20260601T090000\nDTEND;TZID=GMT Standard Time:20260601T091500\nRRULE:FREQ=DAILY;UNTIL=20260605T080000Z\nEXDATE;TZID=GMT Standard Time:20260602T090000";
        assert_eq!(
            read(
                Tz::Europe__London,
                &[
                    base,
                    "UID:1\nSUMMARY:Standup (late)\nRECURRENCE-ID:20260603T080000Z\nDTSTART:20260603T140000Z\nDTEND:20260603T141500Z",
                    "UID:1\nSTATUS:CANCELLED\nRECURRENCE-ID:20260604T080000Z\nDTSTART:20260604T080000Z",
                ],
            ),
            [
                "06-01 09:00|06-01 09:15|Standup",
                "06-03 15:00|06-03 15:15|Standup (late)",
                "06-05 09:00|06-05 09:15|Standup",
            ]
        );
    }

    #[test]
    fn old_repeats_reach_this_year() {
        let got = read(
            Tz::UTC,
            &[
                "UID:1\nSUMMARY:Birthday\nDTSTART;VALUE=DATE:19900314\nRRULE:FREQ=YEARLY",
                "UID:2\nSUMMARY:Payday\nDTSTART;VALUE=DATE:20100129\nRRULE:FREQ=MONTHLY;BYDAY=-1FR;UNTIL=20260228",
                "UID:3\nSUMMARY:Water\nDTSTART:20050101T070000Z\nRRULE:FREQ=DAILY",
            ],
        );
        assert!(got.contains(&"03-14|03-15|Birthday".into()));
        let paydays: Vec<_> = got.iter().filter(|e| e.contains("Payday")).collect();
        assert_eq!(paydays, ["01-30|01-31|Payday", "02-27|02-28|Payday"]);
        assert_eq!(got.iter().filter(|e| e.contains("Water")).count(), 365);
    }

    #[test]
    fn bad_input_is_skipped_without_losing_the_rest() {
        assert_eq!(
            read(
                Tz::UTC,
                &[
                    "UID:1\nSUMMARY:No start",
                    "UID:2\nthis is not a property",
                    "UID:3\nSUMMARY:Odd rule\nDTSTART:20260102T100000Z\nRRULE:FREQ=SOMETIMES",
                    "UID:4\nSUMMARY:Fine\nDTSTART:20260103T100000Z",
                ],
            ),
            ["01-02 10:00|01-02 10:00|Odd rule", "01-03 10:00|01-03 10:00|Fine"]
        );
        let window = (day("2026-01-01"), day("2026-12-31"));
        assert!(events_in("<html>Sign in</html>", &Tz::UTC, window.0, window.1).is_none());
    }

    #[test]
    fn lists_each_day_and_what_comes_next() {
        let event = |title: &str, start: &str, end: &str, all_day| CalendarEvent {
            title: title.into(),
            location: String::new(),
            start: start.parse().unwrap(),
            end: end.parse().unwrap(),
            all_day,
        };
        let events = [
            event("Late", "2026-06-10T22:00:00", "2026-06-11T00:00:00", false),
            event("Trip", "2026-06-09T00:00:00", "2026-06-12T00:00:00", true),
            event("Early", "2026-06-10T07:00:00", "2026-06-10T08:00:00", false),
        ];
        let state = CalendarState {
            days: by_day(events.into_iter(), day("2026-01-01"), day("2026-12-31")),
            ..Default::default()
        };
        let titles = |d: &str| -> Vec<&str> {
            state.on(day(d)).iter().map(|e| e.title.as_str()).collect()
        };
        assert_eq!(titles("2026-06-10"), ["Trip", "Early", "Late"]);
        assert_eq!(titles("2026-06-11"), ["Trip"]);
        assert_eq!(titles("2026-06-12"), [""; 0]);
        let next: Vec<String> = state
            .upcoming("2026-06-10T12:00:00".parse().unwrap(), 5)
            .iter()
            .map(|(_, e)| e.title.clone())
            .collect();
        assert_eq!(next, ["Trip", "Late"]);
    }

    #[test]
    fn recognises_web_addresses_and_month_starts() {
        assert_eq!(web_address("webcal://a.b/c.ics").unwrap(), "https://a.b/c.ics");
        assert_eq!(web_address(" https://a.b/c ").unwrap(), "https://a.b/c");
        assert!(web_address("/home/me/c.ics").is_none());
        assert!(web_address("C:\\c.ics").is_none());
        assert_eq!(first_shown_day(day("2026-12-15"), false), day("2026-11-30"));
        assert_eq!(first_shown_day(day("2026-12-15"), true), day("2026-11-29"));
    }
}
