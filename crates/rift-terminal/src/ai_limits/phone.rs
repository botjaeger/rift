//! What the phones get: the accounts and the notices as `rift-remote` sends
//! them, in this computer's words (its `[ai_limits]` settings).

use super::Entry;
use rift_core::ai_limits::{Display, Notice, Problem, Texts, age_text};
use rift_remote::AiLimitAlert;
use rift_remote::protocol::{AiAccount, AiLimit};

pub fn accounts(entries: &[Entry], display: Display, now: u64) -> Vec<AiAccount> {
    let texts = Texts::new(display);
    let some = |s: String| Some(s).filter(|s| !s.is_empty());
    let account = |e: &Entry| {
        let sign_in = e.reading.problem == Some(Problem::SignIn);
        // (an account that must sign in has no numbers of its own any more)
        let windows = e.reading.windows.iter().filter(|_| !sign_in);
        AiAccount {
            name: e.account.provider.name().into(),
            who: e.account.who.clone(),
            age: some(age_text(e.reading.at, now)),
            rows: windows
                .map(|w| AiLimit {
                    name: w.name.clone(),
                    used: w.used_at(now) / 100.0,
                    pace: texts.pace(w, now),
                    percent: texts.percent(w, now),
                    reset: some(texts.reset(w, now)),
                    runs_out: texts.runs_out(w, now),
                    near: w.near(now),
                })
                .collect(),
            note: e.sentence(),
            sign_in,
        }
    };
    entries.iter().map(account).collect()
}

/// `Claude: 90% of the 5-hour limit`, `user@example.com · resets at 11:20`
pub fn alert(n: &Notice) -> AiLimitAlert {
    AiLimitAlert {
        title: n.title.strip_suffix(" used").unwrap_or(&n.title).into(),
        text: n.body.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rift_core::ai_limits::{Account, Percent, Provider, Reading, Window};

    const NOW: u64 = 1_000_000;

    fn entry(problem: Option<Problem>, at: u64, windows: Vec<Window>) -> Entry {
        Entry {
            account: Account {
                id: "a".into(),
                provider: Provider::ChatGpt,
                who: "user@example.com".into(),
                home: None,
            },
            reading: Reading {
                at,
                windows,
                problem,
            },
        }
    }

    fn five(used: f64) -> Window {
        Window {
            name: "5-hour".into(),
            minutes: Some(300),
            used,
            resets_at: Some(NOW + 3 * 3600),
        }
    }

    #[test]
    fn every_state_of_an_account_reaches_the_phone() {
        let one = |e: Entry, d: Display| accounts(&[e], d, NOW).remove(0);
        let a = one(entry(None, NOW - 120, vec![five(62.0)]), Display::default());
        assert_eq!(
            (a.name.as_str(), a.who.as_str()),
            ("ChatGPT", "user@example.com")
        );
        assert_eq!(a.age.as_deref(), Some("2 min ago"));
        assert_eq!((a.note, a.sign_in), (None, false));
        let w = &a.rows[0];
        assert_eq!(
            (w.name.as_str(), w.percent.as_str()),
            ("5-hour", "62% used")
        );
        assert!((w.used - 0.62).abs() < 1e-9 && !w.near);
        assert!((w.pace.unwrap() - 0.4).abs() < 1e-9);
        assert!(w.reset.as_ref().unwrap().starts_with("resets "));
        assert!(w.runs_out.as_ref().unwrap().starts_with("Runs out "));

        // what is left, without pacing: the bar keeps the used share
        let d = Display {
            percent: Percent::Left,
            pacing: false,
            ..Display::default()
        };
        let bare = Window {
            resets_at: None,
            ..five(92.0)
        };
        let w = one(entry(None, NOW, vec![bare]), d).rows.remove(0);
        assert_eq!(w.percent, "8% left");
        assert!((w.used - 0.92).abs() < 1e-9 && w.near);
        assert_eq!((w.pace, w.reset, w.runs_out), (None, None, None));

        let a = one(entry(Some(Problem::SignIn), 1, vec![five(9.0)]), d);
        assert!(a.sign_in && a.rows.is_empty());
        assert_eq!(a.note.as_deref(), Some("The sign-in has expired."));
        // no answer: the numbers of before, with the reason
        let a = one(entry(Some(Problem::NoAnswer), 1, vec![five(9.0)]), d);
        assert!(!a.sign_in && a.rows.len() == 1);
        assert!(a.note.unwrap().contains("did not answer"));
        // never read
        let a = one(entry(None, 0, Vec::new()), d);
        assert_eq!((a.age, a.note.as_deref()), (None, Some("No limits yet.")));
        for p in [Problem::Missing, Problem::TooOld, Problem::NoPlan] {
            let a = one(entry(Some(p), 1, Vec::new()), d);
            assert_eq!(a.note, Some(p.text(Provider::ChatGpt)));
            assert!(!a.sign_in);
        }
        assert!(accounts(&[], d, NOW).is_empty());
    }
}
