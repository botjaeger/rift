//! Finish alerts while the app is closed (`docs/remote-protocol.md` § Push).
//!
//! A device that wants them sends `push` with its Expo push token, an ntfy
//! topic URL, or both; the gateway keeps them in `devices.json`. For every
//! `done` it then decides (`alerts`) which devices get an alert: those that
//! asked about that pane (`notify`, one-shot, `Watches`) and those whose
//! `long_ms` the command reached (only a failed one, for `failures_only`). A
//! `Pusher` thread posts them with `curl` (as the updater fetches), at most
//! [`PUSH_RATE`] per device per minute: to the Expo push service (dropping a
//! token it reports as `DeviceNotRegistered`) and to each ntfy topic URL
//! (`ntfy_request`).
//!
//! An alert carries the host's name, the exit status, how long it ran, the
//! host key and pane (to open it on a tap) and, only when the device asked
//! for it, the command line; never output. An AI limit alert (`limit_alerts`)
//! carries the two lines the computer worded and the host key, and no pane.
//! Without `show_command` no alert has a command, an agent's answer or an
//! account's address, nor a tab's name that can be a command (`tab_names`): a
//! lock screen shows it to everyone.

use crate::registry::{self, Device};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where alerts go (the Expo push service).
pub const EXPO_PUSH_URL: &str = "https://exp.host/--/api/v2/push/send";
/// Longest push token accepted.
pub const MAX_TOKEN: usize = 200;
/// Panes one device may be waiting on (`notify`).
pub const MAX_WATCHES: usize = 32;
/// A `notify` nobody's command answered is forgotten after this long.
pub const WATCH_TTL: Duration = Duration::from_secs(24 * 3600);
/// Alerts per device per minute; more are dropped.
pub const PUSH_RATE: usize = 12;
/// Longest `long_ms` accepted (a day).
pub const MAX_LONG_MS: u64 = 24 * 3600 * 1000;
/// Alert batches waiting for the sender; more are dropped.
const QUEUE: usize = 64;
/// One post to the push service may take this long.
const POST_TIMEOUT_SECS: &str = "15";
/// Connecting to it may take this long (a dead host fails fast).
const CONNECT_TIMEOUT_SECS: &str = "5";
/// Longest ntfy topic URL accepted.
pub const MAX_NTFY_URL: usize = 200;
/// Longest ntfy topic name accepted.
pub const MAX_NTFY_TOPIC: usize = 64;
/// Longest ntfy message body sent: ntfy turns a longer one into an
/// attachment.
const MAX_NTFY_BODY: usize = 4096;

/// An ntfy topic URL as the app sends it: `https://<host>[:port]/<topic>`
/// with a topic of `[A-Za-z0-9_-]{1,64}`, at most [`MAX_NTFY_URL`] bytes,
/// and no user, query or fragment.
pub fn valid_ntfy(url: &str) -> bool {
    if url.len() > MAX_NTFY_URL {
        return false;
    }
    let Some((authority, topic)) = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
    else {
        return false;
    };
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    let host_ok = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        && !host.starts_with(['-', '.'])
        && !host.ends_with(['-', '.'])
        && !host.contains("..");
    let port_ok = port.is_none_or(|p| {
        !p.is_empty()
            && p.len() <= 5
            && p.bytes().all(|b| b.is_ascii_digit())
            && p.parse::<u32>().is_ok_and(|n| (1..=65535).contains(&n))
    });
    let topic_ok = !topic.is_empty()
        && topic.len() <= MAX_NTFY_TOPIC
        && topic
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    host_ok && port_ok && topic_ok && public_enough(host)
}

/// Whether the gateway may post to `host` (already a valid host name or
/// IPv4 address): never to `localhost` / `*.localhost`, nor to an IPv4
/// address that is loopback, unspecified (0/8), link-local, broadcast or
/// multicast. Private LAN and 100.64/10 (Tailscale) addresses are allowed:
/// a self-hosted ntfy lives there. A name that resolves to an internal
/// address is not caught (`docs/mobile-threat-model.md`).
fn public_enough(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") {
        return false;
    }
    // A numeric last label makes the whole host an IPv4 address to curl
    // (WHATWG / inet_aton: `127.1`, `2130706433`, `0x7f.1`): only a plain
    // dotted quad is accepted then.
    let last = lower.rsplit('.').next().unwrap_or("");
    let numeric = last.bytes().all(|b| b.is_ascii_digit()) || last.starts_with("0x");
    if !numeric {
        return true;
    }
    let Ok(ip) = lower.parse::<std::net::Ipv4Addr>() else {
        return false;
    };
    !(ip.is_loopback()
        || ip.octets()[0] == 0
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast())
}

/// An Expo push token as the app sends it: `ExponentPushToken[…]` (or the
/// newer `ExpoPushToken[…]`) with a URL-safe inside.
pub fn valid_token(token: &str) -> bool {
    if token.len() > MAX_TOKEN {
        return false;
    }
    let inner = token
        .strip_prefix("ExponentPushToken[")
        .or_else(|| token.strip_prefix("ExpoPushToken["))
        .and_then(|t| t.strip_suffix(']'));
    inner.is_some_and(|i| {
        !i.is_empty()
            && i.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

/// The panes each device asked about (`notify`): one alert each, for the
/// next command that finishes there.
#[derive(Default)]
pub(crate) struct Watches {
    by_device: HashMap<String, HashMap<u64, Instant>>,
}

impl Watches {
    /// Wait on `pane` for `device`; false when it already waits on
    /// [`MAX_WATCHES`] other panes.
    pub(crate) fn add(&mut self, device: &str, pane: u64, now: Instant) -> bool {
        let panes = self.by_device.entry(device.to_string()).or_default();
        panes.retain(|_, at| now.duration_since(*at) < WATCH_TTL);
        if panes.len() >= MAX_WATCHES && !panes.contains_key(&pane) {
            return false;
        }
        panes.insert(pane, now);
        true
    }

    /// Whether `device` waited on `pane` (and no longer does); also
    /// `notify` with `off`.
    pub(crate) fn take(&mut self, device: &str, pane: u64, now: Instant) -> bool {
        let Some(panes) = self.by_device.get_mut(device) else {
            return false;
        };
        let hit = panes
            .remove(&pane)
            .is_some_and(|at| now.duration_since(at) < WATCH_TTL);
        if panes.is_empty() {
            self.by_device.remove(device);
        }
        hit
    }

    pub(crate) fn forget(&mut self, device: &str) {
        self.by_device.remove(device);
    }
}

/// A finished command, as `done` reports it.
pub(crate) struct Finished<'a> {
    pub pane: u64,
    pub command: &'a str,
    pub exit: Option<i32>,
    pub duration_ms: u64,
    /// The pane's tab as the phone names it ([`tab_names`]); `None` when the
    /// pane is no longer in the topology.
    pub tab: Option<&'a TabNames>,
}

/// One alert for one device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Alert {
    pub device: String,
    /// The Expo push token to send it to, if any.
    pub token: Option<String>,
    /// The ntfy topic URL to send it to, if any.
    pub ntfy: Option<String>,
    /// "✓ 0 · make release"; "Command Failed" with the command hidden.
    pub title: String,
    /// "Finished in 113ms · Mac · api"; "api · Mac" with the command hidden.
    pub subtitle: String,
    /// "Exit code 101 after 8.4s", with the command hidden; else empty.
    pub body: String,
    /// The pane a tap opens; `None`: an AI limit, whose tap opens the limits.
    pub pane: Option<u64>,
    pub exit: Option<i32>,
    /// The device asked about this pane ("Notify me").
    pub asked: bool,
}

/// Longest command shown in a title (characters, `…` included).
const MAX_TITLE_COMMAND: usize = 40;

/// `ms` as "113ms", "8.4s", "12s", "2m 5s" or "1h 2m". The app words it the
/// same (`mobile-next/src/notifyText.ts`).
pub fn duration_text(ms: u64) -> String {
    if ms < 1000 {
        return format!("{ms}ms");
    }
    let tenths = ms / 100;
    if tenths < 100 {
        return format!("{}.{}s", tenths / 10, tenths % 10);
    }
    let secs = ms / 1000;
    match (secs / 3600, secs / 60 % 60, secs % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s}s"),
        (h, m, _) => format!("{h}h {m}m"),
    }
}

/// A tab's name as the phone shows it (`mobile-next/src/topology.ts`
/// `tabTitle`): the title without an agent's leading status marks (✳, ◐–◓,
/// braille spinners, bullets), on one line and cut as a command is; "Tab N"
/// when nothing is left. The marks are the app's `STATUS_MARK`
/// (`mobile-next/test/core-constants.test.ts` holds the two alike).
pub fn tab_name(title: &str, index: usize) -> String {
    let marks = |c: char| {
        c.is_whitespace()
            || matches!(c, '\u{2733}' | '\u{25d0}'..='\u{25d3}' | '\u{2800}'..='\u{28ff}' | '\u{2022}' | '\u{00b7}' | '\u{fe0e}' | '\u{fe0f}')
    };
    let name = title_command(title.trim_start_matches(marks));
    if name.is_empty() {
        format!("Tab {}", index + 1)
    } else {
        name
    }
}

/// A tab's two names in an alert: with "Show the command", and without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TabNames {
    shown: String,
    hidden: String,
}

impl TabNames {
    fn get(&self, show_command: bool) -> &str {
        if show_command {
            &self.shown
        } else {
            &self.hidden
        }
    }
}

/// `tab`'s names. A tab is named by its focused pane's folder; without a
/// known folder its name is the title the program set, which can be the
/// command line itself (a shell over ssh), so the hidden name is "Tab N" (the
/// app's `hiddenTabTitle`).
pub(crate) fn tab_names(tab: &crate::protocol::Tab) -> TabNames {
    let shown = tab_name(&tab.title, tab.index);
    let folder = tab
        .panes
        .iter()
        .any(|p| p.active && p.cwd.as_deref().is_some_and(|c| !c.is_empty()));
    let hidden = if folder {
        shown.clone()
    } else {
        tab_name("", tab.index)
    };
    TabNames { shown, hidden }
}

/// `command` on one line, cut to [`MAX_TITLE_COMMAND`] characters.
fn title_command(command: &str) -> String {
    let one: String = command.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= MAX_TITLE_COMMAND {
        return one;
    }
    let mut cut: String = one.chars().take(MAX_TITLE_COMMAND - 1).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

/// The words of an alert: its title, subtitle and body (often empty).
type Words = (String, String, String);

/// Where an alert that hides the command comes from: "api · Mac" (the app's
/// `hiddenPlace`).
fn place(host: &str, tab: Option<&str>) -> String {
    match tab {
        Some(tab) if !tab.is_empty() => format!("{tab} · {host}"),
        _ => host.to_string(),
    }
}

/// The alert's title, subtitle and body, the same words as the app's own
/// notifications (`mobile-next/src/notifyText.ts`): "✓ 0 · make release" /
/// "Finished in 2m 5s · Mac · api", "✕ 101 · …" / "Failed after 8.4s · Mac ·
/// api", "✓ · …" when the shell reported no status; the tab is left out when
/// unknown. Without `show_command`: "Command Failed" / "api · Mac" / "Exit
/// code 101 after 8.4s", or "Command Finished" / … / "Took 2m 5s". Never
/// output.
pub fn alert_text(
    host: &str,
    tab: Option<&str>,
    exit: Option<i32>,
    command: &str,
    show_command: bool,
    duration_ms: u64,
) -> Words {
    let took = duration_text(duration_ms);
    if !show_command {
        let (title, body) = match exit {
            None | Some(0) => ("Command Finished", format!("Took {took}")),
            Some(code) => ("Command Failed", format!("Exit code {code} after {took}")),
        };
        return (title.into(), place(host, tab), body);
    }
    let mark = match exit {
        None => "✓".to_string(),
        Some(0) => "✓ 0".to_string(),
        Some(code) => format!("✕ {code}"),
    };
    let mut what = title_command(command);
    if what.is_empty() {
        what = "A command".to_string();
    }
    let verb = match exit {
        None | Some(0) => format!("Finished in {took}"),
        Some(_) => format!("Failed after {took}"),
    };
    let subtitle = match tab {
        Some(tab) if !tab.is_empty() => format!("{verb} · {host} · {tab}"),
        _ => format!("{verb} · {host}"),
    };
    (format!("{mark} · {what}"), subtitle, String::new())
}

/// Which devices get an alert for `done`: those waiting on its pane (the
/// wait is used up) and those whose `long_ms` it reached (when it failed,
/// for `failures_only`).
pub(crate) fn alerts(
    done: &Finished,
    devices: &[Device],
    watches: &mut Watches,
    host: &str,
    now: Instant,
) -> Vec<Alert> {
    let mut out = Vec::new();
    for d in devices {
        let Some(reg) = d.alerts() else {
            continue;
        };
        let asked = watches.take(&d.id, done.pane, now);
        let failed = !matches!(done.exit, None | Some(0));
        let long =
            reg.long_ms.is_some_and(|ms| done.duration_ms >= ms) && (failed || !reg.failures_only);
        if !(asked || long) {
            continue;
        }
        let (title, subtitle, body) = alert_text(
            host,
            done.tab.map(|t| t.get(reg.show_command)),
            done.exit,
            done.command,
            reg.show_command,
            done.duration_ms,
        );
        out.push(Alert {
            device: d.id.clone(),
            token: reg.token.clone(),
            ntfy: reg.ntfy.clone(),
            title,
            subtitle,
            body,
            pane: Some(done.pane),
            exit: done.exit,
            asked,
        });
    }
    out
}

/// The alert of a coding agent's turn you asked to hear about
/// (`/rift-notify`), for every device that takes alerts: "Claude Code ·
/// done" / "Claude Code · failed", the subtitle its answer with "Show the
/// command", else the computer and tab. Asked for, so never dropped as
/// followed.
pub(crate) fn agent_alerts(
    a: &crate::AgentAlert,
    tab: Option<&TabNames>,
    devices: &[Device],
    host: &str,
) -> Vec<Alert> {
    let what = if a.failed { "failed" } else { "done" };
    let title = format!("{} · {what}", a.agent);
    devices
        .iter()
        .filter_map(|d| {
            let reg = d.alerts()?;
            let text = a.text.trim();
            let subtitle = if reg.show_command && !text.is_empty() {
                title_text(text)
            } else {
                place(host, tab.map(|t| t.get(reg.show_command)))
            };
            Some(Alert {
                device: d.id.clone(),
                token: reg.token.clone(),
                ntfy: reg.ntfy.clone(),
                title: title.clone(),
                subtitle,
                body: String::new(),
                pane: Some(a.pane),
                exit: a.failed.then_some(1),
                asked: true,
            })
        })
        .collect()
}

/// The alerts of an AI limit nearly reached, for every device that asked for
/// them (`push` with `ai_limits`), in the computer's words; without "Show the
/// command" the account stays out.
pub(crate) fn limit_alerts(a: &crate::AiLimitAlert, devices: &[Device]) -> Vec<Alert> {
    devices
        .iter()
        .filter_map(|d| {
            let reg = d.alerts().filter(|r| r.ai_limits)?;
            Some(Alert {
                device: d.id.clone(),
                token: reg.token,
                ntfy: reg.ntfy,
                title: a.title.clone(),
                subtitle: limit_text(&a.text, reg.show_command),
                body: String::new(),
                pane: None,
                exit: None,
                asked: true,
            })
        })
        .collect()
}

/// An AI limit's second line, "user@example.com · resets at 11:20"; with the
/// account hidden only the reset time stays: "Resets at 11:20", or nothing
/// (the app's `limitText`).
fn limit_text(text: &str, show_command: bool) -> String {
    if show_command {
        return text.to_string();
    }
    let last = text.rsplit(" · ").next().unwrap_or("");
    match last.get(..7) {
        Some(start) if start.eq_ignore_ascii_case("resets ") => format!("Resets {}", &last[7..]),
        _ => String::new(),
    }
}

/// Longest agent answer in a subtitle (characters, `…` included).
const MAX_AGENT_TEXT: usize = 120;

/// `text` on one line, cut to [`MAX_AGENT_TEXT`] characters.
fn title_text(text: &str) -> String {
    let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= MAX_AGENT_TEXT {
        return one;
    }
    let mut cut: String = one.chars().take(MAX_AGENT_TEXT - 1).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('…');
    cut
}

/// Drop the ntfy delivery of each alert nobody asked for ("Notify me") about
/// a pane its device follows right now (`followed`: device id and pane of
/// every live client): the user is looking at it, and the ntfy app's banner
/// cannot be suppressed by Rift. An Expo token keeps its delivery (the app
/// drops a foreground alert about the pane on screen itself); an alert left
/// with neither is removed.
pub(crate) fn skip_followed(alerts: &mut Vec<Alert>, followed: &HashSet<(String, u64)>) {
    alerts.retain_mut(|a| {
        if !a.asked
            && a.pane
                .is_some_and(|p| followed.contains(&(a.device.clone(), p)))
        {
            a.ntfy = None;
        }
        a.token.is_some() || a.ntfy.is_some()
    });
}

/// The push service request for `alerts` (one message each; `data` opens
/// the pane, or the AI limits, on a tap). Only alerts with a token belong in it.
pub(crate) fn payload(alerts: &[&Alert], host_key: &str) -> String {
    let msgs: Vec<Value> = alerts
        .iter()
        .map(|a| {
            let data = match a.pane {
                Some(pane) => json!({"host": host_key, "pane": pane}),
                None => json!({"host": host_key, "limits": true}),
            };
            let mut msg = json!({
                "to": a.token,
                "title": a.title,
                "subtitle": a.subtitle,
                "data": data,
                "priority": "high",
                "sound": "default",
            });
            if !a.body.is_empty() {
                msg["body"] = json!(a.body);
            }
            msg
        })
        .collect();
    Value::Array(msgs).to_string()
}

/// The app link that opens `pane` of the gateway with key `host_key`
/// (expo-router route `host/[key]/pane/[id]`, scheme `rift`).
pub fn pane_link(host_key: &str, pane: u64) -> String {
    format!(
        "rift://host/{}/pane/{pane}",
        registry::percent_encode(host_key)
    )
}

/// The app link that opens the AI limits of the gateway with key `host_key`
/// (expo-router route `ai-limits`).
pub fn limits_link(host_key: &str) -> String {
    format!(
        "rift://ai-limits?key={}",
        registry::percent_encode(host_key)
    )
}

/// `value` as an HTTP header value: as is when it is printable ASCII, else
/// an RFC 2047 encoded word (ntfy decodes it; a host name like "Jo’s Mac"
/// is not ASCII, and a control character must never reach a header).
fn header_value(value: &str) -> String {
    if value.bytes().all(|b| (0x20..0x7f).contains(&b)) {
        return value.to_string();
    }
    use base64::Engine;
    format!(
        "=?UTF-8?B?{}?=",
        base64::engine::general_purpose::STANDARD.encode(value)
    )
}

/// The ntfy request for `alert`: its headers (`Name: value`) and its body,
/// the subtitle ("Finished in 113ms · Mac"), cut at [`MAX_NTFY_BODY`]
/// (`docs/remote-protocol.md` § Push). ntfy has a title and a message only,
/// so the message is the subtitle, and the body on a line of its own.
pub(crate) fn ntfy_request(alert: &Alert, host_key: &str) -> (Vec<String>, String) {
    let failed = !matches!(alert.exit, None | Some(0));
    let mut body = alert.subtitle.clone();
    if !alert.body.is_empty() {
        body.push('\n');
        body.push_str(&alert.body);
    }
    if body.is_empty() {
        // ntfy shows an empty message as "triggered"
        body.push_str("Open Rift to see it.");
    }
    if body.len() > MAX_NTFY_BODY {
        let mut end = MAX_NTFY_BODY;
        while !body.is_char_boundary(end) {
            end -= 1;
        }
        body.truncate(end);
    }
    let (tag, link) = match alert.pane {
        None => ("warning", limits_link(host_key)),
        Some(pane) if failed => ("x", pane_link(host_key, pane)),
        Some(pane) => ("white_check_mark", pane_link(host_key, pane)),
    };
    let headers = vec![
        format!("Title: {}", header_value(&alert.title)),
        format!("Priority: {}", if failed { "high" } else { "default" }),
        format!("Tags: {tag}"),
        format!("Click: {link}"),
    ];
    (headers, body)
}

/// The positions (in the request) of the alerts whose token the service
/// no longer knows.
pub(crate) fn unregistered(response: &str) -> Vec<usize> {
    let Ok(v) = serde_json::from_str::<Value>(response) else {
        return Vec::new();
    };
    v["data"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .enumerate()
                .filter(|(_, it)| it["details"]["error"] == "DeviceNotRegistered")
                .map(|(i, _)| i)
                .collect()
        })
        .unwrap_or_default()
}

/// The thread that posts alerts. Dropping it ends the thread.
pub(crate) struct Pusher {
    tx: SyncSender<Vec<Alert>>,
}

/// Where ntfy posts go instead of a device's topic URL (tests): a URL that
/// starts with `.0` is posted with that prefix replaced by `.1`.
pub(crate) type NtfyRedirect = Vec<(String, String)>;

impl Pusher {
    /// Start posting to `url` (Expo) and to each device's ntfy topic URL
    /// (`redirect`: tests) for the gateway with key `host_key`; `dir` is the
    /// registry (unregistered tokens are removed there).
    pub(crate) fn start(
        url: String,
        redirect: NtfyRedirect,
        host_key: String,
        dir: PathBuf,
    ) -> std::io::Result<Pusher> {
        let (tx, rx) = sync_channel(QUEUE);
        std::thread::Builder::new()
            .name("remote-push".into())
            .spawn(move || send_loop(&rx, &url, &redirect, &host_key, &dir))?;
        Ok(Pusher { tx })
    }

    /// Queue `alerts` (dropped, with a warning, when the queue is full).
    pub(crate) fn send(&self, alerts: Vec<Alert>) {
        if alerts.is_empty() {
            return;
        }
        if let Err(TrySendError::Full(_)) = self.tx.try_send(alerts) {
            log::warn!("remote: push queue full; alert dropped");
        }
    }
}

/// One ntfy POST: target URL, headers, body.
type NtfyPost = (String, Vec<String>, String);

/// The devices with an ntfy post under way: at most one sender each, so a
/// slow or dead ntfy server holds up only the device that named it. Alerts
/// for a device whose post is under way wait behind it (at most
/// [`PUSH_RATE`]: the rate allows no more a minute) instead of being lost.
#[derive(Clone, Default)]
pub(crate) struct InFlight(Arc<Mutex<HashMap<String, Vec<NtfyPost>>>>);

/// One device's sender; dropping it before [`Flight::next`] said "done"
/// (a panic) ends it too.
pub(crate) struct Flight {
    set: InFlight,
    device: String,
    done: bool,
}

impl InFlight {
    /// Start a sender for `device` with `posts` (handed back to send);
    /// `None` while one is under way, which then takes `posts` after its
    /// own (beyond [`PUSH_RATE`] waiting, the rest are dropped).
    pub(crate) fn begin(
        &self,
        device: &str,
        posts: Vec<NtfyPost>,
    ) -> Option<(Flight, Vec<NtfyPost>)> {
        let mut set = self.0.lock().unwrap();
        if let Some(waiting) = set.get_mut(device) {
            let room = PUSH_RATE.saturating_sub(waiting.len());
            if posts.len() > room {
                log::info!(
                    "remote: {} ntfy alert(s) to {device} dropped (too many waiting)",
                    posts.len() - room
                );
            }
            waiting.extend(posts.into_iter().take(room));
            return None;
        }
        set.insert(device.to_string(), Vec::new());
        let flight = Flight {
            set: self.clone(),
            device: device.to_string(),
            done: false,
        };
        Some((flight, posts))
    }
}

impl Flight {
    /// The posts that arrived while the last ones were sent; empty: the
    /// sender is done (in the same lock, so nothing arrives unseen).
    fn next(&mut self) -> Vec<NtfyPost> {
        let mut set = self.set.0.lock().unwrap();
        let waiting = set
            .get_mut(&self.device)
            .map(std::mem::take)
            .unwrap_or_default();
        if waiting.is_empty() {
            set.remove(&self.device);
            self.done = true;
        }
        waiting
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        if !self.done {
            self.set.0.lock().unwrap().remove(&self.device);
        }
    }
}

fn send_loop(
    rx: &Receiver<Vec<Alert>>,
    url: &str,
    redirect: &NtfyRedirect,
    host_key: &str,
    dir: &std::path::Path,
) {
    let mut sent: HashMap<String, VecDeque<Instant>> = HashMap::new();
    let flying = InFlight::default();
    while let Ok(batch) = rx.recv() {
        let now = Instant::now();
        let batch: Vec<Alert> = batch
            .into_iter()
            .filter(|a| {
                let log = sent.entry(a.device.clone()).or_default();
                while log
                    .front()
                    .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60))
                {
                    log.pop_front();
                }
                let ok = log.len() < PUSH_RATE;
                if ok {
                    log.push_back(now);
                } else {
                    log::info!("remote: push to {} dropped (rate)", a.device);
                }
                ok
            })
            .collect();
        // ntfy first, a thread per device: never behind another device's
        // server, nor in front of the Expo post
        let mut by_device: HashMap<&str, Vec<&Alert>> = HashMap::new();
        for a in batch.iter().filter(|a| a.ntfy.is_some()) {
            by_device.entry(a.device.as_str()).or_default().push(a);
        }
        for (device, alerts) in by_device {
            post_ntfy(&flying, device, &alerts, redirect, host_key);
        }
        let expo: Vec<&Alert> = batch.iter().filter(|a| a.token.is_some()).collect();
        if !expo.is_empty() {
            let headers = ["Content-Type: application/json", "Accept: application/json"];
            match post(url, &headers, &payload(&expo, host_key)) {
                Ok(response) => {
                    for i in unregistered(&response) {
                        let Some(a) = expo.get(i) else { continue };
                        let Some(token) = &a.token else { continue };
                        log::info!("remote: push token of {} is no longer valid", a.device);
                        if let Err(e) = registry::clear_token(dir, &a.device, token) {
                            log::warn!("remote: push: {e}");
                        }
                    }
                }
                Err(e) => log::warn!("remote: push: {e}"),
            }
        }
    }
}

/// Post `device`'s `alerts` (one batch) to their ntfy topic, one after
/// another on a thread of their own; while the device's previous batch is
/// still under way they wait behind it (`InFlight`).
fn post_ntfy(
    flying: &InFlight,
    device: &str,
    alerts: &[&Alert],
    redirect: &NtfyRedirect,
    host_key: &str,
) {
    let requests: Vec<NtfyPost> = alerts
        .iter()
        .filter_map(|a| {
            let topic = a.ntfy.as_deref()?;
            let (mut headers, body) = ntfy_request(a, host_key);
            headers.push("Content-Type: text/plain; charset=utf-8".into());
            let target = redirect
                .iter()
                .find_map(|(from, to)| {
                    topic
                        .strip_prefix(from.as_str())
                        .map(|rest| format!("{to}{rest}"))
                })
                .unwrap_or_else(|| topic.to_string());
            Some((target, headers, body))
        })
        .collect();
    let Some((mut flight, mut batch)) = flying.begin(device, requests) else {
        return;
    };
    let who = device.to_string();
    let spawned = std::thread::Builder::new()
        .name("remote-ntfy".into())
        .spawn(move || {
            loop {
                for (target, headers, body) in batch {
                    let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
                    // the reply is not read: ntfy reports nothing to act on
                    if let Err(e) = post(&target, &headers, &body) {
                        log::warn!("remote: ntfy alert to {who}: {e}");
                    }
                }
                batch = flight.next();
                if batch.is_empty() {
                    break;
                }
            }
        });
    if let Err(e) = spawned {
        log::warn!("remote: ntfy alert to {device}: {e}");
    }
}

/// POST `body` with `headers` to `url` with curl: https only, except a
/// loopback `http://` address (tests). Returns the reply; never logs it.
fn post(url: &str, headers: &[&str], body: &str) -> Result<String, String> {
    let local = ["http://127.0.0.1:", "http://localhost:", "http://[::1]:"]
        .iter()
        .any(|p| url.starts_with(p));
    let protos = if local { "=http" } else { "=https" };
    // Windows: its own curl, whatever is earlier on PATH
    let system = std::env::var_os("SystemRoot")
        .filter(|_| cfg!(windows))
        .map(|r| std::path::Path::new(&r).join(r"System32\curl.exe"));
    let mut cmd = Command::new(system.unwrap_or_else(|| "curl".into()));
    cmd.args(["-q", "-sS", "--max-time", POST_TIMEOUT_SECS])
        .args(["--connect-timeout", CONNECT_TIMEOUT_SECS])
        .args(["--proto", protos, "--proto-redir", protos]);
    for h in headers {
        cmd.args(["-H", h]);
    }
    let mut child = cmd
        .args(["--data-binary", "@-", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run curl: {e}"))?;
    // a failed write still waits for curl: returning early would leave it a
    // zombie for the gateway's life
    let written = match child.stdin.take() {
        Some(mut stdin) => stdin.write_all(body.as_bytes()),
        None => Ok(()),
    };
    let out = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    written.map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "curl failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Permission;
    use crate::registry::PushReg;
    use std::time::SystemTime;

    fn device(id: &str, reg: Option<PushReg>) -> Device {
        let (push, ntfy) = reg.map(PushReg::split).unwrap_or_default();
        Device {
            ntfy,
            id: id.into(),
            name: format!("Phone {id}"),
            platform: "android".into(),
            key: "k".into(),
            permission: Permission::View,
            paired_at: SystemTime::UNIX_EPOCH,
            last_seen: SystemTime::UNIX_EPOCH,
            push,
        }
    }

    fn reg(long_ms: Option<u64>, show_command: bool) -> Option<PushReg> {
        Some(PushReg {
            token: Some("ExponentPushToken[abc]".into()),
            ntfy: None,
            long_ms,
            show_command,
            failures_only: false,
            ai_limits: false,
        })
    }

    #[test]
    fn an_agent_turn_you_asked_about_alerts_every_device_and_hides_its_answer() {
        let devices = vec![
            device("shows", reg(None, true)),
            device("hides", reg(None, false)),
            device("none", None),
        ];
        let a = crate::AgentAlert {
            pane: 9,
            agent: "Claude Code".into(),
            failed: false,
            text: "Fixed the\nlogin form.".into(),
        };
        let out = agent_alerts(&a, Some(&named("api")), &devices, "Mac");
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].title, "Claude Code · done");
        assert_eq!(out[0].subtitle, "Fixed the login form.");
        assert_eq!(out[1].subtitle, "api · Mac");
        assert!(
            out.iter()
                .all(|x| x.asked && x.pane == Some(9) && x.exit.is_none())
        );
        let failed = crate::AgentAlert {
            failed: true,
            text: "x".repeat(500),
            ..a
        };
        let out = agent_alerts(&failed, None, &devices, "Mac");
        assert_eq!(out[0].title, "Claude Code · failed");
        assert_eq!(out[0].subtitle.chars().count(), MAX_AGENT_TEXT);
        assert_eq!(out[1].subtitle, "Mac");
        assert_eq!(out[0].exit, Some(1));
    }

    #[test]
    fn an_ai_limit_alerts_only_the_devices_that_asked_and_names_no_pane() {
        let asks = |mut r: Option<PushReg>| {
            r.as_mut().unwrap().ai_limits = true;
            r
        };
        let mut both = asks(reg(None, true));
        both.as_mut().unwrap().ntfy = Some("https://ntfy.sh/t".into());
        let devices = vec![
            device("on", both),
            // every command, and no limits: an older app, or its switch is off
            device("off", reg(Some(0), true)),
            device("none", None),
        ];
        let a = crate::AiLimitAlert {
            title: "Claude: 90% of the 5-hour limit".into(),
            text: "user@example.com · resets at 11:20".into(),
        };
        let mut out = limit_alerts(&a, &devices);
        // following a pane does not hold it back
        skip_followed(&mut out, &HashSet::from([("on".to_string(), 0)]));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].device, "on");
        let v: Value = serde_json::from_str(&payload(&[&out[0]], "K")).unwrap();
        assert_eq!(v[0]["title"], "Claude: 90% of the 5-hour limit");
        assert_eq!(v[0]["subtitle"], "user@example.com · resets at 11:20");
        assert_eq!(v[0]["data"], json!({"host": "K", "limits": true}));
        let (h, body) = ntfy_request(&out[0], "a/b");
        assert_eq!(
            h,
            [
                "Title: Claude: 90% of the 5-hour limit",
                "Priority: default",
                "Tags: warning",
                "Click: rift://ai-limits?key=a%2Fb"
            ]
        );
        assert_eq!(body, "user@example.com · resets at 11:20");
    }

    #[test]
    fn failures_only_skips_long_successes_but_not_asked_panes() {
        let now = Instant::now();
        let mut failing = reg(Some(1_000), false);
        failing.as_mut().unwrap().failures_only = true;
        let devices = vec![device("f", failing), device("all", reg(Some(1_000), false))];
        let mut w = Watches::default();
        let who = |a: Vec<Alert>| a.into_iter().map(|a| a.device).collect::<Vec<_>>();
        // a long success (exit 0, or no status): only the device that wants all
        for exit in [Some(0), None] {
            let a = alerts(&done(1, 5_000, exit), &devices, &mut w, "Mac", now);
            assert_eq!(who(a), ["all"], "{exit:?}");
        }
        // a long failure: both
        let a = alerts(&done(1, 5_000, Some(2)), &devices, &mut w, "Mac", now);
        assert_eq!(who(a), ["f", "all"]);
        // a short failure: neither
        assert!(alerts(&done(1, 10, Some(2)), &devices, &mut w, "Mac", now).is_empty());
        // "Notify me" alerts a success too
        assert!(w.add("f", 3, now));
        let a = alerts(&done(3, 10, Some(0)), &devices, &mut w, "Mac", now);
        assert_eq!(who(a), ["f"]);
    }

    fn named(name: &str) -> TabNames {
        TabNames {
            shown: name.into(),
            hidden: name.into(),
        }
    }

    fn done(pane: u64, duration_ms: u64, exit: Option<i32>) -> Finished<'static> {
        static API: std::sync::LazyLock<TabNames> = std::sync::LazyLock::new(|| named("api"));
        Finished {
            pane,
            command: "make release",
            exit,
            duration_ms,
            tab: Some(&API),
        }
    }

    #[test]
    fn tokens_are_expo_push_tokens() {
        for ok in ["ExponentPushToken[abc-_09XYZ]", "ExpoPushToken[q]"] {
            assert!(valid_token(ok), "{ok}");
        }
        for bad in [
            "",
            "ExponentPushToken[]",
            "ExponentPushToken[abc",
            "ExponentPushToken[a b]",
            "ExponentPushToken[a\"]",
            "fcm:abc",
            &format!("ExponentPushToken[{}]", "a".repeat(MAX_TOKEN)),
        ] {
            assert!(!valid_token(bad), "{bad}");
        }
    }

    #[test]
    fn long_commands_and_asked_panes_alert_others_do_not() {
        let now = Instant::now();
        let devices = vec![
            device("long", reg(Some(30_000), false)),
            device("asks", reg(None, true)),
            device("none", None),
        ];
        let mut w = Watches::default();
        // short, nobody asked: nothing
        assert!(alerts(&done(1, 5_000, Some(0)), &devices, &mut w, "Mac", now).is_empty());
        // long: only the device with long_ms
        let a = alerts(&done(1, 30_000, Some(0)), &devices, &mut w, "Mac", now);
        assert_eq!(
            a.iter().map(|a| a.device.as_str()).collect::<Vec<_>>(),
            ["long"]
        );
        assert_eq!(a[0].title, "Command Finished");
        assert_eq!(a[0].subtitle, "api · Mac");
        assert_eq!(a[0].body, "Took 30s");
        assert!(
            !a[0].title.contains("make"),
            "the command stays out unless asked"
        );
        // asked: short commands too, once, with the command when wanted
        assert!(w.add("asks", 2, now));
        assert!(w.add("none", 2, now));
        let a = alerts(&done(2, 10, Some(3)), &devices, &mut w, "Mac", now);
        assert_eq!(a.len(), 1, "a device without a token gets nothing");
        assert_eq!(a[0].device, "asks");
        assert_eq!(a[0].title, "✕ 3 · make release");
        assert_eq!(a[0].subtitle, "Failed after 10ms · Mac · api");
        assert!(alerts(&done(2, 10, Some(0)), &devices, &mut w, "Mac", now).is_empty());
        // another pane does not use up the wait
        assert!(w.add("asks", 3, now));
        assert!(alerts(&done(4, 10, Some(0)), &devices, &mut w, "Mac", now).is_empty());
        assert_eq!(
            alerts(&done(3, 10, None), &devices, &mut w, "Mac", now).len(),
            1
        );
    }

    #[test]
    fn waits_expire_and_are_bounded() {
        let t0 = Instant::now();
        let mut w = Watches::default();
        for pane in 0..MAX_WATCHES as u64 {
            assert!(w.add("d", pane, t0));
        }
        assert!(!w.add("d", 999, t0), "full");
        assert!(w.add("d", 0, t0), "an existing pane is renewed");
        let later = t0 + WATCH_TTL;
        assert!(w.add("d", 999, later), "expired waits make room");
        assert!(!w.take("d", 1, later), "an expired wait does not alert");
        assert!(w.take("d", 999, later));
    }

    #[test]
    fn the_request_and_the_unregistered_reply() {
        let a = Alert {
            device: "d".into(),
            token: Some("ExponentPushToken[abc]".into()),
            ntfy: None,
            title: "✓ 0 · make release".into(),
            subtitle: "Finished in 113ms · Mac".into(),
            body: String::new(),
            pane: Some(12),
            exit: Some(0),
            asked: false,
        };
        let v: Value = serde_json::from_str(&payload(&[&a], "HOSTKEY")).unwrap();
        assert_eq!(
            v,
            json!([{
                "to": "ExponentPushToken[abc]",
                "title": "✓ 0 · make release",
                "subtitle": "Finished in 113ms · Mac",
                "data": {"host": "HOSTKEY", "pane": 12},
                "priority": "high",
                "sound": "default",
            }])
        );
        let reply = r#"{"data":[{"status":"ok","id":"x"},{"status":"error","message":"m","details":{"error":"DeviceNotRegistered"}},{"status":"error","details":{"error":"MessageRateExceeded"}}]}"#;
        assert_eq!(unregistered(reply), [1]);
        assert!(unregistered("not json").is_empty());
    }

    #[test]
    fn ntfy_urls_are_https_topic_urls() {
        let max_topic = format!("https://ntfy.sh/{}", "a".repeat(MAX_NTFY_TOPIC));
        for ok in [
            "https://ntfy.sh/rift-x7Kq2mP9vT4wL8nR3sY6hZ",
            "https://ntfy.example.com:8443/a_b-C",
            "https://10.0.0.2/t",
            "https://192.168.1.20:8080/t",
            "https://172.16.0.5/t",
            "https://100.101.102.103/t",
            "https://localhost.example.com/t",
            "https://ntfy.my-tailnet.ts.net/t",
            "https://8.8.8.8/t",
            max_topic.as_str(),
        ] {
            assert!(valid_ntfy(ok), "{ok}");
        }
        let long_host = format!("https://{}.com/t", "h".repeat(MAX_NTFY_URL));
        for bad in [
            "",
            "http://ntfy.sh/topic",
            "HTTPS://ntfy.sh/topic",
            "ntfy://ntfy.sh/topic",
            "https://ntfy.sh/",
            "https://ntfy.sh",
            "https:///topic",
            "https://user:pw@ntfy.sh/topic",
            "https://user@ntfy.sh/topic",
            "https://ntfy.sh/topic?auth=x",
            "https://ntfy.sh/topic#x",
            "https://ntfy.sh/a/b",
            "https://ntfy.sh/to pic",
            "https://ntfy.sh/topic\n",
            "https://ntfy.sh:0/topic",
            "https://ntfy.sh:65536/topic",
            "https://ntfy.sh:/topic",
            "https://-ntfy.sh/topic",
            "https://ntfy..sh/topic",
            "https://[::1]/topic",
            "https://ntfy.sh/tópico",
            // request forgery: local names and special IPv4 addresses
            "https://localhost/t",
            "https://LocalHost:8080/t",
            "https://ntfy.localhost/t",
            "https://127.0.0.1/t",
            "https://127.9.9.9:443/t",
            "https://0.0.0.0/t",
            "https://0.1.2.3/t",
            "https://169.254.169.254/t",
            "https://255.255.255.255/t",
            "https://224.0.0.1/t",
            "https://239.255.255.250/t",
            // other spellings curl reads as 127.0.0.1
            "https://127.1/t",
            "https://2130706433/t",
            "https://0x7f.0.0.1/t",
            "https://0177.0.0.1/t",
            "https://ntfy.256/t",
            &format!("https://ntfy.sh/{}", "a".repeat(MAX_NTFY_TOPIC + 1)),
            &long_host,
        ] {
            assert!(!valid_ntfy(bad), "{bad:?}");
        }
    }

    fn alert(exit: Option<i32>, subtitle: &str, title: &str) -> Alert {
        Alert {
            device: "d".into(),
            token: None,
            ntfy: Some("https://ntfy.sh/t".into()),
            title: title.into(),
            subtitle: subtitle.into(),
            body: String::new(),
            pane: Some(12),
            exit,
            asked: false,
        }
    }

    #[test]
    fn durations_are_worded_like_the_app() {
        for (ms, want) in [
            (0, "0ms"),
            (113, "113ms"),
            (999, "999ms"),
            (1_000, "1.0s"),
            (8_400, "8.4s"),
            (9_999, "9.9s"),
            (10_000, "10s"),
            (59_999, "59s"),
            (60_000, "1m 0s"),
            (125_000, "2m 5s"),
            (3_599_000, "59m 59s"),
            (3_600_000, "1h 0m"),
            (3_725_000, "1h 2m"),
            (90_000_000, "25h 0m"),
        ] {
            assert_eq!(duration_text(ms), want, "{ms}");
        }
    }

    #[test]
    fn the_alert_words() {
        let t = |exit, cmd: &str, show, ms| {
            let (title, subtitle, body) = alert_text("Mac", None, exit, cmd, show, ms);
            assert_eq!(body.is_empty(), show, "a body only with the command hidden");
            (title, subtitle)
        };
        assert_eq!(
            t(Some(0), "psa", true, 113),
            ("✓ 0 · psa".into(), "Finished in 113ms · Mac".into())
        );
        assert_eq!(
            t(Some(101), "cargo test", true, 8_400),
            (
                "✕ 101 · cargo test".into(),
                "Failed after 8.4s · Mac".into()
            )
        );
        // the shell reported no status: finished, no number
        assert_eq!(
            t(None, "make", true, 125_000),
            ("✓ · make".into(), "Finished in 2m 5s · Mac".into())
        );
        // the tab follows the computer (the NotifyFinished board)
        assert_eq!(
            alert_text(
                "MacBook Pro",
                Some("api"),
                Some(0),
                "pnpm build",
                true,
                8_400
            ),
            (
                "✓ 0 · pnpm build".into(),
                "Finished in 8.4s · MacBook Pro · api".into(),
                String::new()
            )
        );
        // the command hidden, the tab kept (the HigLockNew board)
        assert_eq!(
            alert_text(
                "MacBook Pro",
                Some("web"),
                Some(1),
                "pnpm test",
                false,
                3_100
            ),
            (
                "Command Failed".into(),
                "web · MacBook Pro".into(),
                "Exit code 1 after 3.1s".into()
            )
        );
        // an empty tab name adds nothing
        assert_eq!(
            alert_text("Mac", Some(""), Some(0), "x", true, 1).1,
            "Finished in 1ms · Mac"
        );
        // privacy: no command unless asked
        assert_eq!(
            t(Some(2), "secret --token x", false, 1_000).0,
            "Command Failed"
        );
        assert_eq!(t(None, "secret", false, 1_000).0, "Command Finished");
        assert_eq!(t(Some(0), "  \n ", true, 1).0, "✓ 0 · A command");
        // a long command is cut to 40 characters, a multi-line one joined
        let long = t(Some(0), &"é".repeat(60), true, 1).0;
        assert_eq!(long, format!("✓ 0 · {}…", "é".repeat(39)));
        assert_eq!(t(Some(0), "a\n  b\tc", true, 1).0, "✓ 0 · a b c");
        let exact = "x".repeat(MAX_TITLE_COMMAND);
        assert_eq!(t(Some(0), &exact, true, 1).0, format!("✓ 0 · {exact}"));
    }

    /// Every alert builder, on both ways out (Expo and ntfy): without "Show
    /// the command" nothing private leaves, with it the words are there.
    #[test]
    fn no_alert_names_a_command_an_answer_or_an_account_with_show_the_command_off() {
        let now = Instant::now();
        let sent = |show: bool| {
            let mut r = reg(Some(0), show);
            let set = r.as_mut().unwrap();
            (set.ntfy, set.ai_limits) = (Some("https://ntfy.sh/t".into()), true);
            let devices = [device("d", r)];
            let mut all = Vec::new();
            for exit in [None, Some(0), Some(101)] {
                let done = Finished {
                    pane: 1,
                    command: "deploy --token SECRET",
                    exit,
                    duration_ms: 8_400,
                    tab: Some(&named("api")),
                };
                all.extend(alerts(&done, &devices, &mut Watches::default(), "Mac", now));
            }
            for failed in [false, true] {
                let a = crate::AgentAlert {
                    pane: 1,
                    agent: "Claude Code".into(),
                    failed,
                    text: "The key is SECRET.".into(),
                };
                all.extend(agent_alerts(&a, Some(&named("api")), &devices, "Mac"));
            }
            for text in [
                "SECRET@example.com · resets at 11:20",
                "SECRET@example.com",
                "SECRET · x · resets Dec 29, 09:41",
                "",
            ] {
                let a = crate::AiLimitAlert {
                    title: "Claude: 90% of the 5-hour limit".into(),
                    text: text.into(),
                };
                all.extend(limit_alerts(&a, &devices));
            }
            assert_eq!(all.len(), 9);
            all
        };
        for a in sent(false) {
            let (headers, body) = ntfy_request(&a, "K");
            let out = format!("{}{headers:?}{body}{}", payload(&[&a], "K"), a.title);
            assert!(!out.contains("SECRET") && !out.contains('@'), "{out}");
        }
        let hidden = sent(false);
        assert_eq!(hidden[2].body, "Exit code 101 after 8.4s");
        let (_, body) = ntfy_request(&hidden[2], "K");
        assert_eq!(body, "api · Mac\nExit code 101 after 8.4s");
        let v: Value = serde_json::from_str(&payload(&[&hidden[2]], "K")).unwrap();
        assert_eq!(v[0]["body"], "Exit code 101 after 8.4s");
        assert_eq!(hidden[5].subtitle, "Resets at 11:20");
        assert_eq!(hidden[6].subtitle, "");
        assert_eq!(hidden[7].subtitle, "Resets Dec 29, 09:41");
        assert_eq!(ntfy_request(&hidden[6], "K").1, "Open Rift to see it.");
        // the same facts with the switch on: each one is there
        let shown = sent(true);
        let named = shown.iter().filter(|a| {
            let v = payload(&[a], "K");
            v.contains("SECRET")
        });
        assert_eq!(named.count(), 8, "all but the limit without a text");
    }

    /// The desktop names a tab by its focused pane's folder, else by the
    /// title its program set: that one can be the command line.
    #[test]
    fn a_tab_named_by_its_program_is_a_number_with_show_the_command_off() {
        let tab = |panes: Value| -> crate::protocol::Tab {
            serde_json::from_value(json!({
                "index": 1, "title": "ssh SECRET", "active": true, "panes": panes,
            }))
            .unwrap()
        };
        let pane = |id: u64, active: bool, cwd: Value| {
            json!({"id": id, "active": active, "cwd": cwd, "job": null,
                   "last_command": null, "last_exit": null})
        };
        let devices = [
            device("hides", reg(Some(0), false)),
            device("shows", reg(Some(0), true)),
        ];
        let now = Instant::now();
        for panes in [
            json!([pane(1, true, Value::Null)]),
            json!([pane(1, true, json!(""))]),
            // a split: the other pane's folder does not name the tab
            json!([
                pane(1, true, Value::Null),
                pane(2, false, json!("/code/api"))
            ]),
        ] {
            let names = tab_names(&tab(panes));
            let turn = crate::AgentAlert {
                pane: 1,
                agent: "Claude Code".into(),
                failed: false,
                text: String::new(),
            };
            let done = Finished {
                pane: 1,
                command: "make",
                exit: Some(0),
                duration_ms: 1_000,
                tab: Some(&names),
            };
            let mut all = alerts(&done, &devices, &mut Watches::default(), "Mac", now);
            all.extend(agent_alerts(&turn, Some(&names), &devices, "Mac"));
            for a in all {
                let (hides, said) = (a.device == "hides", a.subtitle.contains("SECRET"));
                assert_eq!(said, !hides, "{a:?}");
                assert!(!hides || a.subtitle == "Tab 2 · Mac", "{a:?}");
            }
        }
        // the focused pane's folder names it: said on both
        let names = tab_names(&tab(json!([pane(1, true, json!("/code/api"))])));
        assert_eq!(names.get(false), names.get(true));
    }

    #[test]
    fn a_tab_is_named_as_the_phone_names_it() {
        assert_eq!(tab_name("api", 0), "api");
        // an agent's status marks go, as the phone's tabTitle drops them
        assert_eq!(tab_name("✳ Claude Code", 1), "Claude Code");
        assert_eq!(tab_name("\u{2810} build · x", 1), "build · x");
        assert_eq!(tab_name("◐ ", 2), "Tab 3");
        assert_eq!(tab_name("", 0), "Tab 1");
        // one line, cut as a command is
        assert_eq!(tab_name("a\nb", 0), "a b");
        assert_eq!(
            tab_name(&"t".repeat(60), 0),
            format!("{}…", "t".repeat(MAX_TITLE_COMMAND - 1))
        );
    }

    #[test]
    fn the_ntfy_request_has_the_title_priority_tags_and_pane_link() {
        let (h, body) = ntfy_request(
            &alert(Some(2), "Failed after 8.4s · Mac", "✕ 2 · make"),
            "K-_9",
        );
        // "✕ 2 · make" is not ASCII: an RFC 2047 word
        assert!(
            h[0].starts_with("Title: =?UTF-8?B?") && h[0].ends_with("?="),
            "{}",
            h[0]
        );
        assert_eq!(
            h[1..],
            [
                "Priority: high",
                "Tags: x",
                "Click: rift://host/K-_9/pane/12"
            ]
        );
        assert_eq!(
            body, "Failed after 8.4s · Mac",
            "the subtitle is the message"
        );
        for exit in [Some(0), None] {
            let (h, body) = ntfy_request(&alert(exit, "Finished in 1.0s · Mac", "t"), "K");
            assert_eq!(h[1..3], ["Priority: default", "Tags: white_check_mark"]);
            assert_eq!(body, "Finished in 1.0s · Mac");
        }
        // the message is cut at 4 KiB
        let long = "é".repeat(3000);
        let (_, body) = ntfy_request(&alert(Some(0), &long, "t"), "K");
        assert_eq!(body, "é".repeat(MAX_NTFY_BODY / 2));
        // a plain ASCII title goes as is, a control character never
        let (h, _) = ntfy_request(&alert(Some(0), "s", "plain"), "K");
        assert_eq!(h[0], "Title: plain");
        let (h, _) = ntfy_request(&alert(Some(0), "s", "evil\r\nX-Inject: 1"), "K");
        assert!(!h[0].contains(['\r', '\n']), "{}", h[0]);
        // the host key is percent-encoded into the link
        assert_eq!(pane_link("a/b+c", 3), "rift://host/a%2Fb%2Bc/pane/3");
    }

    #[test]
    fn a_device_with_only_an_ntfy_url_gets_alerts_by_the_same_rules() {
        let now = Instant::now();
        let ntfy = Some(PushReg {
            token: None,
            ntfy: Some("https://ntfy.sh/t".into()),
            long_ms: Some(1_000),
            show_command: false,
            failures_only: true,
            ai_limits: false,
        });
        let empty = Some(PushReg {
            token: None,
            ntfy: None,
            long_ms: Some(1_000),
            show_command: false,
            failures_only: false,
            ai_limits: false,
        });
        let devices = vec![device("n", ntfy), device("e", empty)];
        let mut w = Watches::default();
        assert!(alerts(&done(1, 5_000, Some(0)), &devices, &mut w, "Mac", now).is_empty());
        let a = alerts(&done(1, 5_000, Some(1)), &devices, &mut w, "Mac", now);
        assert_eq!(a.len(), 1, "a registration with neither gets nothing");
        assert_eq!(a[0].ntfy.as_deref(), Some("https://ntfy.sh/t"));
        assert_eq!(a[0].token, None);
        assert_eq!(a[0].exit, Some(1));
        assert!(!a[0].asked);
        assert!(w.add("n", 2, now));
        let a = alerts(&done(2, 10, Some(0)), &devices, &mut w, "Mac", now);
        assert!(a[0].asked, "a Notify me is marked asked");
    }

    #[test]
    fn one_ntfy_post_per_device_is_under_way_at_a_time() {
        let post = |n: &str| (n.to_string(), Vec::new(), String::new());
        let f = InFlight::default();
        let (mut a, first) = f.begin("a", vec![post("1")]).expect("first");
        assert_eq!(first, [post("1")], "the sender gets its own posts back");
        // a second batch while the first runs waits behind it, not lost
        assert!(f.begin("a", vec![post("2"), post("3")]).is_none());
        let (b, _) = f.begin("b", vec![]).expect("another device is not held up");
        // at most PUSH_RATE wait
        assert!(
            f.begin("a", (0..PUSH_RATE).map(|i| post(&i.to_string())).collect())
                .is_none()
        );
        let waiting = a.next();
        assert_eq!(waiting.len(), PUSH_RATE);
        assert_eq!(waiting[..2], [post("2"), post("3")]);
        assert!(a.next().is_empty(), "nothing more: the sender is done");
        assert!(f.begin("a", vec![]).is_some(), "free again once it ended");
        // a sender that ended without saying done (a panic) frees it too
        drop(b);
        let (b2, _) = f.begin("b", vec![]).expect("freed by the drop");
        drop(b2);
    }

    #[test]
    fn a_followed_pane_gets_no_ntfy_banner_unless_asked() {
        let mut both = alert(Some(1), "s", "t");
        both.token = Some("ExponentPushToken[abc]".into());
        let mut asked = alert(Some(1), "s", "t");
        asked.asked = true;
        let mut other_pane = alert(Some(1), "s", "t");
        other_pane.pane = Some(13);
        let mut other_device = alert(Some(1), "s", "t");
        other_device.device = "e".into();
        let mut list = vec![
            alert(Some(1), "s", "t"),
            both,
            asked,
            other_pane,
            other_device,
        ];
        let followed: HashSet<(String, u64)> = [("d".to_string(), 12)].into();
        skip_followed(&mut list, &followed);
        let got: Vec<(String, Option<u64>, bool, bool)> = list
            .iter()
            .map(|a| {
                (
                    a.device.clone(),
                    a.pane,
                    a.token.is_some(),
                    a.ntfy.is_some(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                // the ntfy-only alert about the followed pane is gone;
                // the one with a token keeps only its Expo delivery
                ("d".to_string(), Some(12), true, false),
                ("d".to_string(), Some(12), false, true),
                ("d".to_string(), Some(13), false, true),
                ("e".to_string(), Some(12), false, true),
            ]
        );
    }
}
