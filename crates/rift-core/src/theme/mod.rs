use serde::{Deserialize, Serialize};

pub mod builtin;
pub mod warp;

pub use warp::parse_warp_yaml;

pub use rift_color::{Color, ColorParseError};

/// Syntax colors for the input editor and recognized output.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyntaxColors {
    pub command: Color, // accent by default
    pub flag: Color,    // #9cdcfe
    pub string: Color,  // #ce9178
    pub ghost: Color,   // #5a5c63
}

/// Optional wallpaper drawn behind the terminal body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundImage {
    /// Absolute path, or relative to the themes directory when it came from a
    /// user theme file (resolved by [`load_by_name`]).
    pub path: String,
    /// 0..=1. Warp's YAML gives 0..=100; [`parse_warp_yaml`] normalizes it.
    #[serde(default = "one")]
    pub opacity: f32,
}

fn one() -> f32 {
    1.0
}

/// A two-stop linear gradient (Warp's gradient `background` / `accent`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    /// Top (vertical) or left (horizontal) stop.
    pub from: Color,
    /// Bottom or right stop.
    pub to: Color,
    /// Top to bottom; else left to right.
    #[serde(default)]
    pub vertical: bool,
}

impl Gradient {
    /// The colour halfway: what a surface that cannot show the gradient
    /// (and every token derived from it) uses.
    pub fn mid(&self) -> Color {
        self.from.mix(self.to, 0.5)
    }
}

/// Full theme token set — every rendered color resolves from here.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,

    // surfaces
    pub bg: Color,        // terminal body
    pub bg_chrome: Color, // tab bar / sidebar
    pub bg_gutter: Color, // split-pane gutter
    pub surface: Color,   // modal / dropdown
    pub border: Color,    // hairline
    pub pane_border_inactive: Color,

    // text
    pub fg: Color,          // default terminal text
    pub text_bright: Color, // command / emphasized
    pub text_ui: Color,     // chrome labels
    pub text_dim: Color,    // secondary
    pub text_muted: Color,  // tertiary / meta

    // semantics
    pub accent: Color,
    pub success: Color,
    pub error: Color,
    pub warning: Color,
    pub cursor: Color,
    pub selection: Color,
    pub search_match: Color,
    pub search_active: Color,

    pub syntax: SyntaxColors,

    /// ANSI base palette, indices 0..=15.
    pub ansi: [Color; 16],

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_image: Option<BackgroundImage>,

    /// A gradient terminal ground: drawn behind the panes of an opaque
    /// window without a background image; `bg` is its midpoint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_gradient: Option<Gradient>,
    /// A gradient accent: the active tab's top edge; `accent` is its
    /// midpoint everywhere else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_gradient: Option<Gradient>,

    /// Window opacity (`window_opacity`), set by the app, never by a theme
    /// file. Below 1 the window ground goes translucent the way Warp's does
    /// (see [`Theme::window_ground`] and [`Theme::ground`]).
    #[serde(skip, default = "one")]
    pub ground_alpha: f32,

    /// The cards design's colours that the fields above do not hold, each
    /// worked out from the ground, the text and the ANSI colours unless the
    /// theme's `[colors]` table names it (see [`Theme::card`] and the rest).
    #[serde(default, rename = "colors", skip_serializing_if = "Tokens::is_empty")]
    pub tokens: Tokens,
}

/// Overrides for the colours the cards design derives (a theme's
/// `[colors]` table). `None` = worked out from the theme.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tokens {
    /// A pane card's fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Color>,
    /// A selected row or the active pill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<Color>,
    /// A block's command row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band: Option<Color>,
    /// The focused card's border.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<Color>,
    /// Something running (spinners, the working state).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working: Option<Color>,
    /// A removed line's ground in a diff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_removed: Option<Color>,
    /// An added line's ground in a diff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_added: Option<Color>,
    /// The quiet 1 px line between blocks and inside cards (the spec's
    /// `subtle`), quieter than `border`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hairline: Option<Color>,
    /// A selected block's command row (over the `selected` lift).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_band: Option<Color>,
    /// The wash behind a failed or interrupted block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_wash: Option<Color>,
}

impl Tokens {
    /// The names a `[colors]` table may give these.
    pub const NAMES: [&'static str; 10] = [
        "card",
        "selected",
        "band",
        "focus",
        "working",
        "diff_removed",
        "diff_added",
        "hairline",
        "selected_band",
        "error_wash",
    ];

    pub fn is_empty(&self) -> bool {
        *self == Tokens::default()
    }
}

/// A theme in the short form: the ground, the text, the selection, an
/// optional cursor and the 16 ANSI colours; `[colors]` overrides any
/// colour worked out from them, by its field name.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShortTheme {
    name: String,
    background: Color,
    foreground: Color,
    #[serde(default)]
    selection: Option<Color>,
    #[serde(default)]
    cursor: Option<Color>,
    ansi: [Color; 16],
    #[serde(default)]
    colors: toml::Table,
    #[serde(default)]
    background_image: Option<BackgroundImage>,
}

/// `c` with its saturation scaled by `keep` (0 = grey, 1 = unchanged),
/// keeping its lightness.
fn desaturate(c: Color, keep: f32) -> Color {
    let grey = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    let g = Color {
        r: grey,
        g: grey,
        b: grey,
        a: c.a,
    };
    g.mix(c, keep)
}

/// Each way a colour of the cards design is worked out, dark and light
/// (the share of the second colour mixed into the first).
mod mix {
    /// chrome (rail, tab bar): ground toward the text
    pub const CHROME: f32 = 0.015;
    /// card: dark, ground toward the text; light, ground toward white
    pub const CARD_DARK: f32 = 0.03;
    pub const CARD_LIGHT: f32 = 0.85;
    /// raised (menus, palette, dialogs)
    pub const RAISED_DARK: f32 = 0.06;
    pub const RAISED_LIGHT: f32 = 0.9;
    /// selected row, active pill
    pub const SELECTED_DARK: f32 = 0.09;
    pub const SELECTED_LIGHT: f32 = 0.07;
    /// border
    pub const BORDER_DARK: f32 = 0.11;
    pub const BORDER_LIGHT: f32 = 0.09;
    /// band (block command row): over the card
    pub const BAND_DARK: f32 = 0.07;
    pub const BAND_LIGHT: f32 = 0.05;
    /// strong text: the text 60 % of the way to white (dark) or black (light)
    pub const STRONG: f32 = 0.6;
    /// secondary text
    pub const DIM: f32 = 0.75;
    /// muted text (then raised to 4.5:1 on the card)
    pub const MUTED_DARK: f32 = 0.62;
    pub const MUTED_LIGHT: f32 = 0.67;
    /// focus border: the card toward the accent
    pub const FOCUS_DARK: f32 = 0.55;
    pub const FOCUS_LIGHT: f32 = 0.65;
    /// needs-you: ANSI yellow toward ANSI red
    pub const NEEDS_YOU: f32 = 0.33;
    /// diff line grounds: the ground toward ANSI red / green
    pub const DIFF: f32 = 0.2;
    /// hairline (between blocks, inside cards): quieter than the border
    pub const HAIRLINE_DARK: f32 = 0.09;
    pub const HAIRLINE_LIGHT: f32 = 0.08;
    /// a selected block's command row (dark): a step above the selected lift
    pub const SELECTED_BAND_DARK: f32 = 0.1;
    /// the error wash's opacity behind a failed or interrupted block
    pub const ERROR_WASH: f32 = 0.1;
}

impl Theme {
    /// Fill for a surface that is part of the window ground (tab bar, side
    /// panels, split gutter, pane body): its own colour while the window is
    /// opaque; none while translucent, so the uniform ground shows through
    /// — Warp's tab bar, panels and panes have no fill of their own.
    pub fn ground(&self, c: Color) -> Color {
        if self.ground_alpha < 1.0 {
            c.with_alpha(0.0)
        } else {
            c
        }
    }

    /// A chip's fill (prompt chips): a 4 % lift of `bg`, opaque, so a
    /// translucent window keeps the chips dark and their text readable over
    /// whatever shows through (Warp's chips are solid too).
    pub fn chip_fill(&self) -> Color {
        self.bg.mix(self.fg, 0.04).with_alpha(1.0)
    }

    /// The autosuggestion's ghost text. On a translucent window the ground is
    /// lighter than `bg` (a white desktop under 50 % shows mid grey), where
    /// the ghost colour vanished: it moves toward `fg` there, as Warp's does.
    pub fn ghost_text(&self) -> Color {
        if self.ground_alpha < 1.0 {
            self.syntax.ghost.mix(self.fg, 0.45)
        } else {
            self.syntax.ghost
        }
    }

    /// The window ground (the frame's clear colour, straight alpha). Opaque:
    /// `bg`. Translucent, as Warp draws it: `surface_2` (bg + 10 % fg) at the
    /// window opacity, then `bg` at the window opacity over it — two layers,
    /// so the covered fraction is `1 − (1 − a)²`.
    pub fn window_ground(&self) -> Color {
        let a = self.ground_alpha;
        if a >= 1.0 {
            return self.bg;
        }
        // Warp's neutral_2: fg at alpha byte 25 (10 %) blended onto bg
        let surface_2 = self.bg.mix(self.fg.with_alpha(self.bg.a), 25.0 / 255.0);
        let out_a = a + a * (1.0 - a);
        let ch = |top: f32, bottom: f32| (a * top + (1.0 - a) * a * bottom) / out_a;
        Color {
            r: ch(self.bg.r, surface_2.r),
            g: ch(self.bg.g, surface_2.g),
            b: ch(self.bg.b, surface_2.b),
            a: out_a,
        }
    }

    /// The fill a pane in this theme (a pane's own colour scheme) draws
    /// over the window ground of `window`. Opaque: its `bg`. Translucent:
    /// the colour that turns `window`'s ground into this theme's ground with
    /// the least cover, so the pane stays as see-through as the window
    /// where the two grounds agree and only gains what its colour needs.
    pub fn pane_ground(&self, window: &Theme) -> Color {
        if self.ground_alpha >= 1.0 {
            return self.bg;
        }
        let (t, w) = (self.window_ground(), window.window_ground());
        // per channel, the least cover x with x·c + (1 − x)·w = t, c in 0..=1
        let need = |t: f32, w: f32| {
            if t > w {
                (t - w) / (1.0 - w)
            } else if t < w {
                (w - t) / w
            } else {
                0.0
            }
        };
        let x = need(t.r, w.r)
            .max(need(t.g, w.g))
            .max(need(t.b, w.b))
            .clamp(0.0, 1.0);
        if x <= 0.0 {
            return t.with_alpha(0.0);
        }
        let c = |t: f32, w: f32| (w + (t - w) / x).clamp(0.0, 1.0);
        Color {
            r: c(t.r, w.r),
            g: c(t.g, w.g),
            b: c(t.b, w.b),
            a: x,
        }
    }

    /// Parse a theme file: the short form (`background`, `foreground`,
    /// `selection`, `cursor`, `ansi`, `[colors]`) or the full token set.
    pub fn parse_toml(s: &str) -> Result<Self, toml::de::Error> {
        let table: toml::Table = toml::from_str(s)?;
        let mut theme: Theme = if table.contains_key("background") && !table.contains_key("bg") {
            let short: ShortTheme = toml::from_str(s)?;
            Self::from_short(short)?
        } else {
            toml::from_str(s)?
        };
        theme.settle();
        Ok(theme)
    }

    /// The surfaces text and marks are drawn on, opaque: the card, the
    /// overlay surface, the band, the selected lift and its command row,
    /// both layouts' grounds, and a failed block's wash over the card.
    pub fn text_surfaces(&self) -> [Color; 8] {
        let card = self.card().with_alpha(1.0);
        [
            card,
            self.surface.with_alpha(1.0),
            self.band().with_alpha(1.0),
            self.selected().with_alpha(1.0),
            self.selected_band().with_alpha(1.0),
            self.bg_chrome.with_alpha(1.0),
            self.bg.with_alpha(1.0),
            card.mix(self.error.with_alpha(1.0), self.error_wash().a),
        ]
    }

    /// Text and marks kept readable on every surface they are drawn on
    /// ([`Theme::text_surfaces`]): text (`text_bright`, `text_ui`,
    /// `text_dim`) and the colours of a result (`success`, `error`: words
    /// too, "exit 1") at 4.5:1; `warning` (glyphs, icons, dots; its few
    /// words lift themselves) at 3:1. Muted text is at 4.5:1 in a light
    /// theme, where a selected row is the darker ground and grey text faded
    /// into it, and at 3:1 in a dark one. A scheme's own
    /// colours may sit below that on the card or the selected lift it never
    /// had. Colours that already reach it are unchanged. The accent is the
    /// scheme's identity (cursor, gradient, fills) and is left as it is.
    pub(crate) fn settle(&mut self) {
        // `error` first: the wash under the others is made from it, and moves
        // with it a little less each time
        for _ in 0..8 {
            for s in self.text_surfaces() {
                self.error = self.error.with_min_contrast(s, 4.5);
            }
        }
        let muted = self.muted_floor();
        for _ in 0..2 {
            for s in self.text_surfaces() {
                for (c, floor) in [
                    (&mut self.text_bright, 4.5),
                    (&mut self.text_ui, 4.5),
                    (&mut self.text_dim, 4.5),
                    (&mut self.text_muted, muted),
                    (&mut self.success, 4.5),
                    (&mut self.warning, 3.0),
                ] {
                    *c = c.with_min_contrast(s, floor);
                }
            }
        }
    }

    /// The least contrast of muted text on the surfaces it is drawn on.
    fn muted_floor(&self) -> f32 {
        if self.is_light() { 4.5 } else { 3.0 }
    }

    /// This theme while the system asks for more contrast (macOS: Increase
    /// Contrast): grey text at 7:1 and the lines between and around things
    /// at 3:1, on every surface they are drawn on. The other colours stay.
    pub fn high_contrast(mut self) -> Theme {
        for _ in 0..2 {
            for s in self.text_surfaces() {
                for c in [&mut self.text_dim, &mut self.text_muted] {
                    *c = c.with_min_contrast(s, 7.0);
                }
            }
        }
        let grounds = [
            self.bg,
            self.bg_chrome,
            self.surface,
            self.card(),
            self.selected(),
        ];
        // a line may be translucent: its colour as it shows over the ground
        let line = |c: Color| {
            let mut c = self.bg.with_alpha(1.0).mix(c.with_alpha(1.0), c.a);
            for g in grounds {
                c = c.with_min_contrast(g.with_alpha(1.0), 3.0);
            }
            c
        };
        let (border, inactive, hairline) = (
            line(self.border),
            line(self.pane_border_inactive),
            line(self.hairline()),
        );
        self.border = border;
        self.pane_border_inactive = inactive;
        self.tokens.hairline = Some(hairline);
        self
    }

    /// A theme worked out from a short-form file, then its `[colors]`
    /// overrides applied by field name.
    fn from_short(short: ShortTheme) -> Result<Self, toml::de::Error> {
        use serde::de::Error as _;
        let mut theme = Self::derive(
            &short.name,
            short.background,
            short.foreground,
            short.selection,
            short.cursor,
            short.ansi,
        );
        theme.background_image = short.background_image;
        if short.colors.is_empty() {
            return Ok(theme);
        }
        let mut table = toml::Table::try_from(&theme).map_err(toml::de::Error::custom)?;
        let mut tokens = toml::Table::new();
        for (key, value) in short.colors {
            if Tokens::NAMES.contains(&key.as_str()) {
                tokens.insert(key, value);
            } else if let Some(syntax) = key.strip_prefix("syntax.") {
                match table.get_mut("syntax").and_then(|v| v.as_table_mut()) {
                    Some(t) if t.contains_key(syntax) => {
                        t.insert(syntax.to_string(), value);
                    }
                    _ => return Err(toml::de::Error::custom(format!("unknown colour {key:?}"))),
                }
            } else if key != "ansi" && key != "name" && table.get(&key).is_some_and(|v| v.is_str())
            {
                table.insert(key, value);
            } else {
                return Err(toml::de::Error::custom(format!("unknown colour {key:?}")));
            }
        }
        if !tokens.is_empty() {
            table.insert("colors".into(), toml::Value::Table(tokens));
        }
        let mut out: Theme = table.try_into()?;
        out.ground_alpha = 1.0;
        Ok(out)
    }

    /// The whole token set worked out from a ground `bg`, text `fg`, a
    /// selection, an optional cursor and the ANSI colours (the cards
    /// design's theme model).
    pub fn derive(
        name: &str,
        bg: Color,
        fg: Color,
        selection: Option<Color>,
        cursor: Option<Color>,
        ansi: [Color; 16],
    ) -> Self {
        let light = bg.luminance() > 0.5;
        let pick = |dark: f32, lite: f32| if light { lite } else { dark };
        let card = if light {
            bg.mix(Color::WHITE, mix::CARD_LIGHT)
        } else {
            bg.mix(fg, mix::CARD_DARK)
        };
        let raised = if light {
            bg.mix(Color::WHITE, mix::RAISED_LIGHT)
        } else {
            bg.mix(fg, mix::RAISED_DARK)
        };
        let border = bg.mix(fg, pick(mix::BORDER_DARK, mix::BORDER_LIGHT));
        let toward = if light { Color::BLACK } else { Color::WHITE };
        let accent = cursor.unwrap_or_else(|| desaturate(ansi[4], 0.6));
        let dim = bg.mix(fg, mix::DIM).with_min_contrast(card, 4.5);
        let muted = bg
            .mix(fg, pick(mix::MUTED_DARK, mix::MUTED_LIGHT))
            .with_min_contrast(card, 4.5);
        Theme {
            name: name.to_string(),
            bg,
            bg_chrome: bg.mix(fg, mix::CHROME),
            bg_gutter: bg,
            surface: raised,
            border,
            pane_border_inactive: border,
            fg,
            text_bright: fg.mix(toward, mix::STRONG),
            text_ui: fg,
            text_dim: dim,
            text_muted: muted,
            accent,
            success: ansi[2],
            error: ansi[1],
            warning: ansi[3].mix(ansi[1], mix::NEEDS_YOU),
            cursor: cursor.unwrap_or(accent),
            selection: selection.unwrap_or_else(|| accent.with_alpha(0.35)),
            search_match: ansi[3],
            search_active: ansi[3].mix(ansi[1], 0.5),
            syntax: SyntaxColors {
                command: accent,
                flag: ansi[12],
                string: ansi[3],
                ghost: bg.mix(fg, 0.4),
            },
            ansi,
            background_image: None,
            bg_gradient: None,
            accent_gradient: None,
            ground_alpha: 1.0,
            tokens: Tokens::default(),
        }
    }

    /// A pane card's fill (cards layout).
    pub fn card(&self) -> Color {
        self.tokens.card.unwrap_or_else(|| {
            if self.is_light() {
                self.bg.mix(Color::WHITE, mix::CARD_LIGHT)
            } else {
                self.bg.mix(self.fg, mix::CARD_DARK)
            }
        })
    }

    /// A pane card's fill as drawn: the card colour, at the window's
    /// opacity while it is translucent (a card is a surface on the ground,
    /// not part of it, so it keeps showing as a card).
    pub fn card_fill(&self) -> Color {
        let c = self.card();
        if self.ground_alpha < 1.0 {
            c.with_alpha(self.ground_alpha)
        } else {
            c
        }
    }

    /// A selected row's or the active pill's fill.
    pub fn selected(&self) -> Color {
        self.tokens.selected.unwrap_or_else(|| {
            let t = if self.is_light() {
                mix::SELECTED_LIGHT
            } else {
                mix::SELECTED_DARK
            };
            self.bg.mix(self.fg, t)
        })
    }

    /// A block's command row, over the card.
    pub fn band(&self) -> Color {
        self.tokens.band.unwrap_or_else(|| {
            let t = if self.is_light() {
                mix::BAND_LIGHT
            } else {
                mix::BAND_DARK
            };
            if self.is_light() {
                self.card().mix(self.fg, t)
            } else {
                self.bg.mix(self.fg, t)
            }
        })
    }

    /// A block's command row as drawn: the band, at the window's opacity
    /// while it is translucent (as [`Theme::card_fill`]).
    pub fn band_fill(&self) -> Color {
        let c = self.band();
        if self.ground_alpha < 1.0 {
            c.with_alpha(self.ground_alpha)
        } else {
            c
        }
    }

    /// The focused card's border: the card toward the accent (on a dark
    /// ground, the accent halfway to ANSI blue, so a grey accent still
    /// reads as a focus colour).
    pub fn focus(&self) -> Color {
        self.tokens.focus.unwrap_or_else(|| {
            if self.is_light() {
                self.card().mix(self.accent, mix::FOCUS_LIGHT)
            } else {
                self.card()
                    .mix(self.accent.mix(self.working(), 0.5), mix::FOCUS_DARK)
            }
        })
    }

    /// Something running: ANSI blue.
    pub fn working(&self) -> Color {
        self.tokens.working.unwrap_or(self.ansi[4])
    }

    /// A removed diff line's ground.
    pub fn diff_removed(&self) -> Color {
        self.tokens
            .diff_removed
            .unwrap_or_else(|| self.bg.mix(self.ansi[1], mix::DIFF))
    }

    /// An added diff line's ground.
    pub fn diff_added(&self) -> Color {
        self.tokens
            .diff_added
            .unwrap_or_else(|| self.bg.mix(self.ansi[2], mix::DIFF))
    }

    /// The quiet 1 px line above each block and inside cards (the spec's
    /// `subtle`; `border` is the louder one around panes and overlays).
    pub fn hairline(&self) -> Color {
        self.tokens.hairline.unwrap_or_else(|| {
            let t = if self.is_light() {
                mix::HAIRLINE_LIGHT
            } else {
                mix::HAIRLINE_DARK
            };
            self.bg.mix(self.fg, t)
        })
    }

    /// A selected block's command row: a step above the `selected` lift on
    /// a dark ground; the band on a light one (the lift is the darker there).
    pub fn selected_band(&self) -> Color {
        self.tokens.selected_band.unwrap_or_else(|| {
            if self.is_light() {
                self.band()
            } else {
                self.bg.mix(self.fg, mix::SELECTED_BAND_DARK)
            }
        })
    }

    /// The wash behind a failed or interrupted block: the error colour at
    /// 10 %, drawn over the block's ground.
    pub fn error_wash(&self) -> Color {
        self.tokens
            .error_wash
            .unwrap_or_else(|| self.error.with_alpha(mix::ERROR_WASH))
    }

    /// The window ground for a layout: `bg_chrome` in cards (the panes are
    /// cards on it), `bg` in classic (the panes are the ground).
    pub fn layout_ground(&self, cards: bool) -> Color {
        if cards { self.bg_chrome } else { self.bg }
    }

    /// True when the terminal ground is bright enough to want dark text.
    pub fn is_light(&self) -> bool {
        self.bg.luminance() > 0.5
    }
}

impl Default for Theme {
    fn default() -> Self {
        builtin::graphite()
    }
}

/// Builtin theme names, in picker display order.
pub const BUILTIN_NAMES: [&str; builtin::SOURCES.len()] = {
    let mut out = [""; builtin::SOURCES.len()];
    let mut i = 0;
    while i < out.len() {
        out[i] = builtin::SOURCES[i].0;
        i += 1;
    }
    out
};

/// Extensions probed in `~/.config/rift/themes/`, in precedence order.
const USER_THEME_EXTS: [&str; 3] = ["toml", "yaml", "yml"];

/// Resolve a theme by config name: `~/.config/rift/themes/<name>.{toml,yaml,yml}`
/// first (a file named like a builtin replaces it, so a Warp `dracula.yaml`
/// imported before Dracula became a builtin keeps showing), then the
/// builtin, else Graphite.
///
/// `.yaml`/`.yml` files are read as Warp themes (see [`parse_warp_yaml`]).
pub fn load_by_name(name: &str) -> Theme {
    try_load_by_name(name).unwrap_or_else(|e| {
        log::warn!("theme {name:?}: {e}; using Graphite");
        builtin::graphite()
    })
}

/// `load_by_name` without the fallback: why the theme could not be loaded
/// (no such theme, or the file's parse error).
pub fn try_load_by_name(name: &str) -> Result<Theme, String> {
    try_load_in(crate::config::themes_dir().as_deref(), name)
}

/// [`try_load_by_name`] over the themes directory `dir`.
fn try_load_in(dir: Option<&std::path::Path>, name: &str) -> Result<Theme, String> {
    let mut error = None;
    if let Some(dir) = dir {
        for ext in USER_THEME_EXTS {
            let path = dir.join(format!("{name}.{ext}"));
            let Ok(src) = std::fs::read_to_string(&path) else {
                continue;
            };
            let parsed = if ext == "toml" {
                Theme::parse_toml(&src).map_err(|e| e.to_string())
            } else {
                parse_warp_yaml(name, &src)
            };
            match parsed {
                Ok(mut t) => {
                    // A relative wallpaper path is relative to the themes dir.
                    if let Some(img) = t.background_image.as_mut() {
                        let p = std::path::Path::new(&img.path);
                        if p.is_relative() {
                            img.path = dir.join(p).to_string_lossy().into_owned();
                        }
                    }
                    return Ok(t);
                }
                Err(e) => {
                    // one line (toasts): the TOML error's location line and
                    // its message, without the source excerpt between
                    let lines: Vec<&str> = e.lines().filter(|l| !l.trim().is_empty()).collect();
                    let short = match (lines.first(), lines.last()) {
                        (Some(first), Some(last)) if lines.len() > 1 => {
                            format!("{} ({})", last.trim(), first.trim())
                        }
                        _ => e.trim().to_string(),
                    };
                    error = Some(format!("{name}.{ext}: {short}"));
                }
            }
        }
    }
    match (error, builtin::by_name(name)) {
        (Some(e), _) => Err(e),
        (None, Some(t)) => Ok(t),
        (None, None) => Err("not found".into()),
    }
}

/// The picker's label for each of `names` (`available_themes`): the theme's
/// own name; a file that does not load says so instead of showing the
/// fallback's name, and a name several files share carries the file stem.
pub fn picker_labels(names: &[String]) -> Vec<String> {
    let base: Vec<String> = names
        .iter()
        .map(|n| match try_load_by_name(n) {
            Ok(t) => t.name,
            Err(_) => format!("{n} (invalid theme file)"),
        })
        .collect();
    base.iter()
        .zip(names)
        .map(|(label, stem)| {
            if base.iter().filter(|l| *l == label).count() > 1 {
                format!("{label} ({stem})")
            } else {
                label.clone()
            }
        })
        .collect()
}

/// Names available in the theme picker: builtins (in order) then user theme
/// file stems, deduped and sorted.
pub fn available_themes() -> Vec<String> {
    let mut names: Vec<String> = BUILTIN_NAMES.iter().map(|s| s.to_string()).collect();
    let mut user: Vec<String> = Vec::new();
    if let Some(dir) = crate::config::themes_dir()
        && let Ok(entries) = std::fs::read_dir(dir)
    {
        for e in entries.flatten() {
            let p = e.path();
            let is_theme = p
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|ext| USER_THEME_EXTS.contains(&ext));
            if is_theme
                && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                && !names.iter().any(|n| n == stem)
            {
                user.push(stem.to_string());
            }
        }
    }
    user.sort();
    user.dedup();
    names.extend(user);
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        let c = Color::hex("#569cd6").unwrap();
        assert_eq!(c.to_hex(), "#569cd6");
        let c = Color::hex("#ffffff80").unwrap();
        assert!((c.a - 0.502).abs() < 0.01);
        assert!(Color::hex("nope").is_err());
        assert!(Color::hex("#+12345").is_err());
        assert!(Color::hex("#-12345").is_err());
    }

    #[test]
    fn builtin_themes_parse() {
        for t in builtin::all() {
            // serialize → parse round trip keeps every token
            let s = toml::to_string(&t).unwrap();
            let back = Theme::parse_toml(&s).unwrap();
            assert_eq!(back.accent, t.accent, "{}", t.name);
            assert_eq!(back.ansi[1], t.ansi[1], "{}", t.name);
            assert!(back.background_image.is_none(), "{}", t.name);
        }
        assert_eq!(builtin::all().len(), BUILTIN_NAMES.len());
    }

    #[test]
    fn window_ground_matches_warp_layers() {
        let mut t = Theme::default();
        assert_eq!(t.window_ground(), t.bg);
        assert_eq!(t.ground(t.bg_chrome), t.bg_chrome);
        t.ground_alpha = 0.5;
        let g = t.window_ground();
        // two stacked layers at 0.5 cover 0.75
        assert!((g.a - 0.75).abs() < 1e-6);
        // composite over black: 0.5·bg + 0.25·surface_2, surface_2 = bg + ~10 % fg
        let surface_2 = t.bg.r + (t.fg.r - t.bg.r) * (25.0 / 255.0);
        assert!((g.r * g.a - (0.5 * t.bg.r + 0.25 * surface_2)).abs() < 1e-5);
        // ground surfaces draw nothing of their own while translucent
        assert_eq!(t.ground(t.bg_chrome).a, 0.0);
    }

    #[test]
    fn a_pane_ground_turns_the_window_ground_into_its_own() {
        let mut window = Theme::default();
        let mut pane = builtin::tokyo_night();
        // opaque: the pane's own bg
        assert_eq!(pane.pane_ground(&window), pane.bg);
        window.ground_alpha = 0.6;
        pane.ground_alpha = 0.6;
        // the same theme adds no cover: the pane stays as see-through
        assert_eq!(window.pane_ground(&window).a, 0.0);
        // another theme: drawn over the window ground, the colour is the
        // pane theme's ground, with cover below full
        let (fill, w, t) = (
            pane.pane_ground(&window),
            window.window_ground(),
            pane.window_ground(),
        );
        assert!(fill.a > 0.0 && fill.a < 1.0, "{fill:?}");
        for (c, w, t) in [(fill.r, w.r, t.r), (fill.g, w.g, t.g), (fill.b, w.b, t.b)] {
            assert!((c * fill.a + w * (1.0 - fill.a) - t).abs() < 1e-4);
        }
    }

    #[test]
    fn chips_and_ghost_stay_readable_on_a_translucent_window() {
        let mut t = Theme::default();
        let opaque_ghost = t.ghost_text();
        assert_eq!(opaque_ghost, t.syntax.ghost);
        t.ground_alpha = 0.5;
        // the chip keeps a solid ground whatever shows through
        assert_eq!(t.chip_fill().a, 1.0);
        assert!(t.chip_fill().luminance() < 0.05);
        // the ghost moves toward the text colour, away from the lighter ground
        assert!(t.ghost_text().luminance() > opaque_ghost.luminance());
    }

    #[test]
    fn mix_and_luminance() {
        let mid = Color::BLACK.mix(Color::WHITE, 0.5);
        assert!((mid.r - 0.5).abs() < 1e-6 && (mid.a - 1.0).abs() < 1e-6);
        assert_eq!(Color::BLACK.mix(Color::WHITE, 0.0), Color::BLACK);
        assert_eq!(Color::BLACK.mix(Color::WHITE, 2.0), Color::WHITE, "clamped");
        assert!(Color::WHITE.luminance() > 0.999);
        assert!(Color::BLACK.luminance() < 1e-6);
        // WCAG reference: #767676 on white is ~4.54:1
        assert!((contrast(Color::hex("#767676").unwrap(), Color::WHITE) - 4.54).abs() < 0.02);
    }

    /// WCAG 2.x contrast ratio, 1.0..=21.0.
    fn contrast(a: Color, b: Color) -> f32 {
        a.contrast(b)
    }

    #[test]
    fn min_contrast_lifts_only_unreadable_text() {
        let bg = Color::hex("#1e1e1e").unwrap();
        // already readable, or the option off: unchanged
        let fg = Color::hex("#d4d4d4").unwrap();
        assert_eq!(fg.with_min_contrast(bg, 4.5), fg);
        let dark = Color::hex("#303030").unwrap();
        assert_eq!(dark.with_min_contrast(bg, 1.0), dark);
        // dark grey on a dark ground lightens just enough, keeping alpha
        let lifted = dark.with_alpha(0.66).with_min_contrast(bg, 4.5);
        assert!(contrast(lifted, bg) >= 4.5, "{:.2}", contrast(lifted, bg));
        assert!(contrast(lifted, bg) < 4.7, "a minimal change");
        assert!(lifted.luminance() > dark.luminance());
        assert_eq!(lifted.a, 0.66);
        // on a light ground the same grey darkens
        let light_bg = Color::hex("#f5f5f5").unwrap();
        let pale = Color::hex("#e0e0e0").unwrap();
        let darker = pale.with_min_contrast(light_bg, 7.0);
        assert!(contrast(darker, light_bg) >= 7.0);
        assert!(darker.luminance() < pale.luminance());
        // a mid grey ground cannot reach 21: the better extreme
        let grey = Color::hex("#777777").unwrap();
        let best = grey.with_min_contrast(grey, 21.0);
        assert_eq!(best, Color::BLACK);
    }

    #[test]
    fn light_default_is_light_and_readable() {
        let t = builtin::light_default();
        assert!(t.is_light());
        assert!(!builtin::dark_default().is_light());

        let bg = t.bg;
        assert!(
            contrast(t.fg, bg) >= 7.0,
            "fg {} on bg: {:.2}:1",
            t.fg.to_hex(),
            contrast(t.fg, bg)
        );
        for (label, c) in [
            ("text_bright", t.text_bright),
            ("text_ui", t.text_ui),
            ("text_dim", t.text_dim),
        ] {
            assert!(contrast(c, bg) >= 4.5, "{label}: {:.2}:1", contrast(c, bg));
        }
        assert!(
            contrast(t.text_muted, bg) >= 3.0,
            "text_muted: {:.2}:1",
            contrast(t.text_muted, bg)
        );
        for (label, c) in [
            ("accent", t.accent),
            ("success", t.success),
            ("error", t.error),
            ("warning", t.warning),
            ("syntax.command", t.syntax.command),
            ("syntax.flag", t.syntax.flag),
            ("syntax.string", t.syntax.string),
        ] {
            assert!(contrast(c, bg) >= 4.5, "{label}: {:.2}:1", contrast(c, bg));
        }

        // inverted surface ramp: chrome sinks toward white, surface lifts to white
        assert!(t.bg_chrome.luminance() < t.bg.luminance());
        assert!(t.surface.luminance() >= t.bg.luminance());
    }

    #[test]
    fn background_image_parses_from_toml_and_defaults_to_none() {
        let base = builtin::LIGHT_DEFAULT;
        let with_img = format!("{base}\n[background_image]\npath = \"wall.png\"\nopacity = 0.5\n");
        let t = Theme::parse_toml(&with_img).unwrap();
        let img = t.background_image.unwrap();
        assert_eq!(img.path, "wall.png");
        assert!((img.opacity - 0.5).abs() < 1e-6);

        assert!(Theme::parse_toml(base).unwrap().background_image.is_none());

        // opacity is optional and defaults to fully opaque
        let no_opacity = format!("{base}\n[background_image]\npath = \"wall.png\"\n");
        let img = Theme::parse_toml(&no_opacity)
            .unwrap()
            .background_image
            .unwrap();
        assert!((img.opacity - 1.0).abs() < 1e-6);
    }

    #[test]
    fn available_themes_lists_builtins_first_in_order() {
        let names = available_themes();
        assert_eq!(&names[..BUILTIN_NAMES.len()], &BUILTIN_NAMES[..]);
        let mut deduped = names.clone();
        deduped.sort();
        deduped.dedup();
        assert_eq!(deduped.len(), names.len(), "no duplicate stems");
    }

    /// Every builtin: parses, reads as dark or light as its ground says,
    /// and keeps text readable on its ground.
    #[test]
    fn every_builtin_is_readable() {
        assert!(BUILTIN_NAMES.len() >= 13);
        for name in BUILTIN_NAMES {
            let t = builtin::by_name(name).unwrap();
            let light = name.contains("light") || name.contains("latte") || name == "paper";
            assert_eq!(t.is_light(), light, "{name}");
            // the colour ANSI slots stay visible on the ground (black and
            // white are the ground's own shade on one side or the other);
            // the schemes keep their upstream values, whose light yellows
            // sit near 2.2:1. light-default mirrors Warp's own (yellow
            // 1.3:1, user decision 2026-10-16) and is left as Warp has it.
            if name != "light-default" {
                for i in (1..7).chain(9..15) {
                    let r = contrast(t.ansi[i], t.bg);
                    assert!(r >= 2.0, "{name} ansi {i}: {r:.2}:1");
                }
            }
            for (label, c, floor) in [
                ("fg", t.fg, 4.5),
                ("text_ui", t.text_ui, 4.5),
                ("text_dim", t.text_dim, 3.0),
                ("text_muted", t.text_muted, 2.5),
                ("accent", t.accent, 3.0),
                ("error", t.error, 3.0),
            ] {
                let r = contrast(c, t.bg);
                assert!(r >= floor, "{name} {label}: {r:.2}:1");
            }
        }
        // a new builtin resolves by its name, with spaces, in any case
        assert_eq!(
            builtin::by_name("Solarized Light").unwrap().name,
            "Solarized Light"
        );
        assert!(builtin::by_name("solarized").is_none());
    }

    #[test]
    fn a_user_file_named_like_a_builtin_replaces_it() {
        let dir = std::env::temp_dir().join(format!("rift-theme-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mine =
            builtin::DARK_DEFAULT.replace("name = \"Dark Default\"", "name = \"My Dracula\"");
        std::fs::write(dir.join("dracula.toml"), mine).unwrap();
        assert_eq!(
            try_load_in(Some(&dir), "dracula").unwrap().name,
            "My Dracula"
        );
        // no file: the builtin
        assert_eq!(try_load_in(Some(&dir), "nord").unwrap().name, "Nord");
        // a broken file says so instead of quietly showing the builtin
        std::fs::write(dir.join("monokai.toml"), "name = ").unwrap();
        assert!(
            try_load_in(Some(&dir), "monokai")
                .unwrap_err()
                .contains("monokai.toml")
        );
        assert_eq!(try_load_in(None, "dracula").unwrap().name, "Dracula");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_by_name_resolves_builtins() {
        assert_eq!(load_by_name("light-default").name, "Light Default");
        assert_eq!(load_by_name("Light Default").name, "Light Default");
        assert_eq!(load_by_name("dark-default").name, "Dark Default");
        assert_eq!(
            load_by_name("definitely-not-a-theme").name,
            "Graphite",
            "unknown falls back"
        );
    }

    /// Distance between two colours: the largest channel difference, 0..=255.
    fn off(a: Color, hex: &str) -> u8 {
        let b = Color::hex(hex).unwrap();
        let d = |x: f32, y: f32| ((x - y).abs() * 255.0).round() as u8;
        d(a.r, b.r).max(d(a.g, b.g)).max(d(a.b, b.b))
    }

    /// Graphite and Paper, worked out from their short files, land on the
    /// cards design's colours (ThemeModel and Light boards, 2026-11-30)
    /// within 4/255 a channel (the state and focus colours, which the boards
    /// picked by eye, within 24/255).
    #[test]
    fn graphite_and_paper_derive_the_boards_colours() {
        let g = builtin::graphite();
        for (label, c, hex) in [
            ("chrome", g.bg_chrome, "#0d0d0f"),
            ("card", g.card(), "#111113"),
            ("raised", g.surface, "#18181b"),
            ("selected", g.selected(), "#1d1d21"),
            ("border", g.border, "#222226"),
            ("band", g.band(), "#1a1a1d"),
            ("text_strong", g.text_bright, "#ededf0"),
            ("muted", g.text_muted, "#8b8b93"),
            ("accent", g.accent, "#a7b4c6"),
            ("focus", g.focus(), "#55657c"),
            ("working", g.working(), "#7b93d6"),
            ("needs_you", g.warning, "#e3a64a"),
            ("failed", g.error, "#e5706a"),
            ("done", g.success, "#5fb37a"),
            ("diff_removed", g.diff_removed(), "#3a1f21"),
            ("diff_added", g.diff_added(), "#1b3324"),
        ] {
            let d = off(c, hex);
            assert!(d <= 24, "graphite {label}: {} vs {hex} ({d})", c.to_hex());
            if !matches!(
                label,
                "focus" | "needs_you" | "diff_removed" | "diff_added" | "muted"
            ) {
                assert!(d <= 4, "graphite {label}: {} vs {hex} ({d})", c.to_hex());
            }
        }
        let p = builtin::paper();
        assert!(p.is_light());
        for (label, c, hex) in [
            ("chrome", p.bg_chrome, "#efeeea"),
            ("card", p.card(), "#fdfdfc"),
            ("selected", p.selected(), "#e4e2dd"),
            ("border", p.border, "#e0ded9"),
            ("band", p.band(), "#f1f0ec"),
            ("text_strong", p.text_bright, "#17171a"),
            // (the board's #6e6e76 read 3.95:1 on a selected row)
            ("muted", p.text_muted, "#666667"),
            ("accent", p.accent, "#3f5a80"),
            ("focus", p.focus(), "#7d8ea8"),
        ] {
            let d = off(c, hex);
            assert!(d <= 12, "paper {label}: {} vs {hex} ({d})", c.to_hex());
        }
        // text stays readable on the card in both
        for t in [&g, &p] {
            assert!(t.text_muted.contrast(t.card()) >= 4.5, "{}", t.name);
            assert!(t.text_dim.contrast(t.card()) >= 4.5, "{}", t.name);
        }
    }

    /// The short form: four colours and ANSI make a whole theme, and
    /// `[colors]` overrides a field or a derived colour by name; an unknown
    /// name is an error, not a silent no-op.
    #[test]
    fn a_short_theme_derives_the_rest_and_takes_overrides() {
        let base = "name = \"Mine\"\nbackground = \"#101010\"\nforeground = \"#e0e0e0\"\nansi = [\"#000000\", \"#cc3333\", \"#33cc33\", \"#cccc33\", \"#3366cc\", \"#cc33cc\", \"#33cccc\", \"#cccccc\", \"#555555\", \"#ff5555\", \"#55ff55\", \"#ffff55\", \"#5588ff\", \"#ff55ff\", \"#55ffff\", \"#ffffff\"]\n";
        let t = Theme::parse_toml(base).unwrap();
        assert_eq!(t.name, "Mine");
        assert_eq!(t.bg.to_hex(), "#101010");
        // the ANSI red, lifted to read as text; the palette keeps its own
        assert_eq!(t.error.to_hex(), "#d96868");
        assert_eq!(t.ansi[1].to_hex(), "#cc3333");
        // no cursor: the accent is ANSI blue, desaturated
        assert_ne!(t.accent.to_hex(), "#3366cc");
        assert_eq!(t.cursor.to_hex(), t.accent.to_hex());
        assert!(t.tokens.is_empty());

        let with = format!(
            "{base}[colors]\naccent = \"#ff8800\"\ncard = \"#202020\"\n\"syntax.flag\" = \"#123456\"\n"
        );
        let t = Theme::parse_toml(&with).unwrap();
        assert_eq!(t.accent.to_hex(), "#ff8800");
        assert_eq!(t.card().to_hex(), "#202020");
        assert_eq!(t.syntax.flag.to_hex(), "#123456");
        // the derived colours that read the accent follow the override
        assert_ne!(
            t.focus().to_hex(),
            Theme::parse_toml(base).unwrap().focus().to_hex()
        );

        let bad = format!("{base}[colors]\nacent = \"#ff8800\"\n");
        let e = Theme::parse_toml(&bad).unwrap_err().to_string();
        assert!(e.contains("acent"), "{e}");
        assert!(Theme::parse_toml(&format!("{base}bogus = 1\n")).is_err());
    }

    /// A full-form theme may name the cards design's colours in `[colors]`
    /// too; without them they are worked out.
    #[test]
    fn a_full_theme_takes_card_colours() {
        let nord = include_str!("nord.toml");
        let t = builtin::by_name("nord").unwrap();
        assert!(t.tokens.is_empty());
        assert_eq!(t.card().to_hex(), t.bg.mix(t.fg, 0.03).to_hex());
        let src = format!("{nord}\n[colors]\ncard = \"#222222\"\n");
        assert_eq!(Theme::parse_toml(&src).unwrap().card().to_hex(), "#222222");
        let src = format!("{nord}\n[colors]\ncrad = \"#222222\"\n");
        assert!(Theme::parse_toml(&src).is_err());
    }

    /// Every role a view reads, by name, for theme `t`.
    fn roles(t: &Theme) -> Vec<(&'static str, Color)> {
        vec![
            ("ground_cards", t.layout_ground(true)),
            ("ground_classic", t.layout_ground(false)),
            ("card", t.card()),
            ("surface", t.surface),
            ("band", t.band()),
            ("selected", t.selected()),
            ("selected_band", t.selected_band()),
            ("hairline", t.hairline()),
            ("border", t.border),
            ("text_bright", t.text_bright),
            ("text_ui", t.text_ui),
            ("text_dim", t.text_dim),
            ("text_muted", t.text_muted),
            ("accent", t.accent),
            ("success", t.success),
            ("error", t.error),
            ("warning", t.warning),
            ("error_wash", t.error_wash()),
        ]
    }

    /// The Rift desktop spec's tokens (Stitch redesign, section 1), dark
    /// and light: dark-default and light-default carry them exactly.
    #[test]
    fn default_themes_carry_the_spec_tokens() {
        let spec_dark = [
            ("ground_cards", "#000000"),
            ("ground_classic", "#050505"),
            ("card", "#0b0b0c"),
            ("surface", "#1e1e1e"),
            ("band", "#141416"),
            ("selected", "#1a1a1d"),
            ("selected_band", "#1e1e1e"),
            ("hairline", "#1c1c1f"),
            ("border", "#262629"),
            ("text_bright", "#ffffff"),
            ("text_ui", "#e6e6e6"),
            ("text_dim", "#9b9b9b"),
            ("text_muted", "#828282"),
            ("accent", "#19aad8"),
            ("success", "#1ca05a"),
            ("error", "#ff8272"),
            ("warning", "#e5a01a"),
        ];
        let spec_light = [
            ("ground_cards", "#ececef"),
            ("ground_classic", "#f8f8fa"),
            ("card", "#ffffff"),
            ("surface", "#ffffff"),
            ("band", "#f1f1f4"),
            ("selected", "#e4e4e9"),
            ("selected_band", "#f1f1f4"),
            ("hairline", "#e4e4e7"),
            ("border", "#d4d4d8"),
            ("text_bright", "#09090b"),
            ("text_ui", "#18181b"),
            ("text_dim", "#52525b"),
            // darker than the spec's #71717a: 4.5:1 on a selected row
            ("text_muted", "#66666e"),
            ("accent", "#0369a1"),
            ("success", "#166534"),
            ("error", "#991b1b"),
            ("warning", "#b45309"),
        ];
        for (t, spec) in [
            (builtin::dark_default(), &spec_dark),
            (builtin::light_default(), &spec_light),
        ] {
            let got = roles(&t);
            for (role, hex) in spec {
                let c = got.iter().find(|(r, _)| r == role).unwrap().1;
                assert_eq!(c.to_hex(), *hex, "{} {role}", t.name);
            }
            // the wash: the error colour at 10 %
            let w = t.error_wash();
            assert!((w.a - 0.1).abs() < 0.01, "{} error_wash {}", t.name, w.a);
            assert_eq!(w.with_alpha(1.0).to_hex(), t.error.to_hex());
        }
    }

    /// Every builtin resolves every role the redesign reads (opaque, except
    /// the error wash and a scheme's translucent border), the block roles stay apart from the card they sit
    /// on, and dim text keeps 4.5:1 on every surface it is drawn on.
    #[test]
    fn every_builtin_resolves_every_role() {
        for name in BUILTIN_NAMES {
            let t = builtin::by_name(name).unwrap();
            for (role, c) in roles(&t) {
                match role {
                    "error_wash" => assert!((c.a - 0.1).abs() < 0.01, "{name} {role}: {}", c.a),
                    // several schemes draw their border as the text at low alpha
                    "border" => assert!(c.a > 0.0, "{name} border is invisible"),
                    _ => assert!((c.a - 1.0).abs() < 0.01, "{name} {role}: alpha {}", c.a),
                }
            }
            let card = t.card();
            for (role, c) in [
                ("band", t.band()),
                ("selected", t.selected()),
                ("selected_band", t.selected_band()),
                ("hairline", t.hairline()),
            ] {
                assert_ne!(c.to_hex(), card.to_hex(), "{name} {role} equals the card");
            }
            assert_ne!(
                t.selected_band().to_hex(),
                t.selected().to_hex(),
                "{name}: a selected block's header shows on its lift"
            );
            assert_readable_everywhere(name, &t);
        }
    }

    const SURFACE_NAMES: [&str; 8] = [
        "card",
        "surface",
        "band",
        "selected",
        "selected_band",
        "ground_cards",
        "ground_classic",
        "error_wash",
    ];

    /// Text, `success` and `error` (words too) at 4.5:1, muted text (4.5:1
    /// in a light theme) and the other marks at 3:1, on every surface they
    /// are drawn on.
    fn assert_readable_everywhere(name: &str, t: &Theme) {
        for (surface, s) in SURFACE_NAMES.iter().zip(t.text_surfaces()) {
            for (role, c, floor) in [
                ("text_bright", t.text_bright, 4.5),
                ("text_ui", t.text_ui, 4.5),
                ("text_dim", t.text_dim, 4.5),
                ("text_muted", t.text_muted, t.muted_floor()),
                ("accent", t.accent, 3.0),
                ("success", t.success, 4.5),
                ("error", t.error, 4.5),
                ("warning", t.warning, 3.0),
            ] {
                let r = c.contrast(s);
                assert!(r >= floor, "{name} {role} on {surface}: {r:.2}:1");
            }
        }
    }

    /// Increase Contrast: grey text reaches 7:1 and every line 3:1, on each
    /// ground, in each built-in theme; the rest of the theme is untouched.
    #[test]
    fn high_contrast_darkens_grey_text_and_lines() {
        for name in available_themes() {
            let plain = load_by_name(&name);
            let t = plain.clone().high_contrast();
            for (surface, s) in SURFACE_NAMES.iter().zip(t.text_surfaces()) {
                for (role, c) in [("text_dim", t.text_dim), ("text_muted", t.text_muted)] {
                    let r = c.contrast(s);
                    // (white or black where no colour reaches 7:1)
                    let best = Color::WHITE.contrast(s).max(Color::BLACK.contrast(s));
                    assert!(
                        r >= 6.99_f32.min(best - 0.01),
                        "{name} {role} on {surface}: {r:.2}"
                    );
                }
            }
            for (ground, g) in [
                ("bg", t.bg),
                ("chrome", t.bg_chrome),
                ("card", t.card()),
                ("selected", t.selected()),
            ] {
                for (role, c) in [
                    ("border", t.border),
                    ("hairline", t.hairline()),
                    ("pane border", t.pane_border_inactive),
                ] {
                    assert_eq!(c.a, 1.0, "{name} {role}");
                    let r = c.contrast(g);
                    assert!(r >= 2.99, "{name} {role} on {ground}: {r:.2}");
                }
            }
            assert_eq!((t.bg, t.fg, t.ansi), (plain.bg, plain.fg, plain.ansi));
            assert_eq!((t.accent, t.error), (plain.accent, plain.error));
        }
    }

    /// A user's theme written before the redesign (no `hairline`,
    /// `selected_band` or `error_wash`), full or short form, or imported
    /// from Warp: every role resolves, and its text and marks are lifted to
    /// readable where the scheme's own fall short.
    #[test]
    fn a_theme_without_the_new_roles_falls_back_readable() {
        let short = "name = \"Mine\"\nbackground = \"#2e3440\"\nforeground = \"#d8dee9\"\n\
                     ansi = [\"#3b4252\", \"#bf616a\", \"#a3be8c\", \"#ebcb8b\", \"#81a1c1\", \
                     \"#b48ead\", \"#88c0d0\", \"#e5e9f0\", \"#4c566a\", \"#bf616a\", \"#a3be8c\", \
                     \"#ebcb8b\", \"#81a1c1\", \"#b48ead\", \"#8fbcbb\", \"#eceff4\"]\n";
        let full = include_str!("nord.toml");
        // a scheme whose own muted text and error are too dark for the card
        let dim = full
            .replace("text_muted = ", "text_muted = \"#3b4252\" # was ")
            .replace("error = ", "error = \"#5a2a2e\" # was ");
        let warp = "background: \"#101010\"\nforeground: \"#e0e0e0\"\naccent: \"#7aa2f7\"\n\
                    terminal_colors:\n  normal:\n    black: \"#000000\"\n    red: \"#401010\"\n    green: \"#104010\"\n    yellow: \"#404010\"\n    blue: \"#101040\"\n    magenta: \"#401040\"\n    cyan: \"#104040\"\n    white: \"#c0c0c0\"\n  bright:\n    black: \"#202020\"\n    red: \"#501010\"\n    green: \"#105010\"\n    yellow: \"#505010\"\n    blue: \"#101050\"\n    magenta: \"#501050\"\n    cyan: \"#105050\"\n    white: \"#ffffff\"\n";
        for (label, t) in [
            ("short", Theme::parse_toml(short).unwrap()),
            ("full", Theme::parse_toml(full).unwrap()),
            ("dim", Theme::parse_toml(&dim).unwrap()),
            ("warp", warp::parse_warp_yaml("mine", warp).unwrap()),
        ] {
            assert!(t.tokens.hairline.is_none() && t.tokens.error_wash.is_none());
            assert_ne!(t.hairline().to_hex(), t.card().to_hex(), "{label}");
            assert_ne!(t.selected_band().to_hex(), t.selected().to_hex(), "{label}");
            assert!((t.error_wash().a - 0.1).abs() < 0.01, "{label}");
            assert_readable_everywhere(label, &t);
        }
        // the lift moved only what fell short
        let nord = Theme::parse_toml(full).unwrap();
        let lifted = Theme::parse_toml(&dim).unwrap();
        assert_ne!(lifted.text_muted.to_hex(), "#3b4252");
        assert_eq!(lifted.text_ui.to_hex(), nord.text_ui.to_hex());
    }
}
