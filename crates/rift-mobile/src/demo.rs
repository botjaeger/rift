//! A long, busy terminal document for the renderer spike and benches: every
//! row styled differently (SGR, 256 and true colour, box drawing, wide CJK
//! and emoji), as a coding agent's transcript looks, so a fling exercises
//! shaping, fallback fonts and background runs.

/// `rows` lines of VT output.
pub fn document(rows: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let words = [
        "fn", "render", "the", "pane", "scroll", "native", "stream", "bytes", "phone", "desktop",
        "grid", "cell", "glyph", "frame", "budget", "atlas",
    ];
    for i in 0..rows {
        let s = match i % 12 {
            0 => format!("\x1b[1;38;5;39m⏺ Update\x1b[0m(src/view.rs) \x1b[2m# step {i}\x1b[0m"),
            1 => format!(
                "  ⎿  \x1b[38;2;126;226;168mUpdated src/view.rs\x1b[0m with {} additions and {} removals",
                i % 7,
                i % 5
            ),
            2 => format!(
                "\x1b[48;2;20;60;34m\x1b[38;2;126;226;168m+    let frame = self.gpu.acquire(); // {i}\x1b[0m"
            ),
            3 => format!(
                "\x1b[48;2;70;20;20m\x1b[38;2;255;179;168m-    let frame = gpu.acquire().unwrap(); // {i}\x1b[0m"
            ),
            4 => "╭──────────────────────────────────────────╮".to_string(),
            5 => format!(
                "│ \x1b[1m>\x1b[0m {:<38} │",
                words[i % words.len()].repeat(3)
            ),
            6 => "╰──────────────────────────────────────────╯".to_string(),
            7 => format!(
                "\x1b[3m\x1b[38;5;245m✻ Thinking… ({}s · ↓ {} tokens)\x1b[0m",
                i % 60,
                i * 3
            ),
            8 => format!("日本語のテキスト {i} 🦀 emoji ✅ wide ❯ prompt"),
            9 => {
                let mut l = String::new();
                for (k, w) in words.iter().enumerate() {
                    l.push_str(&format!(
                        "\x1b[38;5;{}m{w}\x1b[0m ",
                        16 + (i + k * 13) % 216
                    ));
                }
                l
            }
            10 => format!(
                "\x1b[4mhttps://example.com/{i}\x1b[0m \x1b[9mstruck\x1b[0m \x1b[7m inverse \x1b[0m \x1b[2mdim\x1b[0m \x1b[38;5;209m▐▛███▜▌\x1b[0m ░▒▓"
            ),
            _ => format!("{:>6} │ {}", i, words.join(" ")),
        };
        out.extend_from_slice(s.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// Spike only: a full-screen program's screen (the alternate screen, a
/// title bar and `rows - 1` list rows), or leaving it.
pub fn full_screen(on: bool, rows: usize) -> Vec<u8> {
    if !on {
        return b"\x1b[?1049l".to_vec();
    }
    let mut out = b"\x1b[?1049h\x1b[H\x1b[2J\x1b[7m full-screen program \x1b[0m".to_vec();
    for i in 1..rows {
        out.extend_from_slice(
            format!("\r\n{i:>4}  scroll me: the wheel goes to the program").as_bytes(),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::term::Pane;

    #[test]
    fn the_document_fills_the_history() {
        let mut p = Pane::new(160, 40);
        p.feed(&super::document(3000));
        assert_eq!(p.total_rows(), 3001, "3000 lines + the cursor row");
        assert!(p.row_text(4).starts_with('╭'));
        assert!(p.row_text(8).contains("日本語"));
    }

    #[test]
    fn the_full_screen_demo_enters_and_leaves_the_alternate_screen() {
        let mut p = Pane::new(60, 20);
        p.feed(&super::document(100));
        p.feed(&super::full_screen(true, 20));
        assert!(p.wheel_goes_to_program());
        assert!(p.row_text(0).contains("full-screen program"));
        p.feed(&super::full_screen(false, 20));
        assert!(!p.alt_screen());
    }
}
