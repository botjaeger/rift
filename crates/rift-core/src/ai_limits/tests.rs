//! The answers are the real ones of 2026-12-26 with other names in them.

use super::*;

const CODEX: &str = r#"{"id":3,"result":{"ordinaryUsageAllowed":true,"rateLimits":{"limitId":"codex","limitName":null,"primary":{"usedPercent":0,"windowDurationMins":300,"resetsAt":1798288495},"secondary":{"usedPercent":2,"windowDurationMins":10080,"resetsAt":1798847906},"credits":{"hasCredits":false,"unlimited":false,"balance":"0"},"planType":"plus"},"rateLimitsByLimitId":{"codex":{"limitId":"codex","limitName":null,"primary":{"usedPercent":0,"windowDurationMins":300,"resetsAt":1798288495},"secondary":{"usedPercent":2,"windowDurationMins":10080,"resetsAt":1798847906}}},"accountId":"x"}}"#;
const CODEX_WHO: &str = r#"{"id":2,"result":{"account":{"type":"chatgpt","email":"user@example.com","planType":"plus","workspaceName":null},"userId":"x","requiresOpenaiAuth":true}}"#;
const AGY: &str = r#"{"conversation_id":"","status":"SUCCESS","response":"Gemini Models\tWeekly Limit Remaining\t84%\t2027-01-01T13:46:03Z\n","command":{"name":"usage","data":{"description":"d","groups":[{"name":"Gemini Models","description":"d","buckets":[{"id":"gemini-weekly","name":"Weekly Limit","description":"d","window":"weekly","remaining_fraction":0.8398311734199524,"reset_time":"2027-01-01T13:46:03Z"}]}]}}}"#;
const CLAUDE_WHO: &str = r#"{"type":"control_response","response":{"subtype":"success","request_id":"initialize","response":{"account":{"email":"user@example.com","organization":"user@example.com's Organization","subscriptionType":"Claude Max","apiProvider":"firstParty"},"pid":1},"pending_permission_requests":[]}}"#;
const CLAUDE: &str = r#"{"type":"control_response","response":{"subtype":"success","request_id":"get_usage","response":{"session":{"total_cost_usd":0},"subscription_type":"max","rate_limits_available":true,"rate_limits":{"five_hour":{"utilization":24,"resets_at":"2026-12-26T09:00:00+00:00","utilization_precise":23.7,"limit_dollars":null},"seven_day":{"utilization":10,"resets_at":"2026-12-31T18:00:00+00:00"},"seven_day_opus":null,"limits":[{"kind":"session","group":"session","percent":24,"resets_at":"2026-12-26T09:00:00+00:00","is_active":true,"scope":null,"percent_precise":23.7},{"kind":"weekly_all","group":"weekly","percent":10,"resets_at":"2026-12-31T18:00:00+00:00","scope":null,"percent_precise":9.8},{"kind":"weekly_scoped","group":"weekly","percent":1,"resets_at":"2026-12-31T18:00:00+00:00","scope":{"model":{"display_name":"Fable","id":null},"surface":null},"percent_precise":0.4}]}}}}"#;
const CLAUDE_NOBODY: &str = r#"{"type":"control_response","response":{"subtype":"success","request_id":"initialize","response":{"account":{"apiProvider":"firstParty"},"pid":1}}}"#;
const CLAUDE_EMPTY: &str = r#"{"type":"control_response","response":{"subtype":"success","request_id":"get_usage","response":{"session":{"total_cost_usd":0},"subscription_type":null,"rate_limits_available":false,"rate_limits":null,"behaviors":null}}}"#;

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
/// 2026-12-26 09:41 UTC
const NOW: u64 = 1_798_278_060;

fn w(name: &str, minutes: u32, used: f64, left: u64) -> Window {
    Window {
        name: name.into(),
        minutes: Some(minutes),
        used,
        resets_at: Some(NOW + left),
    }
}

fn five(used: f64, left: u64) -> Window {
    w("5-hour", 300, used, left)
}

/// UTC, so the texts do not depend on the machine.
fn utc(secs: u64) -> LocalTime {
    // days 0.. of 2026-12-26 and on
    let since = secs as i64 - (NOW as i64 - 9 * 3600 - 41 * 60);
    let (day, rest) = (since.div_euclid(86_400), since.rem_euclid(86_400) as u32);
    let d = 26 + day;
    let (year, month, day) = if d > 31 {
        (2027, 1, d - 31)
    } else {
        (2026, 12, d)
    };
    LocalTime {
        year,
        month,
        day: day as u32,
        hour: rest / 3600,
        minute: rest / 60 % 60,
    }
}

fn texts(percent: Percent, reset: Reset) -> Texts {
    Texts {
        display: Display {
            percent,
            reset,
            pacing: true,
        },
        local: utc,
    }
}

const T: fn() -> Texts = || texts(Percent::Used, Reset::Date);

fn account(id: &str, provider: Provider, who: &str) -> Account {
    Account {
        id: id.into(),
        provider,
        who: who.into(),
        home: None,
    }
}

fn read(windows: Vec<Window>, problem: Option<Problem>) -> Reading {
    Reading {
        at: NOW,
        windows,
        problem,
    }
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rift-ailim-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn claude_tells_the_plan_and_a_model() {
    let (who, limits) = parse_claude(CLAUDE_WHO, CLAUDE).unwrap();
    assert!(who == Who::Email("user@example.com".into()));
    let l = limits.unwrap();
    let got: Vec<_> = (l.iter())
        .map(|w| (w.name.as_str(), w.minutes, w.used))
        .collect();
    let want = [
        ("5-hour", Some(300), 23.7),
        ("7-day", Some(10080), 9.8),
        ("7-day Fable", Some(10080), 0.4),
    ];
    assert_eq!(got, want);
    assert_eq!(l[0].resets_at, parse_time("2026-12-26T09:00:00Z"));
    // without the list, and without the precise number
    let older = CLAUDE.replace(r#""limits":["#, r#""others":["#);
    let l = parse_claude(CLAUDE_WHO, &older).unwrap().1.unwrap();
    let got: Vec<_> = l.iter().map(|w| (w.name.as_str(), w.used)).collect();
    assert_eq!(got, [("5-hour", 23.7), ("7-day", 10.0)]);
    let whole = CLAUDE.replace("percent_precise", "x");
    let l = parse_claude(CLAUDE_WHO, &whole).unwrap().1.unwrap();
    assert_eq!((l.len(), l[0].used), (3, 24.0));
    // many limits: bounded
    let one = r#"{"kind":"new","percent":1}"#;
    let many = CLAUDE.replace(
        r#""limits":["#,
        &format!(r#""limits":[{}"#, format!("{one},").repeat(50)),
    );
    let l = parse_claude(CLAUDE_WHO, &many).unwrap().1.unwrap();
    assert_eq!((l.len(), l[0].name.as_str()), (MAX_WINDOWS, "Limit"));
}

#[test]
fn claude_tells_who_has_no_limits() {
    let out = Some((Who::Nobody, Err(Problem::SignIn)));
    assert_eq!(parse_claude(CLAUDE_NOBODY, CLAUDE_EMPTY), out);
    // an address alone, or limits without one
    assert_eq!(parse_claude(CLAUDE_WHO, CLAUDE_EMPTY), out);
    assert_eq!(parse_claude(CLAUDE_NOBODY, CLAUDE), out);
    let me = Who::Email("user@example.com".into());
    let no_plan = CLAUDE_EMPTY.replace(
        r#""subscription_type":null"#,
        r#""subscription_type":"api""#,
    );
    assert_eq!(
        parse_claude(CLAUDE_WHO, &no_plan),
        Some((me.clone(), Err(Problem::NoPlan)))
    );
    // it has limits and could not ask for them
    let offline = CLAUDE_EMPTY.replace("false", "true");
    assert_eq!(
        parse_claude(CLAUDE_WHO, &offline),
        Some((me, Err(Problem::NoAnswer)))
    );
    for bad in [
        "",
        "null",
        "[]",
        "{",
        "hello",
        r#"{"response":{"subtype":"error"}}"#,
    ] {
        assert_eq!(parse_claude(CLAUDE_WHO, bad), None, "{bad}");
        assert_eq!(parse_claude(bad, CLAUDE), None, "{bad}");
    }
    let big = CLAUDE.replace("\"max\"", &format!("\"{}\"", "a".repeat(MAX_ANSWER)));
    assert_eq!(parse_claude(CLAUDE_WHO, &big), None);
}

#[test]
fn codex_tells_the_plan_and_single_models() {
    let l = parse_codex_limits(CODEX).unwrap();
    let names: Vec<_> = l.iter().map(|w| (w.name.as_str(), w.used)).collect();
    assert_eq!(names, [("5-hour", 0.0), ("7-day", 2.0)]);
    assert_eq!(l[0].resets_at, Some(1_798_288_495));
    let me = Who::Email("user@example.com".into());
    assert!(parse_codex_account(CODEX_WHO) == Some(me));
    let out = r#"{"account":null,"requiresOpenaiAuth":true}"#;
    assert_eq!(parse_codex_account(out), Some(Who::Nobody));
    let key = r#"{"account":{"type":"apiKey"}}"#;
    assert_eq!(parse_codex_account(key), Some(Who::ApiKey));
    let two = r#"{"rateLimits":{"limitId":"codex","primary":{"usedPercent":5,"windowDurationMins":null,"resetsAt":null},"secondary":null},"rateLimitsByLimitId":{"codex":{},"mini":{"limitName":"Mini\u001b[31m","primary":{"usedPercent":140,"windowDurationMins":60}}}}"#;
    let two = parse_codex_limits(two).unwrap();
    assert_eq!((two[0].name.as_str(), two[0].minutes), ("Limit", None));
    assert_eq!(
        (two[1].name.as_str(), two[1].used),
        ("Mini[31m 1-hour", 100.0)
    );
    assert_eq!(parse_codex_limits(r#"{"id":3,"error":{"code":1}}"#), None);
    // many limits: bounded
    let many: Vec<String> = (0..50)
        .map(|i| format!(r#""m{i}":{{"primary":{{"usedPercent":1}}}}"#))
        .collect();
    let many = format!(
        r#"{{"rateLimits":{{}},"rateLimitsByLimitId":{{{}}}}}"#,
        many.join(",")
    );
    assert_eq!(parse_codex_limits(&many).unwrap().len(), MAX_WINDOWS);
}

#[test]
fn antigravity_tells_what_is_left() {
    let l = parse_antigravity(AGY).unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!((l[0].name.as_str(), l[0].minutes), ("7-day", Some(10080)));
    // as its own text says: 84% remaining
    assert_eq!(
        texts(Percent::Left, Reset::Date).percent(&l[0], NOW),
        "84% left"
    );
    assert_eq!(l[0].resets_at, parse_time("2027-01-01T13:46:03Z"));
    let two = AGY.replace(r#""groups":["#, r#""groups":[{"name":"Other Models","buckets":[{"window":"weekly","remaining_fraction":0.1}]},"#);
    let two = parse_antigravity(&two).unwrap();
    assert_eq!(two[0].name, "Other 7-day");
    assert_eq!(two[0].percent(NOW), 90, "0.1 left is 90% used");
    assert_eq!(two[1].name, "Gemini 7-day");
    assert_eq!(parse_antigravity(r#"{"status":"ERROR"}"#), None);
}

#[test]
fn opencode_has_three_meters() {
    let text = r#"{"rolling":{"status":"ok","percent":30,"resetsAt":"2026-12-26T12:30:00.000Z"},"weekly":{"status":"rate-limited","resetsAt":"2026-12-28T00:00:00Z"},"monthly":{"status":"ok","percent":50,"resetsAt":"2027-01-11T00:00:00Z"}}"#;
    let l = parse_opencode(text).unwrap();
    let got: Vec<_> = l.iter().map(|w| (w.name.as_str(), w.used)).collect();
    assert_eq!(got, [("5-hour", 30.0), ("7-day", 100.0), ("Monthly", 50.0)]);
    assert_eq!(l[0].resets_at, parse_time("2026-12-26T12:30:00Z"));
    assert_eq!(parse_opencode(r#"{"type":"error"}"#), None);
}

#[test]
fn times_are_read_with_their_offset() {
    assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_time("2026-12-26T09:41:00Z"), Some(NOW));
    assert_eq!(parse_time("2026-12-26T11:41:00.25+02:00"), Some(NOW));
    assert_eq!(parse_time("2024-02-29T00:00:00Z"), Some(1_709_164_800));
    for bad in [
        "",
        "soon",
        "2026-13-01T00:00:00Z",
        "2026-12-26T09:41:00",
        "2026-12-26T09:41:00é",
    ] {
        assert_eq!(parse_time(bad), None, "{bad}");
    }
}

#[test]
fn percentages_round_down_and_add_up() {
    let (used, left) = (T(), texts(Percent::Left, Reset::Date));
    for (p, u, l) in [
        (0.0, "0% used", "100% left"),
        (0.4, "0% used", "100% left"),
        (89.6, "89% used", "11% left"),
        (99.6, "99% used", "1% left"),
        (100.0, "100% used", "0% left"),
        (140.0, "100% used", "0% left"),
        (f64::NAN, "0% used", "100% left"),
    ] {
        let w = five(p, HOUR);
        assert_eq!(
            (used.percent(&w, NOW), left.percent(&w, NOW)),
            (u.into(), l.into())
        );
    }
    // it was reset meanwhile
    assert_eq!(used.percent(&five(95.0, 0), NOW), "0% used");
}

#[test]
fn reset_times_read_as_the_board() {
    let (date, left) = (T(), texts(Percent::Used, Reset::Left));
    for (secs, d, l) in [
        (99 * 60, "resets 11:20", "resets in 1 h 39 min"),
        (30, "resets 09:41", "resets in 1 min"),
        (DAY, "resets Dec 27, 09:41", "resets in 1 d 0 h"),
        (
            6 * DAY + 3 * HOUR,
            "resets Jan 1, 12:41",
            "resets in 6 d 3 h",
        ),
        (0, "has reset", "has reset"),
    ] {
        let w = five(10.0, secs);
        assert_eq!(
            (date.reset(&w, NOW), left.reset(&w, NOW)),
            (d.into(), l.into())
        );
    }
    let none = Window {
        resets_at: None,
        ..five(10.0, 0)
    };
    assert_eq!(date.reset(&none, NOW), "");
    assert_eq!(age_text(NOW - 125, NOW), "2 min ago");
    assert_eq!(age_text(NOW - 3 * HOUR, NOW), "3 h ago");
    assert_eq!(
        (age_text(NOW, NOW), age_text(0, NOW)),
        ("just now".into(), String::new())
    );
}

#[test]
fn a_limit_that_runs_out_early_says_when() {
    // 58% used, 96 of 300 minutes over: out after 69.5 more minutes
    let w = five(58.0, 204 * 60);
    assert_eq!(
        T().runs_out(&w, NOW).unwrap(),
        "Runs out at 10:50, 2 h 14 min early"
    );
    assert_eq!(
        texts(Percent::Left, Reset::Left).runs_out(&w, NOW).unwrap(),
        "Runs out in 1 h 9 min, 2 h 14 min early"
    );
    assert!((T().pace(&w, NOW).unwrap() - 0.32).abs() < 1e-9);
    let mut off = T();
    off.display.pacing = false;
    assert_eq!((off.runs_out(&w, NOW), off.pace(&w, NOW)), (None, None));
    // on another day
    let week = w_week(80.0, 4 * DAY);
    assert_eq!(
        T().runs_out(&week, NOW).unwrap(),
        "Runs out Dec 27, 03:41, 3 d 6 h early"
    );
}

fn w_week(used: f64, left: u64) -> Window {
    w("7-day", 10080, used, left)
}

#[test]
fn pacing_keeps_quiet_without_a_reason() {
    let all = 300 * 60;
    let out = |w: &Window| w.runs_out(NOW);
    // just started: 1% of 5 hours is 180 s
    assert_eq!(five(50.0, all - 179).elapsed(NOW), None);
    assert_eq!(out(&five(50.0, all - 179)), None);
    assert!(out(&five(50.0, all - 180)).is_some());
    // below 5%, although it is early
    assert_eq!(out(&five(4.9, all - 400)), None);
    assert!(out(&five(5.0, all - 400)).is_some());
    // even use, and used up already
    assert_eq!(out(&five(50.0, all / 2)), None);
    assert_eq!(out(&five(100.0, all / 2)), None);
    // no length, no reset time, a reset further away than its length
    let no_length = Window {
        minutes: None,
        ..five(80.0, HOUR)
    };
    let no_reset = Window {
        resets_at: None,
        ..five(80.0, HOUR)
    };
    for w in [no_length, no_reset, five(80.0, 2 * all), five(80.0, 0)] {
        assert_eq!((w.elapsed(NOW), out(&w)), (None, None), "{w:?}");
    }
}

#[test]
fn the_hover_names_the_fullest_limit() {
    let a = account("a", Provider::Claude, "work@example.com");
    let b = account("b", Provider::Claude, "me@example.com");
    let ra = read(vec![five(62.0, 99 * 60), w_week(41.0, 3 * DAY)], None);
    let rb = read(vec![w_week(73.0, DAY + 8 * HOUR + 19 * 60)], None);
    let hover = |all: &[(&Account, &Reading)]| T().hover(all.iter().copied(), NOW);
    assert_eq!(
        hover(&[(&a, &ra), (&b, &rb)]),
        "Claude me@example.com: 7-day 73% used, resets Dec 27, 18:00"
    );
    // a tie: the first one
    let same = read(vec![five(73.0, 99 * 60)], None);
    assert!(hover(&[(&a, &same), (&b, &rb)]).starts_with("Claude work@example.com: 5-hour 73%"));
    // it reset meanwhile
    let old = read(vec![five(99.0, 0)], None);
    assert!(hover(&[(&a, &old), (&b, &rb)]).starts_with("Claude me@example.com"));
    // an expired sign-in, unless a limit is nearly used up
    let gone = read(vec![], Some(Problem::SignIn));
    assert_eq!(
        hover(&[(&b, &rb), (&a, &gone)]),
        "Claude work@example.com: sign-in has expired"
    );
    let near = read(vec![five(92.0, 99 * 60)], None);
    assert_eq!(
        hover(&[(&a, &gone), (&b, &near)]),
        "Claude me@example.com: 5-hour 92% used, resets 11:20"
    );
    assert_eq!(hover(&[]), "No accounts yet");
    assert_eq!(
        hover(&[(&a, &read(vec![], Some(Problem::NoAnswer)))]),
        "No answer yet"
    );
    assert_eq!(
        hover(&[(&a, &read(vec![], Some(Problem::NoPlan)))]),
        "No limits yet"
    );
}

#[test]
fn the_dot_warns_at_90_or_an_expired_sign_in_only() {
    let dot = |r: Reading| warns([&Reading::default(), &r], NOW);
    assert!(!dot(read(vec![five(89.6, HOUR)], None)));
    assert!(dot(read(vec![five(90.0, HOUR)], None)));
    assert!(!dot(read(vec![five(97.0, 0)], None)), "it was reset");
    assert!(dot(read(vec![], Some(Problem::SignIn))));
    for p in [Problem::NoAnswer, Problem::NoPlan, Problem::Missing] {
        assert!(!dot(read(vec![five(12.0, HOUR)], Some(p))));
    }
    assert!(!warns([], NOW));
}

#[test]
fn a_limit_is_told_once_until_it_resets() {
    let dir = scratch("told");
    let a = account("a", Provider::Claude, "work@example.com");
    let mut told = Told::load(&dir);
    let r = |used, left| read(vec![five(used, left), w_week(30.0, 3 * DAY)], None);
    assert!(told.due(&a, &r(89.9, 99 * 60), T(), NOW).is_empty());
    let n = told.due(&a, &r(90.0, 99 * 60), T(), NOW);
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].title, "Claude: 90% of the 5-hour limit used");
    assert_eq!(n[0].body, "work@example.com · resets at 11:20");
    let kept = told.clone();
    Told::change(&dir, |t| *t = kept).unwrap();
    // a restart, and its reset time counted anew by some seconds
    let mut told = Told::load(&dir);
    assert!(told.due(&a, &r(97.0, 99 * 60 + 5), T(), NOW).is_empty());
    // (also in the seconds between the two)
    let between = NOW + 99 * 60 + 2;
    assert!(told.due(&a, &r(97.0, 99 * 60 + 5), T(), between).is_empty());
    // the second limit is one of its own
    let both = read(vec![five(97.0, 99 * 60), w_week(91.0, 3 * DAY)], None);
    let n = told.due(&a, &both, T(), NOW + 60);
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].body, "work@example.com · resets Dec 29, 09:41");
    // the next five hours
    let later = NOW + 100 * 60;
    let next = read(vec![five(95.0, 100 * 60 + 4 * HOUR)], None);
    assert_eq!(told.due(&a, &next, T(), later).len(), 1);
    // another account with the same limit
    let b = account("b", Provider::Claude, "me@example.com");
    assert_eq!(told.due(&b, &r(95.0, HOUR), T(), NOW).len(), 1);
    // without a reset time: again once it was below 90%
    let bare = |used| {
        let w = Window {
            resets_at: None,
            ..five(used, 0)
        };
        read(vec![w], None)
    };
    let c = account("c", Provider::Antigravity, "");
    assert_eq!(told.due(&c, &bare(95.0), T(), NOW)[0].body, "");
    assert!(told.due(&c, &bare(96.0), T(), NOW).is_empty());
    assert!(told.due(&c, &bare(3.0), T(), NOW).is_empty());
    assert_eq!(told.due(&c, &bare(95.0), T(), NOW).len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn accounts_keep_their_order_and_are_added_once() {
    let dir = scratch("order");
    let (mut all, damaged) = Accounts::load(&dir);
    assert!(!damaged && all.list().is_empty());
    for (i, p) in Provider::ALL.into_iter().enumerate() {
        let id = all.new_id(p, 7);
        assert!(valid_id(&id), "{id}");
        all.add(account(&id, p, &format!("u{i}@example.com")))
            .unwrap();
    }
    // the same person at another plan is fine, the same one twice is not
    let again = account("x", Provider::Claude, "U0@example.com");
    assert_eq!(
        all.add(again).unwrap_err(),
        "U0@example.com is already in the list."
    );
    all.add(account("y", Provider::ChatGpt, "u0@example.com"))
        .unwrap();
    assert_eq!(all.new_id(Provider::Claude, 7), "claude-8", "7 is taken");
    all.move_to("y", 0);
    all.move_to("claude-7", 99);
    all.save(&dir).unwrap();
    let ids = |a: &Accounts| a.list().iter().map(|a| a.id.clone()).collect::<Vec<_>>();
    let order = ["y", "chatgpt-7", "opencode-7", "antigravity-7", "claude-7"];
    assert_eq!(ids(&all), order);
    assert_eq!(ids(&Accounts::load(&dir).0), order);
    #[cfg(unix)]
    {
        let mode = |p: &Path| crate::sys::mode(&std::fs::metadata(p).unwrap()) & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("accounts.json")), 0o600);
    }
    let mut full = Accounts::default();
    for i in 0..MAX_ACCOUNTS {
        full.add(account(
            &format!("a{i}"),
            Provider::Claude,
            &format!("{i}@example.com"),
        ))
        .unwrap();
    }
    assert_eq!(
        full.add(account("z", Provider::Claude, "z@example.com"))
            .unwrap_err(),
        "The list is full: it holds 100 accounts."
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_damaged_accounts_file_is_kept_beside() {
    let dir = scratch("bad");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("accounts.json");
    std::fs::write(&path, "{\"version\":1,\"acc").unwrap();
    let (all, damaged) = Accounts::load(&dir);
    assert!(damaged && all.list().is_empty());
    assert!(!path.exists());
    assert_eq!(
        std::fs::read_to_string(dir.join("accounts.json.bad")).unwrap(),
        "{\"version\":1,\"acc"
    );
    // entries of a newer Rift, one that names a file elsewhere, one twice
    let mixed = r#"{"version":2,"accounts":[{"id":"n","provider":"newone","who":"n"},{"id":"../x","provider":"claude","who":"p"},{"id":"a","provider":"claude","who":"a@example.com"},{"id":"a","provider":"claude","who":"b@example.com"}]}"#;
    std::fs::write(&path, mixed).unwrap();
    let (all, damaged) = Accounts::load(&dir);
    assert!(!damaged);
    assert_eq!(all.list().len(), 1);
    all.save(&dir).unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().contains("newone"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_reading_survives_and_a_broken_one_is_none() {
    let dir = scratch("reading");
    let r = read(vec![five(12.5, HOUR)], Some(Problem::NoAnswer));
    save_reading(&dir, "a", &r).unwrap();
    assert_eq!(load_reading(&dir, "a"), r);
    std::fs::write(dir.join("reading-a.json"), "[1").unwrap();
    assert_eq!(load_reading(&dir, "a"), Reading::default());
    assert_eq!(load_reading(&dir, "../a"), Reading::default());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_address_never_reaches_a_debug_text() {
    let a = account("a", Provider::Claude, "work@example.com");
    let mut told = Told::default();
    let n = told.due(&a, &read(vec![five(95.0, HOUR)], None), T(), NOW);
    let all = format!("{a:?} {n:?} {:?}", Who::Email("work@example.com".into()));
    assert!(!all.contains("example.com"), "{all}");
}

/// A name that turns the text around it, and a time no calendar has.
#[test]
fn odd_names_and_times_of_a_tool_are_left_out() {
    let odd = CODEX_WHO.replace("user@", "\u{202e}us\u{2066}er\u{2028}@");
    let me = Who::Email("user@example.com".into());
    assert!(parse_codex_account(&odd) == Some(me));
    for at in [
        "1e300",
        "18446744073709551615",
        "300000000000000",
        "-5",
        "0",
    ] {
        let far = CODEX.replace("1798288495", at);
        let l = parse_codex_limits(&far).unwrap();
        assert_eq!(l[0].resets_at, None, "{at}");
        assert_eq!(l[1].resets_at, Some(1_798_847_906));
    }
    // (in a file of ours too: the text is odd, and nothing breaks)
    for secs in [253_402_300_799, 1 << 55, i64::MAX as u64, u64::MAX] {
        LocalTime::at_unix(secs).time24();
    }
}
