# Rift's website

The marketing site and docs for Rift, in `site/` of the Rift repo. Astro, static output, plain
CSS. Deployed to GitHub Pages by `.github/workflows/site.yml` (at the repo's root), on a push that
changes `site/`, `docs/` or the keymap.

## Develop

```sh
pnpm install      # pnpm downloads the Node version pinned in package.json (devEngines)
pnpm dev          # http://localhost:4321 (syncs the docs pages first)
pnpm check        # type-check (syncs the docs pages first)
pnpm test         # the docs transforms, key tables, feature rows and terminal comparison
pnpm build        # static site in dist/ (syncs the docs pages first)
```

`scripts/gates.sh site` (from the repo's root) runs install, test, check and build.

## Structure

- `src/layouts/Base.astro`: the head, nav and footer of every page. `src/layouts/Docs.astro`: a docs
  article (page list, search, "On this page", shortcut toggle, rendered Markdown).
- `src/pages/`: home, features, phone, performance, download, about, 404 and `docs/`.
- `src/styles/global.css`: the Rift Paper design system (`DESIGN.md`): colour tokens, type and the
  `st-*` classes. A style only one page needs stays in that page.
- `src/components/`: `Shot` (a screenshot of Rift), `Story` (the five steps on the phone), `Comparison`,
  `ComparisonLead` and `ComparisonTable` (Rift beside other terminals), `Package`, `PlatformTabs`,
  `Commands` (copy box), `DocsSearch`, `Icon` and `Logo`.
- `src/lib/`: `shots.ts` (every screenshot, its size and alt text), `comparison.ts`, `release.ts` and
  `downloads.ts` (what each platform downloads and types), `feature-rows.ts` (the table in
  `docs/functions.md`), `docs.ts`, `tabs.ts`, `url.ts`.

The site follows the system's light or dark appearance (`prefers-color-scheme`), screenshots too; it has
no switch of its own. Colours come from the tokens; code stays dark in both. `[data-for="mac|linux|win"]`
shows a variant for the visitor's system, and `js-only` hides a control that needs JavaScript when there
is none: the pages read in full without it.

## Screenshots

Every picture is Rift itself, in `public/shots/`: `<name>-dark.webp` and `<name>-light.webp`, at twice the
size in `src/lib/shots.ts`, and `<name>-narrow-…` for widths up to 680 px. Take the desktop ones with the
script driver ([docs/development.md](../docs/development.md#verifying-ui-changes)) and the phone ones in
the iOS simulator, with generic names (`project1`, `~/code`) and no account in view. The getting-started
page's picture is placed by `scripts/sync-docs.mjs` (`shot`), which stops when its line is gone.

## Terminal comparison

`src/data/terminal-comparison.json` holds every sample; the pages work their numbers out from it and
serve it as `/bench/results.json`. `public/bench/compare.sh` is the script visitors run. After a new
measurement, replace the data, then the wording in `src/lib/comparison.ts`: `pnpm test` fails when it
claims more than the numbers say. Always name the terminals that are faster.

## Release data

Download links, the version and the release date come from the latest release of
[botjaeger/rift-releases](https://github.com/botjaeger/rift-releases/releases) at build time
(`src/lib/release.ts`). Asset names carry the version, so the site rebuilds daily, on push, by hand,
or on a `repository_dispatch` event of type `release` to the Rift repo. The build fails if the API or an expected
asset is missing.

## Docs

`/docs/` renders the Markdown in `src/content/docs/`, with a search box over every section
(`/docs/search.json`, built from the same files).

- `getting-started.md`, `features.md`, `configuration.md` and `keyboard-shortcuts.md` are built from
  the repo's `docs/` by `scripts/sync-docs.mjs`, which `pnpm dev`, `check` and `build`
  run first. They are not committed (`.gitignore`): change the repo's docs, never these.
- The sync turns links to unpublished pages into plain text, drops "see …" pointers to them and
  bullets about Rift's own test switches, and stops with an error on a private path, a link to the
  private repo, or a reference it does not know how to clean up. Extend the lists at the top of
  `scripts/docs-transform.mjs` when it does; `pnpm test` checks those rules.
- In key tables (first column "Shortcut" or "Key") the sync writes a Windows and Linux version
  beside each macOS shortcut (`scripts/os-keys.mjs`, following the app's own rule: an action's
  chord without ⌘, its own Windows/Linux key where it has one, else ⌘ as Super). The keyboard
  shortcuts page shows a toggle for them. The
  sync also reads `crates/rift-core/src/keybindings.rs` from the checkout and stops if any Linux
  shortcut differs from the one the app shows.
- `phone.md` is written by hand from the Rift docs (Remote access); the sync never touches it.
- `/features/` shows the rows of the synced `features.md` table, grouped by the `prefixes` in
  `src/pages/features.astro`. The build fails when a row fits no group, so a new README feature
  needs a prefix there. The build also fails when a row names no shortcut or place for its label
  (`PLACES` in `src/lib/feature-rows.ts`).
- `/docs/` offers a few sections per page (`PICKS` in `src/pages/docs/index.astro`); one that its page
  no longer has fails the build.

## Assets

- The site is served at https://botjaeger.github.io/rift/, so every internal link and asset goes
  through `url()` in `src/lib/url.ts` (Markdown links get the base path from `astro.config.mjs`).
  `pnpm build` ends with `scripts/check-links.mjs`, which fails on a link outside `/rift/` or to a
  page the build did not produce.
- For a custom domain, put it in `public/CNAME` and set the same domain under Settings › Pages ›
  Custom domain (deploys from Actions ignore the file); the site then moves to the domain's root.
- `node scripts/icons.mjs` regenerates the favicons and the touch icon from `assets/icon/rift-1024.png`.
- `scripts/og.html` is the source of `public/og.png`. From `site/`, after `python3 -m http.server 4399`:
  `playwright-cli open http://localhost:4399/scripts/og.html`, `playwright-cli resize 1200 630`,
  `playwright-cli screenshot --filename=public/og.png`, `playwright-cli close`.
- Geist and JetBrains Mono come from Google Fonts. `src/styles/keys.woff2` adds JetBrains Mono's key
  symbols (⌘ ⇧ ⌥ ⌃ ⏎ ⌫ ⌦ ❯), which Google's files leave out:
  `pyftsubset ../assets/fonts/JetBrainsMono-Regular.ttf --unicodes=2318,21E7,2325,2303,23CE,232B,2326,276F --flavor=woff2 --layout-features= --output-file=src/styles/keys.woff2`.
