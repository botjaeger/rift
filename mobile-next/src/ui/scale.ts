// The sizes every screen draws from: corners, spacing and the type scale. Pure (theme.ts gives the
// type scale its faces; the tests' stub gives it plain names).

/**
 * One corner per role: `inner` (what sits inside a control: the switch's thumb, the tile in the open
 * tab, Send in its field), `small` (the switch, a text button, a thumbnail), `control` (every filled
 * control 36 pt or taller, and a sheet's top corners), `menu` (a menu that holds tiles). Only a count
 * badge and a status dot are round (`round`): no control is a pill or a circle.
 */
export const radius = { inner: 4, small: 6, control: 8, menu: 12, round: 999 } as const;

/** The spacing steps: between a mark and its words, neighbours, an entry's padding, the page's margin, sections. */
export const space = { xs: 4, sm: 8, md: 12, lg: 20, xl: 28 } as const;

/**
 * The type scale: one title size, 16 for names and labels, 14 for the rest, 13 for JetBrains Mono.
 * `monoSmall` (12) is for thumbnails and the count badge only. Spread one into a style
 * (`{ ...font.name, color }`).
 */
export const typeScale = (ui: (weight: 400 | 500 | 600) => string, mono: string, monoMedium: string) =>
  ({
    title: { fontFamily: ui(600), fontSize: 28, lineHeight: 34, letterSpacing: -0.5 },
    name: { fontFamily: ui(600), fontSize: 16, lineHeight: 22, letterSpacing: -0.1 },
    label: { fontFamily: ui(500), fontSize: 16, lineHeight: 22, letterSpacing: -0.1 },
    body: { fontFamily: ui(400), fontSize: 16, lineHeight: 22, letterSpacing: -0.1 },
    nameSmall: { fontFamily: ui(600), fontSize: 14, lineHeight: 20 },
    labelSmall: { fontFamily: ui(500), fontSize: 14, lineHeight: 20 },
    bodySmall: { fontFamily: ui(400), fontSize: 14, lineHeight: 20 },
    mono: { fontFamily: mono, fontSize: 13, lineHeight: 19 },
    monoStrong: { fontFamily: monoMedium, fontSize: 13, lineHeight: 19 },
    monoSmall: { fontFamily: mono, fontSize: 12, lineHeight: 17 },
  }) as const;
