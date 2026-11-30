# Agent instructions

## Architecture decisions (ADRs)

Before planning architectural or behavioral changes, check
[`docs/adr/README.md`](docs/adr/README.md) so you do not reverse settled
decisions without intent.

Record decisions in the minimal Matt Pocock ADR style (`docs/adr/NNNN-slug.md`):

- Write an ADR only when **all three** hold: hard to reverse, surprising to a
  future reader without context, and a real trade-off between alternatives.
- Format: short `# Title` plus 1–3 sentences (context, decision, why). Add
  `## Considered Options` or `## Consequences` only when they add value.
- Scaffold the next numbered file with `cargo xtask adr <slug>` and add it to
  `docs/adr/README.md` (enforced by `cargo test -p xtask`).
- When a decision changes: write a new `NNNN+1` ADR noting the previous
  approach under `## Considered Options`, delete the old ADR, and update
  `docs/adr/README.md`. Git preserves the history.
- Do not commit long status reports, session handoffs, or historical plan dumps
  into `docs/`.

## Workflow and checks

- Local CI runner: `cargo xtask ci fmt clippy test links` (see `CONTRIBUTING.md`).
- Regenerate checked-in reference docs, schemas, and goldens after changing CLI
  flags, config keys, rules, or SDK features: `cargo xtask bless` (and
  `cd editors/vscode && npm run settings:write` when config schema changes).
- Exit codes and settings conventions live in `CONTRIBUTING.md`.
