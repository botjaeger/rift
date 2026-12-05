//! Block elements (U+2580–U+259F) and the legacy-computing sextants and
//! eighth blocks drawn as filled parts of the cell instead of font glyphs,
//! shared by the desktop and the phone renderers.

/// Block element `c` (U+2580–U+259F, and the legacy-computing sextants and
/// eighth blocks U+1FB00–U+1FB3B, U+1FB70–U+1FB8B) as filled parts of the
/// cell, each `[x0, y0, x1, y1]` in cell fractions, and the ink's opacity
/// (the shades ░▒▓ are the full cell at 25/50/75 %). None for any other
/// character.
pub fn block_element(c: char) -> Option<(Vec<[f32; 4]>, f32)> {
    const UL: [f32; 4] = [0.0, 0.0, 0.5, 0.5];
    const UR: [f32; 4] = [0.5, 0.0, 1.0, 0.5];
    const LL: [f32; 4] = [0.0, 0.5, 0.5, 1.0];
    const LR: [f32; 4] = [0.5, 0.5, 1.0, 1.0];
    let eighth = |n: u32| n as f32 / 8.0;
    let parts = match c as u32 {
        0x2580 => vec![[0.0, 0.0, 1.0, 0.5]],
        // lower one to seven eighths, then the full block
        n @ 0x2581..=0x2588 => vec![[0.0, 1.0 - eighth(n - 0x2580), 1.0, 1.0]],
        // left seven eighths down to one eighth
        n @ 0x2589..=0x258F => vec![[0.0, 0.0, eighth(0x2590 - n), 1.0]],
        0x2590 => vec![[0.5, 0.0, 1.0, 1.0]],
        0x2591 => return Some((vec![[0.0, 0.0, 1.0, 1.0]], 0.25)),
        0x2592 => return Some((vec![[0.0, 0.0, 1.0, 1.0]], 0.5)),
        0x2593 => return Some((vec![[0.0, 0.0, 1.0, 1.0]], 0.75)),
        0x2594 => vec![[0.0, 0.0, 1.0, eighth(1)]],
        0x2595 => vec![[eighth(7), 0.0, 1.0, 1.0]],
        0x2596 => vec![LL],
        0x2597 => vec![LR],
        0x2598 => vec![UL],
        0x2599 => vec![UL, LL, LR],
        0x259A => vec![UL, LR],
        0x259B => vec![UL, UR, LL],
        0x259C => vec![UL, UR, LR],
        0x259D => vec![UR],
        0x259E => vec![UR, LL],
        0x259F => vec![UR, LL, LR],
        // sextants: a 2×3 grid, bit 0 the top left, row by row; the codes
        // skip the patterns ▌ ▐ █ (and blank) already encoded above
        n @ 0x1FB00..=0x1FB3B => {
            let mut bits = n - 0x1FB00 + 1;
            if bits >= 21 {
                bits += 1;
            }
            if bits >= 42 {
                bits += 1;
            }
            (0..6)
                .filter(|i| bits & (1 << i) != 0)
                .map(|i| {
                    let (x, y) = ((i % 2) as f32 / 2.0, (i / 2) as f32 / 3.0);
                    [x, y, x + 0.5, y + 1.0 / 3.0]
                })
                .collect()
        }
        // one-eighth columns 2–7, then rows 2–7
        n @ 0x1FB70..=0x1FB75 => {
            let x = eighth(n - 0x1FB70 + 1);
            vec![[x, 0.0, x + eighth(1), 1.0]]
        }
        n @ 0x1FB76..=0x1FB7B => {
            let y = eighth(n - 0x1FB76 + 1);
            vec![[0.0, y, 1.0, y + eighth(1)]]
        }
        // one-eighth frames: left and lower, left and upper, right and
        // upper, right and lower, upper and lower; rows 1, 3, 5 and 8
        0x1FB7C => vec![[0.0, 0.0, eighth(1), 1.0], [0.0, eighth(7), 1.0, 1.0]],
        0x1FB7D => vec![[0.0, 0.0, eighth(1), 1.0], [0.0, 0.0, 1.0, eighth(1)]],
        0x1FB7E => vec![[eighth(7), 0.0, 1.0, 1.0], [0.0, 0.0, 1.0, eighth(1)]],
        0x1FB7F => vec![[eighth(7), 0.0, 1.0, 1.0], [0.0, eighth(7), 1.0, 1.0]],
        0x1FB80 => vec![[0.0, 0.0, 1.0, eighth(1)], [0.0, eighth(7), 1.0, 1.0]],
        0x1FB81 => [0, 2, 4, 7]
            .map(|r| [0.0, eighth(r), 1.0, eighth(r + 1)])
            .to_vec(),
        // upper 2, 3, 5, 6, 7 eighths; right 2, 3, 5, 6, 7 eighths
        n @ 0x1FB82..=0x1FB86 => {
            vec![[
                0.0,
                0.0,
                1.0,
                eighth([2, 3, 5, 6, 7][(n - 0x1FB82) as usize]),
            ]]
        }
        n @ 0x1FB87..=0x1FB8B => {
            vec![[
                1.0 - eighth([2, 3, 5, 6, 7][(n - 0x1FB87) as usize]),
                0.0,
                1.0,
                1.0,
            ]]
        }
        _ => return None,
    };
    Some((parts, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_elements_fill_their_cell_parts() {
        let parts = block_element;
        assert_eq!(parts('█'), Some((vec![[0.0, 0.0, 1.0, 1.0]], 1.0)));
        assert_eq!(parts('▄'), Some((vec![[0.0, 0.5, 1.0, 1.0]], 1.0)));
        assert_eq!(parts('▁'), Some((vec![[0.0, 0.875, 1.0, 1.0]], 1.0)));
        assert_eq!(parts('▉'), Some((vec![[0.0, 0.0, 0.875, 1.0]], 1.0)));
        assert_eq!(parts('▏'), Some((vec![[0.0, 0.0, 0.125, 1.0]], 1.0)));
        assert_eq!(parts('▐'), Some((vec![[0.5, 0.0, 1.0, 1.0]], 1.0)));
        // Claude Code's logo: ▛ is three quadrants, ▝ one
        assert_eq!(block_element('▛').unwrap().0.len(), 3);
        assert_eq!(parts('▝'), Some((vec![[0.5, 0.0, 1.0, 0.5]], 1.0)));
        assert_eq!(block_element('▒').unwrap().1, 0.5);
        assert!(block_element('a').is_none() && block_element('─').is_none());
    }
}
