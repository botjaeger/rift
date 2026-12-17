# Rift documentation

Start here. Each document owns one domain; a fact lives in one of them and the
others link to it. What Rift is and how to install it: [README.md](README.md).

## Use Rift

| Document | Domain |
|---|---|
| [docs/getting-started.md](docs/getting-started.md) | First launch, everyday tasks, troubleshooting |
| [docs/functions.md](docs/functions.md) | Functions: everything Rift does and what reaches it, one row each |
| [docs/keyboard-shortcuts.md](docs/keyboard-shortcuts.md) | The full keymap, fixed keys, rebinding |
| [docs/configuration.md](docs/configuration.md) | `config.toml`, themes, launch configurations, file locations |

## Behavior, by domain

| Document | Domain |
|---|---|
| [docs/features.md](docs/features.md) | Blocks, input, completions, tabs and panes, notifications, files and review, SSH, accessibility |
| [docs/sessions.md](docs/sessions.md) | Startup, durable sessions, updates |
| [docs/automation.md](docs/automation.md) | Launch configurations, profiles, actions, `rift://` links, the control socket |
| [docs/terminal-protocols.md](docs/terminal-protocols.md) | Shell integration, escape sequences, progress, rendering |
| [docs/remote-access.md](docs/remote-access.md) | The phone companion and its gateway |

## UI and design

| Document | Domain |
|---|---|
| [docs/ui.md](docs/ui.md) | Every surface: tabs, blocks, editor, panels, palette, dialogs |
| [docs/settings.md](docs/settings.md) | Every page of the Settings tab |
| [DESIGN.md](DESIGN.md) | Desktop tokens, metrics, typography, layers, components |
| [mobile-next/DESIGN.md](mobile-next/DESIGN.md) | The phone's design system, Rift Paper |

## Build Rift

| Document | Domain |
|---|---|
| [docs/architecture.md](docs/architecture.md) | Crates, processes, data flow, load-bearing invariants |
| [docs/tech-stack.md](docs/tech-stack.md) | Languages, frameworks, dependencies, version pins |
| [docs/development.md](docs/development.md) | Setup, build, test, gates, UI verification, packaging, releases |
| [docs/performance.md](docs/performance.md) | Benchmark harness and recorded baseline |
| [CLAUDE.md](CLAUDE.md) | Rules for coding agents (same as `AGENTS.md`) |

## Remote protocol and security

| Document | Domain |
|---|---|
| [docs/remote-protocol.md](docs/remote-protocol.md) | Wire format and limits between gateway, relay and phone |
| [docs/mobile-threat-model.md](docs/mobile-threat-model.md) | Trust model, threats and answers |

## Parts with their own README

[mobile-next/](mobile-next/README.md) (the phone app), [site/](site/README.md)
(the website), [vendor/](vendor/README.md) (the vendored terminal crates).
Release notes: [CHANGELOG.md](CHANGELOG.md) and
[mobile-next/CHANGELOG.md](mobile-next/CHANGELOG.md).
