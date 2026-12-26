//! Settings › AI limits: how the limits are written, and the accounts they
//! are read from (add, order, sign in again, remove).
use super::*;
use crate::state::AccountOp;
use crate::views::ai_limits::again_label;
use rift_core::ai_limits::{Account, Percent, Provider, Reset};

/// An account as the page lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub account: Account,
    /// Only a new sign-in brings its limits back.
    pub expired: bool,
}

pub(super) fn page(form: &mut Form, config: &Config, state: &SettingsState) {
    let d = &config.ai_limits;
    form.group("Display");
    let y = form.y;
    let active = usize::from(d.percent == Percent::Left);
    form.segment(
        y,
        "Percentages",
        &["Used", "Left"],
        active,
        "ai_limits.percent",
    );
    let y = form.y;
    let active = usize::from(d.reset == Reset::Left);
    form.segment(
        y,
        "Reset times",
        &["Date and time", "Time left"],
        active,
        "ai_limits.reset",
    );
    let y = form.y;
    form.toggle_desc(
        y,
        "Pacing",
        "Marks where even use would be now, and says when a limit runs out early",
        d.pacing,
        "ai_limits.pacing",
    );

    form.group("Accounts");
    let rows = &state.ai_accounts;
    let y = form.y;
    let add = crate::views::ai_limits::ADD_LABEL;
    let bw = form.button_w(add);
    form.reserve = bw + 40.0;
    form.label(
        match rows.is_empty() {
            _ if !form.filter.is_empty() => "Add an account",
            true => "No accounts yet",
            false => "New account",
        },
        y,
    );
    form.button(
        form.right() - bw,
        y + (ROW_H - CONTROL_H) / 2.0,
        add,
        ButtonKind::Secondary,
        ClickTarget::AiAccountAdd,
        "Add an account".into(),
    );
    let drag = state.account_drag.filter(|d| d.live);
    for (i, r) in rows.iter().enumerate() {
        if drag.is_some_and(|d| d.to == i && d.moves()) {
            drop_caret(form);
        }
        account_row(form, i, rows.len(), r, drag.is_some_and(|d| d.from == i));
    }
    if drag.is_some_and(|d| d.to >= rows.len() && d.moves()) {
        drop_caret(form);
    }
}

fn account_row(form: &mut Form, i: usize, n: usize, r: &Row, dragged: bool) {
    let y = form.y;
    let a = &r.account;
    let label = a.label();
    let remove_w = form.button_w("Remove…");
    // an account with a key gets a new key, the others a new sign-in
    let again = again_label(a.provider);
    let again_text = format!("{again}…");
    let again_w = form.button_w(&again_text);
    let why = match a.provider {
        Provider::OpenCode => "key not accepted",
        _ => "sign-in expired",
    };
    form.reserve = remove_w + if r.expired { again_w + 8.0 } else { 0.0 } + 40.0;
    let detail = match (r.expired, a.who.is_empty()) {
        (false, _) => a.who.clone(),
        (true, true) => "Sign-in expired".into(),
        (true, false) => format!("{} · {why}", a.who),
    };
    // the name sits right of the grip; found by its address too
    let searched = !form.filter.is_empty();
    form.x += GRIP_W;
    form.card_w -= GRIP_W;
    if r.expired {
        form.desc_ink = Some(form.theme.warning);
    }
    form.label_desc(
        if searched { &label } else { a.provider.name() },
        &detail,
        y,
    );
    form.x -= GRIP_W;
    form.card_w += GRIP_W;
    if form.hidden {
        return;
    }
    let row = [form.x, y, form.card_w, ROW_H];
    grip_row(form, row, dragged);
    let by = y + (ROW_H - CONTROL_H) / 2.0;
    let mut bx = form.right() - remove_w;
    form.button(
        bx,
        by,
        "Remove…",
        ButtonKind::Secondary,
        ClickTarget::AiAccount(i, AccountOp::Remove),
        format!("Remove {label}"),
    );
    if r.expired {
        bx -= again_w + 8.0;
        form.button(
            bx,
            by,
            &again_text,
            ButtonKind::Secondary,
            ClickTarget::AiAccount(i, AccountOp::Again),
            format!("{again}, {label}"),
        );
    }
    // after the buttons, so a click finds them first
    form.push_hit(row, ClickTarget::AiAccountRow(i));
    form.name_last(format!(
        "{label}, {} of {n}{}. {MOVE_HINT}",
        i + 1,
        if r.expired {
            format!(", {why}")
        } else {
            String::new()
        },
    ));
}
