//! Command blocks drawn over the pane's rows (the Stitch "Top bar · Blocks"
//! screen, option 1, the desktop's block anatomy): a gutter mark (success
//! `❯`, error `✕` for failed and interrupted, an accent spinner while
//! running), the command with its program in the accent, the output below,
//! a tabular status column on the right (`20ms`, `exit 1 · 26ms`,
//! `^C 130 · 1.74s`, the elapsed time while running), a 1 pt hairline
//! between blocks, an error wash behind failed and interrupted blocks only,
//! and a selected block a shade lighter with an accent "Selected". No side
//! stripe, outline or ring. A full-screen program's own screen draws no
//! block chrome.
//!
//! [`layout`] places the rows: a block's prompt rows give way to one
//! header row (the shell's prompt is not drawn, as on the desktop), its
//! output follows; [`Chrome::row_y`] / [`Chrome::row_at`] map document rows
//! to points and back, so selection, find and scrolling follow the layout.

use std::hash::{Hash, Hasher};
use std::time::Instant;

use rift_color::Color;
use rift_renderer::glyphon::{Attrs, Buffer, Family, Metrics, Shaping, Weight};
use rift_renderer::{FONT_SANS, Scene, TextEngine, mono_family, text_color};

use crate::blocks::State;
use crate::render::{Cells, Palette};
use crate::term::Pane;

/// Points from the view's left edge to the text (the screen's `px-2xl`
/// 16, the gutter's 16, its gap 6).
pub const TEXT_X: f32 = 38.0;
/// The gutter mark's column: 16 pt from the edge, 16 pt wide.
pub const GUTTER_X: f32 = 16.0;
pub const GUTTER_W: f32 = 16.0;
/// Space above and below a block's rows (`py-md`).
pub const PAD_Y: f32 = 8.0;
/// Between the header and the output (`gap-xs`).
pub const GAP: f32 = 4.0;
/// The status column's distance from the view's right edge.
pub const RIGHT: f32 = 16.0;
/// Between the command and the status column (`gap-x-md`).
pub const STATUS_GAP: f32 = 8.0;
/// The status column's text size against the terminal's (11 / 12.5).
pub const STATUS_SCALE: f32 = 0.88;
/// The error wash's strength (the error colour at 10 %).
pub const WASH: f32 = 0.10;
/// The selected block's lift and the hairline: the ground moved this far
/// toward the text (Dark Default: `#1A1A1D`, `#1C1C1F`).
pub const LIFT: f32 = 0.07;
pub const HAIRLINE: f32 = 0.085;
/// "Selected", beside the status.
pub const SELECTED: &str = "Selected";

/// A run of document rows of one height, from `y`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seg {
    row: usize,
    y: f32,
    h: f32,
    n: usize,
}

/// How a placed block is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub id: u64,
    pub state: State,
    pub failed: bool,
    pub selected: bool,
    /// The hairline above it (none above the document's first block).
    pub hairline: bool,
    /// Its top (the hairline's) and bottom, in document points.
    pub top: f32,
    pub bottom: f32,
    /// The header's document row (none at a prompt: its rows show as
    /// they are) and its top and height.
    pub header: Option<usize>,
    /// The header stands above its row instead of in place of it: the
    /// desktop's block starts its output on its prompt's row (a command it
    /// split from its echo), so no row is the prompt's.
    pub inserted: bool,
    pub header_y: f32,
    pub header_h: f32,
    /// The status column sits under the command (a narrow view).
    pub wrapped: bool,
    pub command: String,
    pub status: Option<String>,
}

/// The block layout of a pane's primary screen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Chrome {
    segs: Vec<Seg>,
    pub blocks: Vec<Placed>,
    /// The document's last row's bottom.
    end: f32,
    rows: usize,
    height: f32,
}

impl Chrome {
    /// Row `row`'s top, in points from the document's top.
    pub fn row_y(&self, row: usize) -> f32 {
        if row >= self.rows {
            return self.end + (row - self.rows) as f32 * self.height;
        }
        let i = self.segs.partition_point(|s| s.row <= row) - 1;
        let s = self.segs[i];
        s.y + (row - s.row) as f32 * s.h
    }

    /// The row at `y` points (a block's padding belongs to its nearest row).
    pub fn row_at(&self, y: f32, pad: f32) -> usize {
        if y >= self.end {
            return self.rows + ((y - self.end) / self.height).floor() as usize;
        }
        if y < pad {
            return 0;
        }
        // the last run starting at or above y with rows of a height
        let i = self.segs.partition_point(|s| s.y <= y);
        let Some(s) = self.segs[..i].iter().rev().find(|s| s.h > 0.0) else {
            return 0;
        };
        s.row + (((y - s.y) / s.h).floor().max(0.0) as usize).min(s.n - 1)
    }

    /// A prompt row under a header: not drawn.
    pub fn hidden(&self, row: usize) -> bool {
        if row >= self.rows {
            return false;
        }
        let i = self.segs.partition_point(|s| s.row <= row) - 1;
        self.segs[i].h == 0.0
    }

    pub fn header_at(&self, row: usize) -> Option<&Placed> {
        self.blocks.iter().find(|b| b.header == Some(row))
    }

    /// The bottom of the document's last row.
    pub fn end(&self) -> f32 {
        self.end
    }

    /// The block whose header is under document point `y`.
    pub fn header_under(&self, y: f32) -> Option<&Placed> {
        self.blocks
            .iter()
            .find(|b| b.header.is_some() && y >= b.top && y < b.header_y + b.header_h + GAP)
    }
}

/// The block layout for `pane` in a view `view_w` points wide; none on the
/// alternate screen or with no blocks (a shell without integration draws
/// as before).
pub fn layout(pane: &Pane, cells: &Cells, view_w: f32, now: Instant) -> Option<Chrome> {
    if pane.alt_screen() || pane.marks.list.is_empty() {
        return None;
    }
    let total = pane.total_rows();
    let oldest = pane.oldest_abs();
    let doc = |abs: u64| abs.checked_sub(oldest).map(|r| (r as usize).min(total));
    let h = cells.height;
    let mut c = Chrome {
        rows: total,
        height: h,
        ..Chrome::default()
    };
    let mut y = cells.pad;
    let mut row = 0usize;
    let raw = |c: &mut Chrome, y: &mut f32, from: usize, to: usize| {
        if to > from {
            c.segs.push(Seg {
                row: from,
                y: *y,
                h,
                n: to - from,
            });
            *y += (to - from) as f32 * h;
        }
    };
    let avail = view_w - TEXT_X - RIGHT;
    let list: Vec<_> = pane.marks.list.iter().collect();
    for (i, b) in list.iter().enumerate() {
        let Some(p) = doc(b.prompt) else { continue };
        if p < row || p >= total {
            continue;
        }
        // where the next block starts bounds this one's rows
        let next = list[i + 1..]
            .iter()
            .find_map(|n| doc(n.prompt))
            .unwrap_or(total)
            .max(p);
        raw(&mut c, &mut y, row, p);
        let top = y;
        let hairline = !c.blocks.is_empty() || p > 0;
        if hairline {
            y += 1.0;
        }
        y += PAD_Y;
        let output = b.output.and_then(doc).filter(|_| b.state != State::Prompt);
        let Some(o) = output else {
            // the shell's prompt, as it is
            c.blocks.push(Placed {
                id: b.id,
                state: b.state,
                failed: false,
                selected: false,
                hairline,
                top,
                bottom: y + (next - p) as f32 * h,
                header: None,
                inserted: false,
                header_y: y,
                header_h: 0.0,
                wrapped: false,
                command: String::new(),
                status: None,
            });
            raw(&mut c, &mut y, p, next);
            row = next;
            continue;
        };
        // output on the prompt's own row: the header goes above that row
        let inserted = o <= p;
        let o = if inserted {
            p
        } else {
            o.clamp(p + 1, next.max(p + 1)).min(total)
        };
        let end = match b.state {
            State::Done => b.end.and_then(doc).unwrap_or(next),
            _ => next,
        }
        .clamp(o, next.max(o));
        let status = b.status(now);
        let status_w = status.as_ref().map_or(0.0, |s| {
            s.chars().count() as f32 * cells.width * STATUS_SCALE
                + if b.selected {
                    // "Selected" in Geist, about 0.55 em a letter, then a gap
                    SELECTED.len() as f32 * cells.font_size * STATUS_SCALE * 0.55 + 6.0
                } else {
                    0.0
                }
        });
        let command_w = b.command.chars().count() as f32 * cells.width;
        let wrapped = command_w + STATUS_GAP + status_w > avail;
        let header_h = if wrapped { h * 2.0 + GAP } else { h };
        if !inserted {
            c.segs.push(Seg {
                row: p,
                y,
                h: header_h,
                n: 1,
            });
        }
        let header_y = y;
        y += header_h;
        if o > p + 1 {
            c.segs.push(Seg {
                row: p + 1,
                y,
                h: 0.0,
                n: o - p - 1,
            });
        }
        if end > o {
            y += GAP;
        }
        raw(&mut c, &mut y, o, end);
        y += PAD_Y;
        c.blocks.push(Placed {
            id: b.id,
            state: b.state,
            failed: b.failed(),
            selected: b.selected,
            hairline,
            top,
            bottom: y,
            header: Some(p),
            inserted,
            header_y,
            header_h,
            wrapped,
            command: b.command.clone(),
            status,
        });
        row = end;
    }
    raw(&mut c, &mut y, row, total);
    if c.segs.is_empty() || c.segs[0].row != 0 {
        c.segs.insert(
            0,
            Seg {
                row: 0,
                y: cells.pad,
                h: 0.0,
                n: c.segs.first().map_or(total, |s| s.row),
            },
        );
    }
    c.end = y;
    Some(c)
}

/// The derived block colours of a palette.
pub struct Ink {
    pub hairline: Color,
    pub lift: Color,
    pub wash: Color,
}

pub fn ink(pal: &Palette) -> Ink {
    Ink {
        // translucent ink: the same line over the page as over a wash
        hairline: pal.fg.with_alpha(HAIRLINE),
        lift: pal.bg.mix(pal.fg, LIFT),
        wash: pal.error.with_alpha(WASH),
    }
}

/// Grounds behind the blocks in view: the wash, the selected lift, the
/// hairlines (full width, under the text).
pub fn draw_grounds(
    chrome: &Chrome,
    pal: &Palette,
    scroll_y: f32,
    view_w: f32,
    view_h: f32,
    scene: &mut Scene,
) {
    let ink = ink(pal);
    let layer = scene.layer(0);
    for b in chrome
        .blocks
        .iter()
        .filter(|b| b.bottom > scroll_y && b.top < scroll_y + view_h)
    {
        let (top, bottom) = (b.top - scroll_y, b.bottom - scroll_y);
        let ground = if b.selected {
            Some(ink.lift)
        } else if b.failed {
            Some(ink.wash)
        } else {
            None
        };
        if let Some(g) = ground {
            layer.rect([0.0, top], [view_w, bottom - top], g, 0.0);
        }
        if b.hairline {
            layer.rect([0.0, top], [view_w, 1.0], ink.hairline, 0.0);
        }
    }
}

fn shaped_text(
    engine: &mut TextEngine,
    runs: &[(&str, Color)],
    size: f32,
    line: f32,
    family: &'static str,
    weight: u16,
) -> std::sync::Arc<Buffer> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    11u8.hash(&mut h); // cache-key namespace: block headers
    (size.to_bits(), line.to_bits(), family, weight).hash(&mut h);
    for (t, c) in runs {
        t.hash(&mut h);
        for v in [c.r, c.g, c.b, c.a] {
            v.to_bits().hash(&mut h);
        }
    }
    engine.shaped(h.finish(), |fs| {
        let mut buf = Buffer::new(fs, Metrics::new(size, line));
        buf.set_size(fs, None, Some(line));
        let base = Attrs::new()
            .family(Family::Name(family))
            .weight(Weight(weight));
        let rich: Vec<(&str, Attrs)> = runs
            .iter()
            .map(|(t, c)| (*t, base.clone().color(text_color(*c))))
            .collect();
        buf.set_rich_text(fs, rich, &base, Shaping::Advanced, None);
        buf
    })
}

fn width_of(buf: &Buffer) -> f32 {
    buf.layout_runs().map(|r| r.line_w).fold(0.0, f32::max)
}

/// The command with its program (the first word) in the accent.
pub fn command_runs<'a>(command: &'a str, pal: &Palette) -> Vec<(&'a str, Color)> {
    let lead = command.len() - command.trim_start().len();
    let word_end = command[lead..]
        .find(char::is_whitespace)
        .map_or(command.len(), |i| lead + i);
    let mut runs = vec![(&command[..word_end], pal.accent)];
    if word_end < command.len() {
        runs.push((&command[word_end..], pal.fg));
    }
    runs
}

/// A header: the gutter mark, the command, the status column.
#[allow(clippy::too_many_arguments)]
pub fn draw_header(
    b: &Placed,
    pal: &Palette,
    engine: &mut TextEngine,
    cells: &Cells,
    scroll_x: f32,
    scroll_y: f32,
    view_w: f32,
    scene: &mut Scene,
) {
    let y = b.header_y - scroll_y;
    let h = cells.height;
    let mid = y + h / 2.0;
    let layer = scene.layer(0);
    // the gutter mark: 16 pt wide, centred; geometry, so every font draws it
    let cx = GUTTER_X + GUTTER_W / 2.0;
    let s = (cells.font_size * 0.32).clamp(3.0, 5.5);
    let stroke = (cells.font_size * 0.12).clamp(1.2, 1.8);
    match b.state {
        State::Running => {
            // a 10 pt arc, three quarters round (the screen's spinner)
            let r = 4.0;
            let steps = 18;
            let a0 = -std::f32::consts::FRAC_PI_2;
            for i in 0..steps {
                let t0 = a0 + i as f32 / steps as f32 * 1.5 * std::f32::consts::PI;
                let t1 = a0 + (i + 1) as f32 / steps as f32 * 1.5 * std::f32::consts::PI;
                layer.line(
                    [cx + r * t0.cos(), mid + r * t0.sin()],
                    [cx + r * t1.cos(), mid + r * t1.sin()],
                    1.25,
                    pal.accent,
                );
            }
        }
        _ if b.failed => {
            let d = s * 0.8;
            layer.line([cx - d, mid - d], [cx + d, mid + d], stroke, pal.error);
            layer.line([cx - d, mid + d], [cx + d, mid - d], stroke, pal.error);
        }
        _ => {
            let w = s * 0.7;
            layer.line(
                [cx - w / 2.0, mid - s],
                [cx + w / 2.0, mid],
                stroke,
                pal.success,
            );
            layer.line(
                [cx + w / 2.0, mid],
                [cx - w / 2.0, mid + s],
                stroke,
                pal.success,
            );
        }
    }
    // the command, clipped to the view with an ellipsis when it runs past
    let avail = view_w - TEXT_X - RIGHT;
    let max_chars = ((avail / cells.width).floor() as usize).max(1);
    let shown: String = if b.command.chars().count() > max_chars {
        let mut s: String = b
            .command
            .chars()
            .take(max_chars.saturating_sub(1))
            .collect();
        s.push('…');
        s
    } else {
        b.command.clone()
    };
    let runs = command_runs(&shown, pal);
    let buf = shaped_text(engine, &runs, cells.font_size, h, mono_family(), 400);
    scene.layer(0).text(buf, TEXT_X - scroll_x, y, pal.fg);
    // the status column, at the view's right edge (also when the pane
    // scrolls sideways); under the command when narrow
    let Some(status) = &b.status else { return };
    let size = cells.font_size * STATUS_SCALE;
    let color = match b.state {
        State::Running => pal.accent,
        _ if b.failed => pal.error,
        _ => pal.muted,
    };
    let sbuf = shaped_text(engine, &[(status, color)], size, h, mono_family(), 500);
    let sw = width_of(&sbuf);
    let sy = if b.wrapped { y + h + GAP } else { y };
    let sx = if b.wrapped {
        TEXT_X
    } else {
        view_w - RIGHT - sw
    };
    scene.layer(0).text(sbuf, sx, sy, color);
    if b.selected {
        // beside the status: before it at the right edge, after it below
        let lbuf = shaped_text(engine, &[(SELECTED, pal.accent)], size, h, FONT_SANS, 500);
        let lx = if b.wrapped {
            sx + sw + 6.0
        } else {
            sx - width_of(&lbuf) - 6.0
        };
        scene.layer(0).text(lbuf, lx, sy, pal.accent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Fold;

    fn cells() -> Cells {
        Cells {
            font_size: 12.5,
            width: 7.5,
            height: 18.0,
            pad: 8.0,
            fold: Fold::NONE,
            chrome: None,
        }
    }

    /// The screen's eight blocks, fed as a shell with Rift's hooks sends
    /// them; `select` picks the fifth.
    pub(crate) fn fed(blocks: usize, select: bool) -> Pane {
        let mut p = Pane::new(60, 30);
        let cmds = [
            ("echo ok", "ok", 0),
            ("ls", "Cargo.toml  src/  tests/", 0),
            ("git pull", "Already up to date.", 0),
            ("cargo biuld", "error: no such command: `biuld`", 1),
            ("git status", "On branch main · nothing to commit", 0),
            ("rg TODO", "src/auth.rs:42: // TODO: rotate key", 0),
            ("sleep 40", "^C", 130),
        ];
        for i in 0..blocks {
            let (c, out, exit) = cmds[i % cmds.len()];
            let url = c.replace(' ', "%20");
            p.feed(
                format!(
                    "\x1b]133;A\x07~/code/project1 % \x1b]133;B\x07{c}\r\n\x1b]133;C;cmdline_url={url}\x07{out}\r\n\x1b]133;D;{exit}\x07"
                )
                .as_bytes(),
            );
        }
        p.feed(b"\x1b]133;A\x07~/code/project1 % \x1b]133;B\x07cargo test\r\n\x1b]133;C;cmdline_url=cargo%20test\x07Running unittests src/lib.rs...\r\n");
        if select {
            let id = p.marks.list[4.min(p.marks.list.len() - 1)].id;
            p.marks.toggle(id);
        }
        p
    }

    #[test]
    fn every_state_gets_its_mark_status_and_ground() {
        let p = fed(7, true);
        let now = Instant::now();
        let c = layout(&p, &cells(), 390.0, now).expect("blocks");
        assert_eq!(c.blocks.len(), 8);
        let b = &c.blocks;
        // ok, failed, selected, interrupted, running
        assert!(b[0].status.as_deref().unwrap().ends_with("ms"));
        assert!(!b[0].failed && b[0].state == State::Done);
        assert!(b[3].failed);
        assert!(b[3].status.as_deref().unwrap().starts_with("exit 1 · "));
        assert!(b[4].selected && !b[4].failed);
        assert!(b[6].failed);
        assert!(b[6].status.as_deref().unwrap().starts_with("^C 130 · "));
        assert_eq!(b[7].state, State::Running);
        assert!(!b[0].hairline && b[1].hairline, "a hairline between blocks");
        // only failed and interrupted are washed; the selected one is lifted
        let washed: Vec<_> = b.iter().map(|b| b.failed && !b.selected).collect();
        assert_eq!(
            washed,
            vec![false, false, false, true, false, false, true, false]
        );
        // the shell's prompt is not drawn: the header stands for its rows
        for b in b {
            let h = b.header.unwrap();
            assert!(!c.hidden(h));
            assert!(p.row_text(h).contains("% "));
        }
    }

    #[test]
    fn rows_map_to_points_and_back_through_the_blocks() {
        let p = fed(20, false);
        let cs = cells();
        let c = layout(&p, &cs, 390.0, Instant::now()).unwrap();
        let mut last = -1.0;
        for r in 0..p.total_rows() {
            let y = c.row_y(r);
            assert!(y >= last, "row {r} at {y} above {last}");
            last = y;
            if !c.hidden(r) {
                assert_eq!(c.row_at(y + 1.0, cs.pad), r, "row {r}");
            }
        }
        // a block: hairline + pad, header, gap, output, pad
        let b = &c.blocks[1];
        assert_eq!(b.header_y - b.top, 1.0 + PAD_Y);
        assert_eq!(b.bottom - b.top, 1.0 + PAD_Y + 18.0 + GAP + 18.0 + PAD_Y);
        assert_eq!(c.header_under(b.header_y + 2.0).map(|h| h.id), Some(b.id));
    }

    #[test]
    fn a_narrow_view_puts_the_status_under_the_command() {
        let mut p = Pane::new(60, 30);
        p.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07x\r\n\x1b]133;C;cmdline_url=cargo%20build%20--release%20--workspace\x07\r\n\x1b]133;D;1\x07");
        let cs = cells();
        let wide = layout(&p, &cs, 600.0, Instant::now()).unwrap();
        let narrow = layout(&p, &cs, 300.0, Instant::now()).unwrap();
        assert!(!wide.blocks[0].wrapped && narrow.blocks[0].wrapped);
        assert_eq!(narrow.blocks[0].header_h, 18.0 * 2.0 + GAP);
    }

    #[test]
    fn the_alternate_screen_and_a_plain_shell_draw_no_blocks() {
        let mut p = fed(3, false);
        assert!(layout(&p, &cells(), 390.0, Instant::now()).is_some());
        p.feed(b"\x1b[?1049h\x1b[Hvim");
        assert!(layout(&p, &cells(), 390.0, Instant::now()).is_none());
        let mut plain = Pane::new(40, 10);
        plain.feed(b"$ ls\r\nfile\r\n$ ");
        assert!(layout(&plain, &cells(), 390.0, Instant::now()).is_none());
    }

    #[test]
    fn a_block_whose_output_starts_on_its_prompt_row_puts_its_header_above_it() {
        // the desktop split a command from its echo (a background block,
        // not listed): the listed block's prompt and output share a row
        let mut p = Pane::new(40, 10);
        p.feed_repaint(b"~ % ls\r\na  b\r\n~ % \x1b]6974;1;1,1,2,0,3,d,ls;2,,,,0,p,\x1b\\");
        let c = layout(&p, &cells(), 390.0, Instant::now()).unwrap();
        let b = c.header_at(1).unwrap();
        assert!(b.inserted);
        // the output row shows, under the header; the echo above stays raw
        assert!(!c.hidden(1) && !c.hidden(0));
        assert!(c.row_y(1) >= b.header_y + b.header_h);
        assert!(c.row_y(0) < b.top);
        assert_eq!(c.row_at(c.row_y(1) + 1.0, 8.0), 1);
        // a prompt with a row of its own is replaced by its header
        let q = fed(1, false);
        let c = layout(&q, &cells(), 390.0, Instant::now()).unwrap();
        assert!(!c.blocks[0].inserted);
        assert!(c.hidden(0) || c.header_at(0).is_some());
    }

    #[test]
    fn the_hairline_shows_over_a_wash_as_over_the_page() {
        // translucent ink: between two failed blocks it still darkens (or
        // lightens) what is under it, in both themes
        for (bg, fg) in [("#050505", "#ffffff"), ("#f8f8fa", "#09090b")] {
            let pal = Palette {
                bg: Color::hex(bg).unwrap(),
                fg: Color::hex(fg).unwrap(),
                ..Palette::default()
            };
            let i = ink(&pal);
            assert!(i.hairline.a > 0.0 && i.hairline.a < 1.0, "{bg}");
            assert_eq!(
                (i.hairline.r, i.hairline.g, i.hairline.b),
                (pal.fg.r, pal.fg.g, pal.fg.b)
            );
        }
    }

    #[test]
    fn a_fresh_streams_pane_keeps_the_selected_blocks() {
        let selected = |p: &Pane| {
            p.marks
                .list
                .iter()
                .enumerate()
                .filter(|(_, b)| b.selected)
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        };
        // the fifth (git status) selected; the new pane is built anew
        let old = fed(7, true);
        let mut new = fed(7, false);
        new.marks.carry_selection(&old.marks);
        assert_eq!(selected(&new), vec![4]);
        // `echo ok` ran twice: the older one stays the one selected
        let mut old = fed(8, false);
        let id = old.marks.list[0].id;
        old.marks.toggle(id);
        let mut new = fed(8, false);
        new.marks.carry_selection(&old.marks);
        assert_eq!(selected(&new), vec![0]);
        // nothing selected: nothing changes
        let mut new = fed(8, false);
        new.marks.carry_selection(&fed(8, false).marks);
        assert!(selected(&new).is_empty());
    }

    #[test]
    fn the_program_is_in_the_accent() {
        let pal = Palette::default();
        let r = command_runs("git status", &pal);
        assert_eq!(r, vec![("git", pal.accent), (" status", pal.fg)]);
        assert_eq!(command_runs("ls", &pal), vec![("ls", pal.accent)]);
    }
}
