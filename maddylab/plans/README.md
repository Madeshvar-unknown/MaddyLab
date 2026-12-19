# Motion plans — MaddyLab UI

Seven additive motion plans for the interface, ordered by leverage. Each plan is
self-contained: current code, exact target values, steps, boundaries and
verification. All seven are implemented in the working tree on top of `db508cf`;
the code gates (`npm run check`, `npm run build`) pass, and the per-plan feel
checks are still to be walked through in the browser.

| #   | Plan                                                              | Severity | Scope                    | Status | Depends on |
| --- | ----------------------------------------------------------------- | -------- | ------------------------ | ------ | ---------- |
| 001 | [Dialogs open and close with motion](001-dialog-open-close.md)     | MEDIUM   | `Dialog.svelte` (CSS)    | DONE   | —          |
| 002 | [Sheet and contents-drawer exits](002-sheet-and-drawer-exits.md)  | MEDIUM   | `Sheet.svelte`, `Contents.svelte` | DONE | —     |
| 003 | [Toast exits](003-toast-exits.md)                                 | MEDIUM   | `+layout.svelte`         | DONE   | —          |
| 004 | [Sources disclosure](004-sources-disclosure.md)                   | LOW      | `CitedText.svelte`, `Turn.svelte` | DONE | 005 |
| 005 | [Thinking disclosure](005-thinking-disclosure.md)                 | LOW      | `Turn.svelte`            | DONE   | —          |
| 006 | [Plate image fade](006-figure-image-fade.md)                      | LOW      | `FigureImage.svelte`     | DONE   | —          |
| 007 | [Title page, then hand-off](007-letter-settled-intro.md)          | LOW      | `Intro.svelte` (new), `+page.svelte`, `Logo.svelte`, `SignIn.svelte` | DONE | — |

## Shared curve

`ui/src/lib/motion.ts` exposes the app's easing tokens as functions Svelte
transitions can use, since transitions cannot read CSS variables:

- `ease` — `cubic-bezier(0.2, 0.7, 0.2, 1)` (`--ease` in `app.css`)
- `easeOut` — `cubic-bezier(0.16, 1, 0.3, 1)` (`--ease-out` in `app.css`)

Durations: exits 120–160ms, disclosures 180–220ms, all inside the UI budget.
Reduced motion is gated in JS with `MediaQuery('(prefers-reduced-motion:
reduce)')` (the global CSS block cannot affect Svelte transitions) and in CSS
by the existing global block for CSS-driven animations.

## Execution order

001 → 002 → 003 → 005 → 004 → 006. The first three are independent surfaces;
004 and 005 both touch `Turn.svelte`, and 004 assumes 005's `reduced` gate is
already in that file. 007 is independent of all of them and touches only the
library route, `Logo.svelte` and `SignIn.svelte`.

## Rejected motion (do not add)

Composer Ask⇄Stop swap, ThemeSwitch page flip, home library search reflow,
"New notebook" naming form swap, drop-zone overlay.
