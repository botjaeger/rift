//! Compare two finished blocks: a pane over the panes' area with both
//! commands, exit codes, durations and directories, and a plain-text line
//! diff of their outputs side by side (the first left, the second right;
//! a line only in one side is washed red on the left, green on the right).
//! Opens from a two-block selection's menu ("Compare outputs") or a block's
//! "Compare with previous run" (the newest earlier finished block of this
//! pane with the same exact command in the same local directory).
//!
//! The outputs are snapshotted on the UI thread under the session's locks,
//! each cut at [`MAX_BYTES`] and [`MAX_LINES`]; the diff runs on a worker
//! thread, bounded in edits ([`MAX_EDITS`]) and time ([`DEADLINE`]). A
//! result for an older comparison (the modal closed, another opened) is
//! dropped. Anything incomplete says so: rows gone from scrollback, output
//! cut at a bound, or a diff that gave up. Comparing never runs anything.

use std::time::{Duration, Instant, SystemTime};

use rift_core::{BlockId, Color, Theme};
use rift_renderer::glyphon::{Attrs, Buffer, Family, Metrics, Shaping, TextBounds, Weight};
use rift_renderer::{FONT_SANS, Layer, TextEngine, mono_family};

use crate::views::components as ui;
use crate::views::icons::Icon;

/// Most output bytes read per block.
pub const MAX_BYTES: usize = 4 * 1024 * 1024;
/// Most output lines compared per block.
pub const MAX_LINES: usize = 20_000;
/// Most line edits the diff looks for before it shows the changed region
/// whole (bounds its time and memory: O(edits²)).
pub const MAX_EDITS: usize = 2_000;
/// Longest the diff may run.
pub const DEADLINE: Duration = Duration::from_secs(2);
/// Characters a diff row shows before it is cut with `…`.
const ROW_CHARS: usize = 400;

/// One compared block: what it ran, how it ended, and its output snapshot.
#[derive(Debug, Clone, Default)]
pub struct Side {
    pub block: BlockId,
    pub command: String,
    pub exit: Option<i32>,
    pub duration: Option<Duration>,
    pub cwd: Option<String>,
    /// `cwd` is on another host (ssh).
    pub remote: bool,
    /// Replayed from a saved transcript (a previous session).
    pub restored: bool,
    pub finished: Option<SystemTime>,
    pub output: super::terminal::OutputSnapshot,
    /// The block had no output rows at all.
    pub no_output: bool,
}

impl Side {
    /// `exit 0 · 1.20s · ~/proj · 3 min ago · restored`
    pub fn meta(&self, now: SystemTime) -> String {
        let mut parts = vec![match self.exit {
            Some(c) => format!("exit {c}"),
            None => "exit unknown".to_string(),
        }];
        if let Some(d) = self.duration {
            parts.push(super::terminal::format_duration(d));
        }
        if let Some(cwd) = &self.cwd {
            let dir = super::editor::shorten_home(cwd);
            parts.push(if self.remote {
                format!("{dir} (remote host)")
            } else {
                dir
            });
        }
        if let Some(t) = self.finished {
            parts.push(super::history::age(t, now));
        }
        if self.restored {
            parts.push("restored".into());
        }
        parts.join(" · ")
    }

    /// What is missing from this side's output, if anything.
    pub fn gap(&self) -> Option<String> {
        let o = &self.output;
        if !self.no_output && o.total_rows > 0 && o.trimmed_rows >= o.total_rows {
            return Some("output unavailable (trimmed from scrollback)".into());
        }
        let mut gaps = Vec::new();
        if o.trimmed_rows > 0 {
            gaps.push(format!(
                "first {} rows trimmed from scrollback",
                o.trimmed_rows
            ));
        }
        if o.truncated {
            gaps.push(format!(
                "cut at {MAX_LINES} lines / {} MB",
                MAX_BYTES / (1024 * 1024)
            ));
        }
        (!gaps.is_empty()).then(|| gaps.join(", "))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Same,
    /// Only in the first block's output.
    Del,
    /// Only in the second block's output.
    Ins,
}

#[derive(Debug, Default, Clone)]
pub struct DiffResult {
    pub lines: Vec<(Op, String)>,
    pub added: usize,
    pub removed: usize,
    /// The edit or time bound was reached: the changed region shows whole
    /// (every line removed, then every line added).
    pub gave_up: bool,
    /// A side had more than [`MAX_LINES`] lines: the rest is not compared.
    pub lines_cut: bool,
}

impl DiffResult {
    pub fn equal(&self) -> bool {
        self.added == 0 && self.removed == 0
    }
}

/// Bounds of one diff.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_lines: usize,
    pub max_edits: usize,
    pub deadline: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_lines: MAX_LINES,
            max_edits: MAX_EDITS,
            deadline: DEADLINE,
        }
    }
}

/// Lines of `text` (no final empty line for a final newline).
fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.strip_suffix('\n')
        .unwrap_or(text)
        .split('\n')
        .collect()
}

/// Line diff of `a` → `b` (Myers), within `limits`.
pub fn diff(a: &str, b: &str, limits: Limits) -> DiffResult {
    let mut a = split_lines(a);
    let mut b = split_lines(b);
    let lines_cut = a.len() > limits.max_lines || b.len() > limits.max_lines;
    a.truncate(limits.max_lines);
    b.truncate(limits.max_lines);
    let mut out = DiffResult {
        lines_cut,
        ..DiffResult::default()
    };
    // the common head and tail need no search
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    for l in &a[..head] {
        out.lines.push((Op::Same, l.to_string()));
    }
    let (ma, mb) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    // lines as ids: equal lines compare as integers
    let mut ids = std::collections::HashMap::new();
    let mut id = |l: &str| {
        let n = ids.len() as u32;
        *ids.entry(l.to_string()).or_insert(n)
    };
    let ia: Vec<u32> = ma.iter().map(|l| id(l)).collect();
    let ib: Vec<u32> = mb.iter().map(|l| id(l)).collect();
    match myers(&ia, &ib, limits.max_edits, Instant::now() + limits.deadline) {
        Some(ops) => {
            let (mut x, mut y) = (0, 0);
            for op in ops {
                match op {
                    Op::Same => {
                        out.lines.push((Op::Same, ma[x].to_string()));
                        x += 1;
                        y += 1;
                    }
                    Op::Del => {
                        out.lines.push((Op::Del, ma[x].to_string()));
                        x += 1;
                    }
                    Op::Ins => {
                        out.lines.push((Op::Ins, mb[y].to_string()));
                        y += 1;
                    }
                }
            }
        }
        None => {
            out.gave_up = true;
            out.lines
                .extend(ma.iter().map(|l| (Op::Del, l.to_string())));
            out.lines
                .extend(mb.iter().map(|l| (Op::Ins, l.to_string())));
        }
    }
    for l in &a[a.len() - tail..] {
        out.lines.push((Op::Same, l.to_string()));
    }
    out.added = out.lines.iter().filter(|l| l.0 == Op::Ins).count();
    out.removed = out.lines.iter().filter(|l| l.0 == Op::Del).count();
    out
}

/// Shortest edit script from `a` to `b` (Myers' O((N+M)·D) greedy search
/// with its trace kept for the walk back), or `None` past `max_edits`
/// edits or `deadline`.
fn myers(a: &[u32], b: &[u32], max_edits: usize, deadline: Instant) -> Option<Vec<Op>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = (n + m) as usize;
    let off = max as isize + 1;
    let mut v = vec![0isize; 2 * max + 3];
    // trace[d] = v for k in -d-1 ..= d+1 before step d
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut found = None;
    'search: for d in 0..=max as isize {
        if d as usize > max_edits || Instant::now() > deadline {
            return None;
        }
        trace.push(v[(off - d - 1) as usize..=(off + d + 1) as usize].to_vec());
        let mut k = -d;
        while k <= d {
            let i = (off + k) as usize;
            let mut x = if k == -d || (k != d && v[i - 1] < v[i + 1]) {
                v[i + 1]
            } else {
                v[i - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[i] = x;
            if x >= n && y >= m {
                found = Some(d);
                break 'search;
            }
            k += 2;
        }
    }
    let found = found?;
    // walk back from (n, m)
    let mut ops = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (0..=found).rev() {
        let t = &trace[d as usize];
        let at = |k: isize| t[(k + d + 1) as usize];
        let k = x - y;
        let prev_k = if k == -d || (k != d && at(k - 1) < at(k + 1)) {
            k + 1
        } else {
            k - 1
        };
        let prev_x = at(prev_k);
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            ops.push(Op::Same);
            x -= 1;
            y -= 1;
        }
        if d > 0 {
            ops.push(if x == prev_x { Op::Ins } else { Op::Del });
        }
        x = prev_x;
        y = prev_y;
    }
    ops.reverse();
    Some(ops)
}

#[derive(Debug, Default)]
pub enum Phase {
    #[default]
    Loading,
    Ready(Box<DiffResult>),
}

#[derive(Default)]
pub struct CompareState {
    pub open: bool,
    /// Tells this comparison's result from older ones (unique per process).
    pub generation: u64,
    /// First (older, `-`) and second (`+`) block.
    pub a: Side,
    pub b: Side,
    /// How the first block was picked ("previous run of the same command").
    pub baseline: Option<String>,
    pub phase: Phase,
    /// Diff rows scrolled past the top.
    pub scroll: usize,
    /// Rows the body showed last frame.
    pub view_rows: usize,
}

impl CompareState {
    /// Open on `a` and `b` and diff them on a worker; `deliver` gets the
    /// result with this comparison's generation.
    pub fn start(
        &mut self,
        a: Side,
        b: Side,
        baseline: Option<String>,
        deliver: impl FnOnce(u64, DiffResult) + Send + 'static,
    ) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let generation = NEXT.fetch_add(1, Ordering::Relaxed);
        let (ta, tb) = (a.output.text.clone(), b.output.text.clone());
        *self = CompareState {
            open: true,
            generation,
            a,
            b,
            baseline,
            phase: Phase::Loading,
            ..CompareState::default()
        };
        let spawned = std::thread::Builder::new()
            .name("compare-diff".into())
            .spawn(move || {
                let started = Instant::now();
                let result = diff(&ta, &tb, Limits::default());
                log::info!(
                    "compare: diff of {} rows took {:?} (gave up: {})",
                    result.lines.len(),
                    started.elapsed(),
                    result.gave_up
                );
                deliver(generation, result)
            });
        if let Err(e) = spawned {
            log::warn!("compare: no worker thread: {e}");
        }
    }

    /// Take the worker's result when it is this comparison's.
    pub fn accept(&mut self, generation: u64, result: DiffResult) -> bool {
        if !self.open || generation != self.generation {
            return false;
        }
        self.phase = Phase::Ready(Box::new(result));
        true
    }

    pub fn close(&mut self) {
        *self = CompareState::default();
    }

    fn rows(&self) -> usize {
        match &self.phase {
            Phase::Ready(r) => side_by_side(&r.lines).len(),
            Phase::Loading => 0,
        }
    }

    /// Scroll by `rows` (> 0 = down), clamped.
    pub fn scroll_by(&mut self, rows: isize) {
        let max = self.rows().saturating_sub(self.view_rows.max(1));
        self.scroll = (self.scroll as isize + rows).clamp(0, max as isize) as usize;
    }

    pub fn page(&self) -> isize {
        self.view_rows.saturating_sub(1).max(1) as isize
    }

    /// The result in a sentence: counts, or why it is incomplete.
    pub fn summary(&self) -> String {
        let r = match &self.phase {
            Phase::Loading => return "Comparing…".into(),
            Phase::Ready(r) => r,
        };
        let mut parts = Vec::new();
        let incomplete = self.a.gap().is_some() || self.b.gap().is_some() || r.lines_cut;
        if r.equal() {
            parts.push(if incomplete {
                "No differences in the compared part".to_string()
            } else {
                "No differences".to_string()
            });
        } else {
            parts.push(format!("{} added, {} removed", r.added, r.removed));
        }
        if r.lines_cut {
            parts.push(format!("truncated at {MAX_LINES} lines"));
        }
        if r.gave_up {
            parts.push("too many changes: the changed part is shown whole".into());
        }
        parts.join(" · ")
    }

    /// The comparison as a screen reader reads it.
    pub fn a11y_status(&self) -> String {
        let now = SystemTime::now();
        let side = |label: &str, s: &Side| {
            let mut t = format!("{label}: {}, {}", s.command, s.meta(now));
            if let Some(g) = s.gap() {
                t.push_str(&format!(", {g}"));
            }
            t
        };
        let mut parts = vec![side("Before", &self.a), side("After", &self.b)];
        if let Some(b) = &self.baseline {
            parts.push(b.clone());
        }
        parts.push(self.summary());
        if let Phase::Ready(r) = &self.phase {
            for (op, text) in r.lines.iter().filter(|l| l.0 != Op::Same).take(50) {
                let mark = if *op == Op::Ins { "added" } else { "removed" };
                let text = if text.is_empty() {
                    "empty line"
                } else {
                    text.as_str()
                };
                parts.push(format!("{mark}: {text}"));
            }
        }
        parts.join(". ")
    }

    /// One `dump` line.
    pub fn dump(&self) -> String {
        let phase = match &self.phase {
            Phase::Loading => "loading".to_string(),
            Phase::Ready(r) => format!(
                "ready rows={} added={} removed={} gave_up={} lines_cut={}",
                r.lines.len(),
                r.added,
                r.removed,
                r.gave_up,
                r.lines_cut
            ),
        };
        format!(
            "compare={} blocks=({}, {}) phase={phase} summary={:?} gaps=({:?}, {:?}) baseline={:?} scroll={}",
            self.open,
            self.a.block,
            self.b.block,
            self.summary(),
            self.a.gap(),
            self.b.gap(),
            self.baseline,
            self.scroll
        )
    }
}

/// One side's line in a side-by-side row: (1-based line number, op, text).
pub type Cell<'a> = Option<(usize, Op, &'a str)>;

/// The diff as side-by-side rows: a common line on both sides; in a changed
/// run, the removed lines (left) pair up with the added ones (right) in
/// order, and the longer side's rest faces an empty cell.
pub fn side_by_side(lines: &[(Op, String)]) -> Vec<(Cell<'_>, Cell<'_>)> {
    let mut rows = Vec::with_capacity(lines.len());
    let (mut na, mut nb) = (0usize, 0usize);
    let mut i = 0;
    while i < lines.len() {
        if lines[i].0 == Op::Same {
            na += 1;
            nb += 1;
            let t = lines[i].1.as_str();
            rows.push((Some((na, Op::Same, t)), Some((nb, Op::Same, t))));
            i += 1;
            continue;
        }
        // one changed run: its removals and additions, in order
        let end = lines[i..]
            .iter()
            .position(|l| l.0 == Op::Same)
            .map_or(lines.len(), |p| i + p);
        let del: Vec<&str> = lines[i..end]
            .iter()
            .filter(|l| l.0 == Op::Del)
            .map(|l| l.1.as_str())
            .collect();
        let ins: Vec<&str> = lines[i..end]
            .iter()
            .filter(|l| l.0 == Op::Ins)
            .map(|l| l.1.as_str())
            .collect();
        for k in 0..del.len().max(ins.len()) {
            let left = del.get(k).map(|t| {
                na += 1;
                (na, Op::Del, *t)
            });
            let right = ins.get(k).map(|t| {
                nb += 1;
                (nb, Op::Ins, *t)
            });
            rows.push((left, right));
        }
        i = end;
    }
    rows
}

/// Click targets of the last frame.
#[derive(Default, Clone, Copy)]
pub struct CompareHits {
    pub card: [f32; 4],
    pub close: [f32; 4],
}

/// The pane head's height (spec: Compare outputs, `h-8`).
const HEAD_H: f32 = 32.0;
/// The comparison's own head: what is compared and the result (`h-10`).
const SUB_H: f32 = 40.0;
/// Each column's padding (`p-4`) and its head (the run and its exit).
const COL_PAD: f32 = 16.0;
const SIDE_H: f32 = 32.0;
const ROW_H: f32 = 20.0;

fn label(
    engine: &mut TextEngine,
    text: &str,
    size: f32,
    family: &'static str,
    weight: Weight,
) -> Buffer {
    let mut buffer = Buffer::new(&mut engine.font_system, Metrics::new(size, size * 1.35));
    buffer.set_text(
        &mut engine.font_system,
        text,
        &Attrs::new().family(Family::Name(family)).weight(weight),
        Shaping::Advanced,
        None,
    );
    buffer
}

/// `s` cut to `n` chars with `…`.
fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n).collect();
        t.push('…');
        t
    }
}

/// A side's run, for its column head: `Before · 3 min ago · ~/proj`.
fn side_title(side: &Side, which: &str, now: SystemTime) -> String {
    let mut parts = vec![which.to_string()];
    if let Some(t) = side.finished {
        parts.push(super::history::age(t, now));
    }
    if let Some(cwd) = &side.cwd {
        let dir = super::editor::shorten_home(cwd);
        parts.push(if side.remote {
            format!("{dir} (remote host)")
        } else {
            dir
        });
    }
    if side.restored {
        parts.push("restored".into());
    }
    parts.join(" · ")
}

/// A side's exit, for the pill in its column head: `✓ 142ms`, `✕ 1 ·
/// 184ms`, and its tone.
fn side_exit(side: &Side, theme: &Theme) -> (String, Color) {
    let dur = side.duration.map(super::terminal::format_duration);
    match side.exit {
        Some(0) => (dur.map_or("✓".into(), |d| format!("✓ {d}")), theme.success),
        Some(c) => (
            dur.map_or(format!("✕ {c}"), |d| format!("✕ {c} · {d}")),
            theme.error,
        ),
        None => ("exit unknown".into(), theme.text_dim),
    }
}

/// The comparison as a pane over the panes' area `area` (spec: Compare
/// outputs): the pane head (title, ✕), the comparison's head (the command,
/// how the first block was picked, the result), then the two outputs side
/// by side, each under its run and exit. Cards draws it as a pane card,
/// Classic edge to edge.
pub fn render(
    layer: &mut Layer,
    engine: &mut TextEngine,
    theme: &Theme,
    state: &mut CompareState,
    area: [f32; 4],
    cards: bool,
) -> CompareHits {
    let [x, y, w, h] = area.map(f32::round);
    let radius = if cards { 8.0 } else { 0.0 };
    if cards {
        layer.bordered([x, y], [w, h], theme.card(), theme.border, radius, 1.0);
    } else {
        layer.rect([x, y], [w, h], theme.bg, 0.0);
    }

    // ── Cards: a pane head (icon, title, close); Classic has none, its ✕
    // ends the comparison's head ──
    let pad = 12.0;
    let head_h = if cards { HEAD_H + 1.0 } else { 0.0 };
    let sy = y + head_h;
    let scy = sy + SUB_H / 2.0;
    let close_cy = if cards { y + HEAD_H / 2.0 } else { scy };
    let close = [x + w - pad - 24.0 + 4.0, close_cy - 12.0, 24.0, 24.0];
    if cards {
        super::icons::draw(
            layer,
            Icon::File,
            [x + pad + 7.0, close_cy],
            14.0,
            theme.text_dim,
        );
        layer.text(
            ui::sans(engine, "Compare outputs", 12.5, Weight::MEDIUM),
            x + pad + 22.0,
            ui::text_top(y, HEAD_H, 12.5),
            theme.text_bright,
        );
        layer.hline(x + 1.0, y + HEAD_H, w - 2.0, 1.0, theme.hairline());
    }
    ui::icon_button(
        layer,
        theme,
        [close[0] + 12.0, close_cy],
        Icon::Close,
        11.0,
        ui::State::default(),
    );

    // ── the comparison's head: the command, the baseline; the result ──
    let sum_right = if cards { x + w - pad } else { close[0] - 8.0 };
    super::icons::draw(
        layer,
        Icon::Compare,
        [x + pad + 7.0, scy],
        14.0,
        theme.accent,
    );
    let incomplete = state.a.gap().is_some()
        || state.b.gap().is_some()
        || matches!(&state.phase, Phase::Ready(r) if r.lines_cut || r.gave_up);
    let summary = state.summary();
    let sum_w = engine.measure(&summary, 12.0, mono_family(), Weight::NORMAL);
    layer.text(
        ui::mono(engine, &summary, 12.0, Weight::NORMAL),
        sum_right - sum_w,
        ui::text_top(sy, SUB_H, 12.0),
        if incomplete {
            theme.warning
        } else {
            theme.text_dim
        },
    );
    let cmd = if state.b.command.is_empty() {
        "(no command)".to_string()
    } else {
        cut(&state.b.command, 160)
    };
    let mut head = format!("Compare outputs · {cmd}");
    if let Some(b) = &state.baseline {
        head.push_str(&format!(" · {b}"));
    }
    let head_x = x + pad + 22.0;
    let head = super::palette::elide_to(
        engine,
        &head,
        12.0,
        mono_family(),
        (sum_right - sum_w - 16.0 - head_x).max(0.0),
    );
    layer.text(
        ui::mono(engine, &head, 12.0, Weight::NORMAL),
        head_x,
        ui::text_top(sy, SUB_H, 12.0),
        theme.text_bright,
    );
    let body_top = sy + SUB_H;
    layer.hline(x + 1.0, body_top, w - 2.0, 1.0, theme.hairline());

    // ── two columns: the run and its exit over each output ──
    let now = SystemTime::now();
    let col_w = ((w - 1.0) / 2.0).floor();
    layer.rect(
        [x + col_w, body_top + 1.0],
        [1.0, (y + h - body_top - 1.0 - radius / 2.0).max(0.0)],
        theme.border,
        0.0,
    );
    let mut gap_h: f32 = 0.0;
    for (i, (side, which)) in [(&state.a, "Before"), (&state.b, "After")]
        .into_iter()
        .enumerate()
    {
        let cx = x + i as f32 * (col_w + 1.0) + COL_PAD;
        let cw = col_w - 2.0 * COL_PAD;
        let top = body_top + COL_PAD;
        let (exit, tone) = side_exit(side, theme);
        let ew = ui::badge_width(engine, &exit);
        ui::badge(
            layer,
            engine,
            [cx + cw - ew, top + (SIDE_H - 20.0) / 2.0 - 4.0],
            &exit,
            tone,
        );
        let title = super::palette::elide_to(
            engine,
            &side_title(side, which, now),
            12.0,
            mono_family(),
            (cw - ew - 12.0).max(0.0),
        );
        layer.text(
            ui::mono(engine, &title, 12.0, Weight::NORMAL),
            cx,
            top + 1.0,
            theme.text_dim,
        );
        layer.hline(cx, top + SIDE_H - 8.0, cw, 1.0, theme.hairline());
        // what is missing from this side's output
        if let Some(g) = side.gap() {
            let g = super::palette::elide_to(engine, &g, 11.0, FONT_SANS, cw);
            layer.text(
                ui::sans(engine, &g, 11.0, Weight::NORMAL),
                cx,
                top + SIDE_H - 2.0,
                theme.warning,
            );
            gap_h = 18.0;
        }
    }
    let rows_top = body_top + COL_PAD + SIDE_H + gap_h;
    let body_bottom = y + h - 8.0;
    let rows_fit = (((body_bottom - rows_top) / ROW_H).floor() as usize).max(1);
    state.view_rows = rows_fit;
    state.scroll_by(0);
    let center = |engine: &mut TextEngine, layer: &mut Layer, text: &str, color: Color| {
        let tw = engine.measure(text, 13.0, FONT_SANS, Weight::NORMAL);
        layer.text(
            label(engine, text, 13.0, FONT_SANS, Weight::NORMAL),
            x + (w - tw) / 2.0,
            rows_top + (body_bottom - rows_top) / 2.0 - 9.0,
            color,
        );
    };
    match &state.phase {
        Phase::Loading => center(engine, layer, "Comparing…", theme.text_muted),
        Phase::Ready(r) if r.equal() => center(engine, layer, &summary, theme.text_dim),
        Phase::Ready(r) => {
            let rows = side_by_side(&r.lines);
            // wide enough for either side's last line number
            let digits = r.lines.len().to_string().len();
            for (row, pair) in rows.iter().enumerate().skip(state.scroll).take(rows_fit) {
                let ry = rows_top + (row - state.scroll) as f32 * ROW_H;
                for (i, cell) in [pair.0, pair.1].into_iter().enumerate() {
                    let cx = x + i as f32 * (col_w + 1.0) + COL_PAD;
                    let cw = col_w - 2.0 * COL_PAD;
                    let Some((n, op, text)) = cell else {
                        // nothing on this side: the other side's change
                        layer.rect([cx, ry], [cw, ROW_H], theme.band(), 2.0);
                        continue;
                    };
                    let tint = match op {
                        Op::Same => None,
                        Op::Del => Some(theme.error),
                        Op::Ins => Some(theme.success),
                    };
                    if let Some(t) = tint {
                        layer.rect([cx, ry], [cw, ROW_H], t.with_alpha(0.15), 2.0);
                    }
                    let num = format!("{n:>digits$}");
                    layer.text(
                        label(engine, &num, 11.0, mono_family(), Weight::NORMAL),
                        cx + 4.0,
                        ry + 2.5,
                        theme.text_muted,
                    );
                    let tx = cx + 4.0 + (digits as f32 + 1.0) * 7.0;
                    if !text.is_empty() {
                        layer.text_clipped(
                            label(
                                engine,
                                &cut(text, ROW_CHARS),
                                12.0,
                                mono_family(),
                                Weight::NORMAL,
                            ),
                            tx,
                            ry + 2.0,
                            tint.unwrap_or(theme.text_ui),
                            TextBounds {
                                left: tx as i32,
                                top: rows_top as i32,
                                right: (cx + cw - 4.0) as i32,
                                bottom: body_bottom as i32,
                            },
                        );
                    }
                }
            }
            // scrollbar when the rows overflow
            if rows.len() > rows_fit {
                let track = body_bottom - rows_top;
                let thumb = (track * rows_fit as f32 / rows.len() as f32).max(24.0);
                let max = (rows.len() - rows_fit) as f32;
                let ty = rows_top + (track - thumb) * (state.scroll as f32 / max);
                layer.rect(
                    [x + w - 7.0, ty],
                    [3.0, thumb],
                    theme.text_muted.with_alpha(0.5),
                    1.5,
                );
            }
        }
    }

    CompareHits {
        card: [x, y, w, h],
        close,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(r: &DiffResult) -> String {
        r.lines
            .iter()
            .map(|(op, t)| {
                let m = match op {
                    Op::Same => ' ',
                    Op::Del => '-',
                    Op::Ins => '+',
                };
                format!("{m}{t}")
            })
            .collect::<Vec<_>>()
            .join("|")
    }

    #[test]
    fn side_by_side_pairs_a_changed_run() {
        let r = diff(
            "basic ok\nunicode FAILED\nresult FAILED\nend\n",
            "basic ok\nunicode ok\nresult ok\nextra\nend\n",
            Limits::default(),
        );
        let rows = side_by_side(&r.lines);
        let show: Vec<String> = rows
            .iter()
            .map(|(a, b)| {
                let c = |c: &Cell| c.map_or("·".to_string(), |(n, _, t)| format!("{n}:{t}"));
                format!("{}|{}", c(a), c(b))
            })
            .collect();
        assert_eq!(
            show,
            [
                "1:basic ok|1:basic ok",
                "2:unicode FAILED|2:unicode ok",
                "3:result FAILED|3:result ok",
                "·|4:extra",
                "4:end|5:end",
            ]
        );
        // the scroll range counts these rows, not the unified diff's
        let mut state = CompareState {
            open: true,
            phase: Phase::Ready(Box::new(r)),
            view_rows: 2,
            ..CompareState::default()
        };
        state.scroll_by(100);
        assert_eq!(state.scroll, 3);
    }

    #[test]
    fn added_removed_unchanged_and_empty_lines() {
        let r = diff("a\nb\n\nc\n", "a\n\nc\nd\n", Limits::default());
        assert_eq!(show(&r), " a|-b| | c|+d");
        assert_eq!((r.added, r.removed), (1, 1));
        // an empty line that appears or goes is a change of its own
        let r = diff("x\ny\n", "x\n\ny\n", Limits::default());
        assert_eq!(show(&r), " x|+| y");
        assert_eq!((r.added, r.removed), (1, 0));
    }

    #[test]
    fn equal_output_is_no_differences() {
        let r = diff("same\nlines\n", "same\nlines\n", Limits::default());
        assert!(r.equal() && !r.gave_up);
        let r = diff("", "", Limits::default());
        assert!(r.equal() && r.lines.is_empty());
    }

    #[test]
    fn final_newline_and_unicode() {
        // a missing final newline does not count as a change
        assert!(diff("a\nb", "a\nb\n", Limits::default()).equal());
        let r = diff(
            "日本語 ok\ncafé\n",
            "日本語 ok\ncafe\u{301}\n",
            Limits::default(),
        );
        // composed vs decomposed text is different output
        assert_eq!(show(&r), " 日本語 ok|-café|+cafe\u{301}");
        let r = diff("", "only\n", Limits::default());
        assert_eq!(show(&r), "+only");
        let r = diff("gone\n", "", Limits::default());
        assert_eq!(show(&r), "-gone");
    }

    #[test]
    fn interleaved_edits_find_the_shortest_script() {
        let a = "1\n2\n3\n4\n5\n6\n7\n8\n";
        let b = "1\nX\n3\n4\nY\n6\n8\nZ\n";
        let r = diff(a, b, Limits::default());
        assert_eq!((r.added, r.removed), (3, 3), "{}", show(&r));
        // applying the script to a gives b
        let rebuilt: Vec<&str> = r
            .lines
            .iter()
            .filter(|l| l.0 != Op::Del)
            .map(|l| l.1.as_str())
            .collect();
        assert_eq!(rebuilt.join("\n") + "\n", b);
        let orig: Vec<&str> = r
            .lines
            .iter()
            .filter(|l| l.0 != Op::Ins)
            .map(|l| l.1.as_str())
            .collect();
        assert_eq!(orig.join("\n") + "\n", a);
    }

    #[test]
    fn edit_and_line_bounds_are_reported() {
        let a: String = (0..300).map(|i| format!("a{i}\n")).collect();
        let b: String = (0..300).map(|i| format!("b{i}\n")).collect();
        let limits = Limits {
            max_edits: 50,
            ..Limits::default()
        };
        let r = diff(&a, &b, limits);
        assert!(r.gave_up, "past the edit bound the region shows whole");
        assert_eq!((r.added, r.removed), (300, 300));
        let limits = Limits {
            max_lines: 10,
            ..Limits::default()
        };
        let r = diff(&a, &a, limits);
        assert!(r.lines_cut && r.lines.len() == 10 && r.equal());
    }

    #[test]
    fn adversarial_size_stays_bounded_in_time() {
        // every line different on both sides, at the line bound: the diff
        // gives up at the edit bound instead of searching N·M
        let a: String = (0..MAX_LINES * 2).map(|i| format!("left {i}\n")).collect();
        let b: String = (0..MAX_LINES * 2).map(|i| format!("right {i}\n")).collect();
        // No wall-clock bound here: a loaded machine stretches any one of
        // them (a 0.09 s run took 8 s in the throttled gate). Each bound is
        // proven alone instead: with the other one out of reach, it is what
        // stops the search, so without it the diff completes (gave_up false).
        let edits_only = Limits {
            deadline: Duration::from_secs(3600),
            ..Limits::default()
        };
        let r = diff(&a, &b, edits_only);
        assert!(r.gave_up && r.lines_cut, "the edit bound stops the search");
        assert_eq!(r.lines.len(), MAX_LINES * 2);
        let deadline_only = Limits {
            max_edits: usize::MAX,
            deadline: Duration::from_millis(50),
            ..Limits::default()
        };
        let r = diff(&a, &b, deadline_only);
        assert!(r.gave_up && r.lines_cut, "the deadline stops the search");
        assert_eq!(r.lines.len(), MAX_LINES * 2);
    }

    #[test]
    fn stale_results_are_dropped() {
        let mut s = CompareState {
            open: true,
            generation: 7,
            ..Default::default()
        };
        assert!(
            !s.accept(6, DiffResult::default()),
            "an older comparison's result"
        );
        assert!(matches!(s.phase, Phase::Loading));
        assert!(s.accept(7, DiffResult::default()));
        s.close();
        assert!(!s.accept(7, DiffResult::default()), "closed");
    }

    #[test]
    fn gaps_are_labeled() {
        let mut s = Side::default();
        assert_eq!(s.gap(), None);
        s.output.total_rows = 10;
        s.output.trimmed_rows = 10;
        assert_eq!(
            s.gap().unwrap(),
            "output unavailable (trimmed from scrollback)"
        );
        s.output.trimmed_rows = 4;
        s.output.truncated = true;
        assert_eq!(
            s.gap().unwrap(),
            "first 4 rows trimmed from scrollback, cut at 20000 lines / 4 MB"
        );
        let mut st = CompareState {
            a: s,
            phase: Phase::Ready(Box::default()),
            ..Default::default()
        };
        assert_eq!(st.summary(), "No differences in the compared part");
        st.a = Side::default();
        assert_eq!(st.summary(), "No differences");
    }
}
