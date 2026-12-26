//! How much of each AI plan is used: the accounts, the limits their tools
//! report, and every text the button, the panel, the phone and the
//! notification show. Nothing here starts a program or uses the network
//! (`rift-terminal/src/ai_limits/` does), and every function that depends on
//! the time takes it.
//!
//! Files, in `<data dir>/ai-limits/` (0700, the files 0600): `accounts.json`,
//! `reading-<id>.json` (the last answer), `told.json` (the notices already
//! given) and `homes/<id>/` (the folder of a sign-in Rift added).

use crate::sys::{LocalTime, UnixMode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const MAX_ACCOUNTS: usize = 100;
/// Limits kept of one answer.
pub const MAX_WINDOWS: usize = 20;
/// Bytes read of one answer.
pub const MAX_ANSWER: usize = 64 * 1024;
/// Largest accounts file read.
const MAX_FILE: usize = 1024 * 1024;
/// Characters kept of a name or an address.
const MAX_NAME: usize = 200;
/// From this percentage on a limit is nearly used up.
pub const NEAR: u32 = 90;
/// A limit used less than this says nothing about the pace.
const PACE_FROM: f64 = 5.0;
/// Two reset times this close (seconds) are the same reset: some tools count
/// it anew for each answer.
const SAME_RESET: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Claude,
    ChatGpt,
    OpenCode,
    Antigravity,
}

impl Provider {
    pub const ALL: [Provider; 4] = [
        Provider::Claude,
        Provider::ChatGpt,
        Provider::OpenCode,
        Provider::Antigravity,
    ];

    /// The plan's name.
    pub fn name(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::ChatGpt => "ChatGPT",
            Provider::OpenCode => "OpenCode",
            Provider::Antigravity => "Antigravity",
        }
    }

    /// The tool that signs in and answers.
    pub fn tool(self) -> &'static str {
        match self {
            Provider::Claude => "Claude Code",
            Provider::ChatGpt => "Codex",
            Provider::OpenCode => "OpenCode",
            Provider::Antigravity => "Antigravity",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::ChatGpt => "chatgpt",
            Provider::OpenCode => "opencode",
            Provider::Antigravity => "antigravity",
        }
    }

    /// Whose account an id of [`Accounts::new_id`] names.
    pub fn of_id(id: &str) -> Option<Provider> {
        let (provider, _) = id.split_once('-')?;
        Provider::ALL.into_iter().find(|p| p.id() == provider)
    }
}

/// One sign-in. Its `Debug` leaves the address out: it must not reach a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// Names its files: see [`valid_id`].
    pub id: String,
    pub provider: Provider,
    /// The email address, or what else tells it apart; empty for a tool that
    /// does not say.
    pub who: String,
    /// The folder of a sign-in Rift added; `None`: the tool's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<PathBuf>,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Account({})", self.id)
    }
}

impl Account {
    /// `Claude me@example.com`
    pub fn label(&self) -> String {
        format!("{} {}", self.provider.name(), self.who)
            .trim_end()
            .to_string()
    }
}

/// One limit of a plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// `5-hour`, `7-day`
    pub name: String,
    /// Its length; `None` when the tool does not say.
    pub minutes: Option<u32>,
    /// Percent used, 0–100.
    pub used: f64,
    /// Unix seconds.
    pub resets_at: Option<u64>,
}

impl Window {
    fn passed(&self, now: u64) -> bool {
        self.resets_at.is_some_and(|r| r <= now)
    }

    /// Percent used at `now`: nothing once its reset time passed.
    pub fn used_at(&self, now: u64) -> f64 {
        if self.passed(now) || !self.used.is_finite() {
            0.0
        } else {
            self.used.clamp(0.0, 100.0)
        }
    }

    /// The whole number every surface shows. Rounded down: 89.6 is not at 90
    /// yet, and 99.6 is not used up.
    pub fn percent(&self, now: u64) -> u32 {
        (self.used_at(now) + 1e-6) as u32
    }

    /// Nearly used up: what the orange dot, the orange bar and the notice go by.
    pub fn near(&self, now: u64) -> bool {
        self.percent(now) >= NEAR
    }

    /// The part of the window that is over (0–1): where the bar would be
    /// with even use. `None` just after its start, and without its length or
    /// its reset time.
    pub fn elapsed(&self, now: u64) -> Option<f64> {
        let left = self.resets_at?.checked_sub(now).filter(|l| *l > 0)? as f64;
        let all = f64::from(self.minutes?) * 60.0;
        let over = all - left;
        (over > 0.0 && over >= (all / 100.0).max(60.0)).then(|| over / all)
    }

    /// At this pace the limit is used up before it resets: when (unix
    /// seconds), and how many seconds too early.
    pub fn runs_out(&self, now: u64) -> Option<(u64, u64)> {
        let elapsed = self.elapsed(now)?;
        let used = self.used_at(now);
        if used < PACE_FROM || self.percent(now) >= 100 || used / elapsed <= 100.0 {
            return None;
        }
        let over = elapsed * f64::from(self.minutes?) * 60.0;
        let at = now + ((100.0 - used) / used * over) as u64;
        let early = self.resets_at?.saturating_sub(at);
        (early >= 60).then_some((at, early))
    }
}

/// Why an account shows no fresh limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// The sign-in expired, or the key is refused: only the user can help.
    SignIn,
    /// It did not answer; Rift asks again.
    NoAnswer,
    /// The tool is not installed (any more).
    Missing,
    /// The tool does not know the question.
    TooOld,
    /// The account has no plan with limits.
    NoPlan,
}

impl Problem {
    /// The sentence in the account's row.
    pub fn text(self, provider: Provider) -> String {
        let (name, tool) = (provider.name(), provider.tool());
        match (self, provider) {
            (Problem::SignIn, Provider::OpenCode) => "The API key is not accepted.".into(),
            (Problem::SignIn, _) => "The sign-in has expired.".into(),
            (Problem::NoAnswer, _) => format!("{name} did not answer. Rift tries again by itself."),
            (Problem::Missing, _) => format!("{tool} is not installed."),
            (Problem::TooOld, _) => format!("This version of {tool} is too old. Update it."),
            (Problem::NoPlan, _) => "This account has no plan with limits.".into(),
        }
    }
}

/// The last answer for one account.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reading {
    /// When its limits were read (unix seconds); 0: never.
    pub at: u64,
    pub windows: Vec<Window>,
    /// Why there is nothing newer. The limits of before can still be there.
    pub problem: Option<Problem>,
}

// ── what the tools answer ──

/// Text from a tool as one short line, without the characters that turn or
/// break the text around it.
fn clean(s: &str) -> String {
    let shown = |c: &char| {
        !c.is_control()
            && !matches!(
                c,
                '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            )
    };
    let line: String = s.chars().filter(shown).collect();
    line.trim().chars().take(MAX_NAME).collect()
}

fn json(text: &str) -> Option<Value> {
    if text.len() > MAX_ANSWER {
        return None;
    }
    serde_json::from_str(text).ok()
}

fn percent_of(v: &Value) -> Option<f64> {
    v.as_f64()
        .filter(|p| p.is_finite())
        .map(|p| p.clamp(0.0, 100.0))
}

/// The end of the year 9999: a later time is no time.
const LAST_TIME: u64 = 253_402_300_799;

/// A time as unix seconds (or milliseconds), or as RFC 3339 text.
fn time_of(v: &Value) -> Option<u64> {
    let at = match v {
        Value::String(s) => parse_time(s),
        v => match v.as_f64().filter(|t| *t > 0.0)? {
            t if t > 1e11 => Some((t / 1000.0) as u64),
            t => Some(t as u64),
        },
    };
    at.filter(|t| *t <= LAST_TIME)
}

/// `2027-01-01T13:46:03Z` (a fraction and an offset too) as unix seconds.
/// The same rules as `parse_rfc3339` of rift-remote, which cannot use this
/// crate.
pub fn parse_time(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    let marks = [(4, b'-'), (7, b'-'), (13, b':'), (16, b':')];
    if !s.is_ascii()
        || b.len() < 20
        || marks.iter().any(|(i, c)| b[*i] != *c)
        || !matches!(b[10], b'T' | b't' | b' ')
    {
        return None;
    }
    let num = |t: &str| -> Option<i64> {
        t.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| t.parse().ok())?
    };
    let (y, mo, d) = (num(&s[..4])?, num(&s[5..7])?, num(&s[8..10])?);
    let (h, mi, sec) = (num(&s[11..13])?, num(&s[14..16])?, num(&s[17..19])?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    let zone = s[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone {
        "Z" | "z" => 0,
        z if z.len() == 6 && z[3..].starts_with(':') => {
            let secs = num(&z[1..3])? * 3600 + num(&z[4..])? * 60;
            match &z[..1] {
                "+" => secs,
                "-" => -secs,
                _ => return None,
            }
        }
        _ => return None,
    };
    // days-from-civil (Howard Hinnant)
    let yy = y - i64::from(mo <= 2);
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * ((mo + 9) % 12) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + mi * 60 + sec - offset).ok()
}

/// `5-hour`, `7-day`
fn length_name(minutes: u32) -> String {
    match minutes {
        m if m > 0 && m % 1440 == 0 => format!("{}-day", m / 1440),
        m if m > 0 && m % 60 == 0 => format!("{}-hour", m / 60),
        m => format!("{m}-minute"),
    }
}

const HOURS_5: u32 = 300;
const DAYS_7: u32 = 7 * 1440;

/// Who is signed in, as a tool tells it.
#[derive(Clone, PartialEq, Eq)]
pub enum Who {
    Email(String),
    /// It works with an API key, which has no plan limits.
    ApiKey,
    Nobody,
}

impl std::fmt::Debug for Who {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Who::Email(_) => "Email",
            Who::ApiKey => "ApiKey",
            Who::Nobody => "Nobody",
        })
    }
}

fn email_of(v: Option<&Value>) -> Option<String> {
    let e = clean(v?.as_str()?);
    e.contains('@').then_some(e)
}

/// Claude Code's answers to its control requests `initialize` (who) and
/// `get_usage` (the limits). `None`: not such answers.
pub fn parse_claude(who: &str, usage: &str) -> Option<(Who, Result<Vec<Window>, Problem>)> {
    let answer = |text: &str| {
        let v = json(text)?.pointer_mut("/response/response")?.take();
        v.is_object().then_some(v)
    };
    let (who, usage) = (answer(who)?, answer(usage)?);
    let available = usage.get("rate_limits_available")?.as_bool()?;
    let plan = usage.get("subscription_type").is_some_and(|p| !p.is_null());
    // a sign-in that ended can still have its address
    let Some(email) = email_of(who.pointer("/account/email")).filter(|_| available || plan) else {
        return Some((Who::Nobody, Err(Problem::SignIn)));
    };
    let limits = match usage.get("rate_limits").filter(|l| l.is_object()) {
        _ if !available => Err(Problem::NoPlan),
        // it could not ask its service
        None => Err(Problem::NoAnswer),
        Some(l) => Some(claude_windows(l))
            .filter(|w| !w.is_empty())
            .ok_or(Problem::NoPlan),
    };
    Some((Who::Email(email), limits))
}

fn claude_windows(v: &Value) -> Vec<Window> {
    let window = |v: &Value, name: String, minutes, used: [&str; 2]| {
        let used = used.iter().find_map(|k| v.get(k).and_then(percent_of))?;
        Some(Window {
            name,
            minutes,
            used,
            resets_at: v.get("resets_at").and_then(time_of),
        })
    };
    let listed = |l: &Value| {
        let minutes = match l.get("group").or(l.get("kind")).and_then(Value::as_str) {
            Some("session") => Some(HOURS_5),
            Some("weekly" | "weekly_all" | "weekly_scoped") => Some(DAYS_7),
            _ => None,
        };
        let name = minutes.map_or_else(|| "Limit".into(), length_name);
        let model = l.pointer("/scope/model/display_name");
        let model = clean(model.and_then(Value::as_str).unwrap_or(""));
        let name = format!("{name} {model}").trim_end().to_string();
        window(l, name, minutes, ["percent_precise", "percent"])
    };
    let list = v.get("limits").and_then(Value::as_array);
    let list = list.into_iter().flatten().filter_map(listed);
    let list: Vec<Window> = list.take(MAX_WINDOWS).collect();
    if !list.is_empty() {
        return list;
    }
    let one = |(key, minutes)| {
        let used = ["utilization_precise", "utilization"];
        window(v.get(key)?, length_name(minutes), Some(minutes), used)
    };
    let known = [("five_hour", HOURS_5), ("seven_day", DAYS_7)];
    known.into_iter().filter_map(one).collect()
}

/// The `result` of a JSON-RPC answer, or the text itself.
fn result_of(text: &str) -> Option<Value> {
    let mut v = json(text)?;
    match v.get_mut("result") {
        Some(r) => Some(r.take()),
        None => Some(v),
    }
}

/// Codex' answer to `account/read`.
pub fn parse_codex_account(text: &str) -> Option<Who> {
    let v = result_of(text)?;
    let account = v.get("account")?;
    Some(match account.get("type").and_then(Value::as_str) {
        Some("chatgpt") => email_of(account.get("email")).map_or(Who::Nobody, Who::Email),
        Some(_) => Who::ApiKey,
        None => Who::Nobody,
    })
}

/// Codex' answer to `account/rateLimits/read`: the plan's own limits first,
/// then those of single models under their name.
pub fn parse_codex_limits(text: &str) -> Option<Vec<Window>> {
    let v = result_of(text)?;
    let main = v.get("rateLimits")?;
    let mut out = Vec::new();
    let mut add = |limit: &Value, of: &str| {
        for part in ["primary", "secondary"] {
            let Some(w) = limit.get(part) else { continue };
            let Some(used) = w.get("usedPercent").and_then(percent_of) else {
                continue;
            };
            let minutes = (w.get("windowDurationMins").and_then(Value::as_u64))
                .and_then(|m| u32::try_from(m).ok())
                .filter(|m| *m > 0);
            let name = minutes.map_or_else(|| "Limit".into(), length_name);
            out.push(Window {
                name: format!("{of} {name}").trim_start().to_string(),
                minutes,
                used,
                resets_at: w.get("resetsAt").and_then(time_of),
            });
        }
    };
    add(main, "");
    let main_id = main.get("limitId").and_then(Value::as_str);
    if let Some(all) = v.get("rateLimitsByLimitId").and_then(Value::as_object) {
        for (id, limit) in all {
            if Some(id.as_str()) != main_id {
                let name = limit.get("limitName").and_then(Value::as_str);
                add(limit, &clean(name.unwrap_or(id)));
            }
        }
    }
    out.truncate(MAX_WINDOWS);
    Some(out)
}

/// `agy usage --json`. With several groups of models each limit has its
/// group's name in front.
pub fn parse_antigravity(text: &str) -> Option<Vec<Window>> {
    let v = json(text)?;
    let groups = v.pointer("/command/data/groups")?.as_array()?;
    let mut out = Vec::new();
    for g in groups {
        let group = g.get("name").and_then(Value::as_str).unwrap_or("");
        let group = clean(group.strip_suffix(" Models").unwrap_or(group));
        let buckets = g.get("buckets").and_then(Value::as_array);
        for b in buckets.into_iter().flatten() {
            let left = b.get("remaining_fraction").and_then(Value::as_f64);
            let Some(left) = left.filter(|l| l.is_finite()) else {
                continue;
            };
            let span = b.get("window").and_then(Value::as_str).unwrap_or("Limit");
            let minutes = match span {
                "weekly" => Some(DAYS_7),
                "daily" => Some(1440),
                "5h" | "5-hour" | "five_hour" => Some(HOURS_5),
                _ => None,
            };
            let name = minutes.map_or_else(|| clean(span), length_name);
            out.push(Window {
                name: match groups.len() {
                    1 => name,
                    _ => format!("{group} {name}").trim_start().to_string(),
                },
                minutes,
                used: ((1.0 - left) * 100.0).clamp(0.0, 100.0),
                resets_at: b.get("reset_time").and_then(time_of),
            });
        }
    }
    out.truncate(MAX_WINDOWS);
    Some(out)
}

/// OpenCode's `GET /inference/go/v1/usage`.
pub fn parse_opencode(text: &str) -> Option<Vec<Window>> {
    let v = json(text)?;
    let meters = [
        ("rolling", Some(HOURS_5), length_name(HOURS_5)),
        ("weekly", Some(DAYS_7), length_name(DAYS_7)),
        // (a billing month has no fixed length)
        ("monthly", None, "Monthly".into()),
    ];
    let known = meters.iter().any(|(key, ..)| v.get(key).is_some());
    known.then(|| {
        let one = |(key, minutes, name): (&str, Option<u32>, String)| {
            let m = v.get(key)?;
            let full = m.get("status").and_then(Value::as_str) == Some("rate-limited");
            Some(Window {
                name,
                minutes,
                used: (m.get("percent").and_then(percent_of)).or(full.then_some(100.0))?,
                resets_at: m.get("resetsAt").and_then(time_of),
            })
        };
        meters.into_iter().filter_map(one).collect()
    })
}

// ── how it is shown ──

/// `percent` of `[ai_limits]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Percent {
    #[default]
    Used,
    Left,
}

/// `reset` of `[ai_limits]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reset {
    /// The date and the time.
    #[default]
    Date,
    /// The time left.
    Left,
}

/// `[ai_limits]` of config.toml.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Display {
    /// Percentages: what is used, or what is left.
    #[serde(deserialize_with = "lenient::percent")]
    pub percent: Percent,
    /// Reset times: the date and time, or the time left.
    #[serde(deserialize_with = "lenient::reset")]
    pub reset: Reset,
    /// Mark where even use would be, and say when a limit runs out early.
    #[serde(deserialize_with = "lenient::pacing")]
    pub pacing: bool,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            percent: Percent::Used,
            reset: Reset::Date,
            pacing: true,
        }
    }
}

/// A wrong value is that setting's default: it must not reject the file.
mod lenient {
    use super::{Display, Percent, Reset};
    use crate::config::lenient_or;
    use serde::Deserializer;

    pub(super) fn percent<'de, D: Deserializer<'de>>(d: D) -> Result<Percent, D::Error> {
        lenient_or(d, "ai_limits.percent", || Display::default().percent)
    }
    pub(super) fn reset<'de, D: Deserializer<'de>>(d: D) -> Result<Reset, D::Error> {
        lenient_or(d, "ai_limits.reset", || Display::default().reset)
    }
    pub(super) fn pacing<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
        lenient_or(d, "ai_limits.pacing", || Display::default().pacing)
    }
}

/// `6 d 3 h`, `1 h 39 min`, `4 min`
pub fn span_text(secs: u64) -> String {
    let m = secs / 60;
    match (m / 1440, m / 60 % 24) {
        (0, 0) => format!("{} min", m.max(1)),
        (0, h) => format!("{h} h {} min", m % 60),
        (d, h) => format!("{d} d {h} h"),
    }
}

/// `2 min ago`, `3 h ago`, `2 d ago`; empty when it was never read.
pub fn age_text(at: u64, now: u64) -> String {
    let m = now.saturating_sub(at) / 60;
    match m {
        _ if at == 0 => String::new(),
        0 => "just now".into(),
        m if m < 60 => format!("{m} min ago"),
        m if m < 1440 => format!("{} h ago", m / 60),
        m => format!("{} d ago", m / 1440),
    }
}

/// Writes the texts as the settings ask.
#[derive(Clone, Copy)]
pub struct Texts {
    pub display: Display,
    /// The local time of unix seconds ([`LocalTime::at_unix`]).
    pub local: fn(u64) -> LocalTime,
}

impl Texts {
    pub fn new(display: Display) -> Texts {
        Texts {
            display,
            local: LocalTime::at_unix,
        }
    }

    /// `62% used`, `38% left`
    pub fn percent(&self, w: &Window, now: u64) -> String {
        let used = w.percent(now);
        match self.display.percent {
            Percent::Used => format!("{used}% used"),
            Percent::Left => format!("{}% left", 100 - used),
        }
    }

    /// `11:20` today, `Dec 29, 09:00` on another day.
    fn clock(&self, at: u64, now: u64) -> (bool, String) {
        let (t, n) = ((self.local)(at), (self.local)(now));
        if (t.year, t.month, t.day) == (n.year, n.month, n.day) {
            return (true, t.time24());
        }
        (
            false,
            format!("{} {}, {}", t.month_short(), t.day, t.time24()),
        )
    }

    /// `resets 11:20`, `resets Dec 29, 09:00`, `resets in 1 h 39 min`; `has
    /// reset` once the time passed, empty when the tool gives none.
    pub fn reset(&self, w: &Window, now: u64) -> String {
        match (w.resets_at, self.display.reset) {
            (None, _) => String::new(),
            (Some(at), _) if at <= now => "has reset".into(),
            (Some(at), Reset::Date) => format!("resets {}", self.clock(at, now).1),
            (Some(at), Reset::Left) => format!("resets in {}", span_text(at - now)),
        }
    }

    /// Where the bar would be with even use (0–1), with pacing on.
    pub fn pace(&self, w: &Window, now: u64) -> Option<f64> {
        w.elapsed(now).filter(|_| self.display.pacing)
    }

    /// `Runs out at 10:50, 2 h 14 min early`, with pacing on.
    pub fn runs_out(&self, w: &Window, now: u64) -> Option<String> {
        let (at, early) = w.runs_out(now).filter(|_| self.display.pacing)?;
        let when = match (self.display.reset, self.clock(at, now)) {
            (Reset::Left, _) => format!("in {}", span_text(at.saturating_sub(now))),
            (Reset::Date, (true, time)) => format!("at {time}"),
            (Reset::Date, (false, day)) => day,
        };
        Some(format!("Runs out {when}, {} early", span_text(early)))
    }

    /// The button's hover text: the fullest limit (the first of equal ones),
    /// but a sign-in that expired before a limit that is not near its end.
    pub fn hover<'a>(
        &self,
        all: impl IntoIterator<Item = (&'a Account, &'a Reading)>,
        now: u64,
    ) -> String {
        let all: Vec<_> = all.into_iter().collect();
        let mut fullest: Option<(&Account, &Window)> = None;
        for (a, r) in &all {
            for w in &r.windows {
                if fullest.is_none_or(|(_, f)| w.used_at(now) > f.used_at(now)) {
                    fullest = Some((a, w));
                }
            }
        }
        let with = |p| all.iter().find(|(_, r)| r.problem == Some(p));
        let expired = with(Problem::SignIn);
        if let Some((a, w)) = fullest.filter(|(_, w)| expired.is_none() || w.near(now)) {
            let reset = match self.reset(w, now) {
                r if r.is_empty() => r,
                r => format!(", {r}"),
            };
            let percent = self.percent(w, now);
            return format!("{}: {} {percent}{reset}", a.label(), w.name);
        }
        if let Some((a, _)) = expired {
            return match a.provider {
                Provider::OpenCode => format!("{}: the API key is not accepted", a.label()),
                _ => format!("{}: sign-in has expired", a.label()),
            };
        }
        match all.first() {
            None => "No accounts yet".into(),
            Some(_) if with(Problem::NoAnswer).is_some() => "No answer yet".into(),
            Some(_) => "No limits yet".into(),
        }
    }
}

/// The orange dot: a limit from 90% on, or a sign-in that expired.
pub fn warns<'a>(all: impl IntoIterator<Item = &'a Reading>, now: u64) -> bool {
    all.into_iter()
        .any(|r| r.problem == Some(Problem::SignIn) || r.windows.iter().any(|w| w.near(now)))
}

// ── the notice at 90% ──

/// A notice to give. Its `Debug` leaves the address out.
#[derive(Clone, PartialEq, Eq)]
pub struct Notice {
    pub account: String,
    /// `Claude: 92% of the 5-hour limit used`
    pub title: String,
    /// `work@example.com · resets at 11:20`
    pub body: String,
}

impl std::fmt::Debug for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Notice({}: {})", self.account, self.title)
    }
}

/// The limits a notice was given for, by account and limit, each until it
/// resets (`None`: until it is below 90% again). Kept on disk, so a restart
/// does not say it twice.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Told(BTreeMap<String, BTreeMap<String, Option<u64>>>);

impl Told {
    fn load(dir: &Path) -> Told {
        read_file(&dir.join("told.json"))
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Change what is kept in `dir`, one Rift at a time: of two that find
    /// the same limit due, one alone is given the notice. `T::default()`
    /// (no notice) when the change cannot be kept, as it would come again
    /// with every look.
    pub fn change<T: Default>(
        dir: &Path,
        change: impl FnOnce(&mut Told) -> T,
    ) -> std::io::Result<T> {
        let _lock = lock(dir, "told.lock")?;
        let before = Told::load(dir);
        let mut told = before.clone();
        let out = change(&mut told);
        if told != before {
            write_private(&dir.join("told.json"), &serde_json::to_vec(&told)?)?;
        }
        Ok(out)
    }

    pub fn forget(&mut self, account: &str) {
        self.0.remove(account);
    }

    /// The notices due for `account` now; each counts as given.
    pub fn due(&mut self, account: &Account, r: &Reading, texts: Texts, now: u64) -> Vec<Notice> {
        let told = self.0.entry(account.id.clone()).or_default();
        // over: its reset passed, or it is below 90% again
        let near = |name: &String| r.windows.iter().any(|w| w.name == *name && w.near(now));
        told.retain(|name, until| match until {
            Some(t) => now < *t || near(name),
            None => near(name),
        });
        let mut out = Vec::new();
        for w in r.windows.iter().filter(|w| w.near(now)) {
            let known = match told.get(&w.name) {
                None => false,
                Some(None) => true,
                Some(Some(t)) => now < *t || w.resets_at.is_none_or(|r| r <= t + SAME_RESET),
            };
            if known {
                continue;
            }
            told.insert(w.name.clone(), w.resets_at);
            let reset = w.resets_at.map(|at| match texts.display.reset {
                Reset::Left => format!("resets in {}", span_text(at.saturating_sub(now))),
                Reset::Date => match texts.clock(at, now) {
                    (true, time) => format!("resets at {time}"),
                    (false, day) => format!("resets {day}"),
                },
            });
            let who = Some(account.who.clone()).filter(|w| !w.is_empty());
            out.push(Notice {
                account: account.id.clone(),
                title: format!(
                    "{}: {}% of the {} limit used",
                    account.provider.name(),
                    w.percent(now),
                    w.name.strip_suffix(" limit").unwrap_or(&w.name)
                ),
                body: (who.into_iter().chain(reset).collect::<Vec<_>>()).join(" · "),
            });
        }
        if told.is_empty() {
            self.0.remove(&account.id);
        }
        out
    }
}

// ── the files ──

/// `<data dir>/ai-limits`
pub fn dir() -> Option<PathBuf> {
    crate::shell_integration::data_dir().map(|d| d.join("ai-limits"))
}

/// `id` can name a file: lowercase letters, digits and `-`.
pub fn valid_id(id: &str) -> bool {
    let ok = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-';
    (1..=40).contains(&id.len()) && id.bytes().all(ok)
}

/// The folder of the sign-in Rift added as account `id`.
pub fn home_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join("homes").join(id)
}

/// `path` (0700), made when it is missing.
pub fn private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    crate::sys::set_mode(path, 0o700)
}

/// The bytes of `path`, unless it is too large.
fn read_file(path: &Path) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    let f = std::fs::File::open(path).ok()?;
    f.take(MAX_FILE as u64 + 1).read_to_end(&mut body).ok()?;
    (body.len() <= MAX_FILE).then_some(body)
}

/// Wait for the lock file `name` in `dir`: one Rift at a time holds it, until
/// the file is dropped.
fn lock(dir: &Path, name: &str) -> std::io::Result<std::fs::File> {
    private_dir(dir)?;
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .unix_mode(0o600)
        .open(dir.join(name))?;
    match file.lock() {
        // (a disk without locks: one Rift on it works as before)
        Err(e) if e.kind() != std::io::ErrorKind::Unsupported => Err(e),
        _ => Ok(file),
    }
}

/// Replace `path` at once, readable by the user only, and flush it: after a
/// power cut the list or a key must not be an empty file.
pub fn write_private(path: &Path, body: &[u8]) -> std::io::Result<()> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        private_dir(dir)?;
    }
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("tmp{}-{n}", std::process::id()));
    let done = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .unix_mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(body).and_then(|()| f.sync_all()))
        .and_then(|()| crate::sys::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

fn reading_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("reading-{id}.json"))
}

/// The last answer kept for account `id`; an empty one without a readable
/// file.
pub fn load_reading(dir: &Path, id: &str) -> Reading {
    if !valid_id(id) {
        return Reading::default();
    }
    let read = read_file(&reading_path(dir, id));
    let mut r: Reading = (read.and_then(|b| serde_json::from_slice(&b).ok())).unwrap_or_default();
    r.windows.truncate(MAX_WINDOWS);
    r
}

pub fn save_reading(dir: &Path, id: &str, r: &Reading) -> std::io::Result<()> {
    write_private(&reading_path(dir, id), &serde_json::to_vec(r)?)
}

pub fn remove_reading(dir: &Path, id: &str) {
    if valid_id(id) {
        let _ = std::fs::remove_file(reading_path(dir, id));
    }
}

/// The accounts, in the order the user gave them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Accounts {
    list: Vec<Account>,
    /// Entries this version cannot read (a newer one's): written back.
    others: Vec<Value>,
}

#[derive(Serialize, Deserialize)]
struct AccountsFile {
    version: u32,
    accounts: Vec<Value>,
}

impl Accounts {
    /// Hold the list: load, change and save it before the result is dropped,
    /// so that of two Rifts none writes over what the other just did.
    pub fn lock(dir: &Path) -> std::io::Result<std::fs::File> {
        lock(dir, "accounts.lock")
    }

    /// Whether there is a list on disk.
    pub fn kept(dir: &Path) -> bool {
        dir.join("accounts.json").exists()
    }

    /// Whether a damaged list waits beside for a repair by hand.
    pub fn damaged(dir: &Path) -> bool {
        dir.join("accounts.json.bad").exists()
    }

    /// The accounts of `accounts.json`, and whether the file was damaged:
    /// it is then moved to `accounts.json.bad`, never written over.
    pub fn load(dir: &Path) -> (Accounts, bool) {
        let path = dir.join("accounts.json");
        if !Accounts::kept(dir) {
            return (Accounts::default(), false);
        }
        let file = read_file(&path).and_then(|b| serde_json::from_slice::<AccountsFile>(&b).ok());
        let Some(file) = file else {
            let _ = crate::sys::rename(&path, dir.join("accounts.json.bad"));
            return (Accounts::default(), true);
        };
        let mut out = Accounts::default();
        for v in file.accounts {
            match Account::deserialize(&v) {
                Ok(a) if valid_id(&a.id) && out.list.len() < MAX_ACCOUNTS => {
                    if out.get(&a.id).is_none() {
                        out.list.push(a);
                    }
                }
                _ => out.others.push(v),
            }
        }
        (out, false)
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let mut accounts = Vec::new();
        for a in &self.list {
            accounts.push(serde_json::to_value(a)?);
        }
        accounts.extend(self.others.iter().cloned());
        let file = AccountsFile {
            version: 1,
            accounts,
        };
        write_private(
            &dir.join("accounts.json"),
            &serde_json::to_vec_pretty(&file)?,
        )
    }

    pub fn list(&self) -> &[Account] {
        &self.list
    }

    pub fn get(&self, id: &str) -> Option<&Account> {
        self.list.iter().find(|a| a.id == id)
    }

    /// Whether the file names `id`, also in an entry this version cannot read.
    pub fn names(&self, id: &str) -> bool {
        let other = |v: &Value| v.get("id").and_then(Value::as_str) == Some(id);
        self.get(id).is_some() || self.others.iter().any(other)
    }

    /// An id for a new account; `seed` is anything that changes (the time).
    pub fn new_id(&self, provider: Provider, seed: u64) -> String {
        let id = |n: u64| format!("{}-{n:x}", provider.id());
        (0..)
            .map(|i| id(seed.wrapping_add(i)))
            .find(|i| self.get(i).is_none())
            .unwrap_or_else(|| id(seed))
    }

    /// Why `who` cannot be an account of `provider`: it is one already
    /// (`but`: the one that signs in again), or the list is full.
    pub fn refuses(&self, provider: Provider, who: &str, but: Option<&str>) -> Option<String> {
        let same = |a: &&Account| {
            a.provider == provider
                && Some(a.id.as_str()) != but
                && a.who.to_lowercase() == who.to_lowercase()
        };
        if self.list.iter().find(same).is_some() {
            let name = if who.is_empty() { provider.name() } else { who };
            return Some(format!("{name} is already in the list."));
        }
        (but.is_none() && self.list.len() >= MAX_ACCOUNTS)
            .then(|| format!("The list is full: it holds {MAX_ACCOUNTS} accounts."))
    }

    /// Add `account` at the end, or say why not.
    pub fn add(&mut self, account: Account) -> Result<(), String> {
        match self.refuses(account.provider, &account.who, None) {
            Some(why) => Err(why),
            None => {
                self.list.push(account);
                Ok(())
            }
        }
    }

    /// The address a tool now gives for account `id`; true when it changed.
    pub fn set_who(&mut self, id: &str, who: &str) -> bool {
        match self.list.iter_mut().find(|a| a.id == id) {
            Some(a) if a.who != who => {
                a.who = who.to_string();
                true
            }
            _ => false,
        }
    }

    pub fn remove(&mut self, id: &str) -> Option<Account> {
        let i = self.list.iter().position(|a| a.id == id)?;
        Some(self.list.remove(i))
    }

    /// Move account `id` to place `to` (the last one when there are fewer).
    pub fn move_to(&mut self, id: &str, to: usize) {
        if let Some(a) = self.remove(id) {
            self.list.insert(to.min(self.list.len()), a);
        }
    }
}

#[cfg(test)]
mod tests;
