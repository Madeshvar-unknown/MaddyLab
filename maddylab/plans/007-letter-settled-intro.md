# 007 — Open on a title page, then hand off to the library

- **Status**: DONE — implemented, awaiting feel check
- **Commit**: db508cf
- **Severity**: LOW
- **Category**: Missed opportunity (a first-run moment)
- **Estimated scope**: 1 new component (~210 lines), 3 files touched

## Problem

The library is a fine page, but the app never introduces itself. `/` paints the
whole library — masthead, search field, notebook list — in the first frame, and
the wordmark is set three different ways with no shared mark: plain text in
`Logo.svelte`, a plain `<h1>` in `SignIn.svelte`, and nothing at all on first
load.

The page also has one authored moment available to it that is being spent on
nothing: the moment before the library exists.

## Target

A title page over the library, once per tab: the wordmark sets letter by letter
onto the baseline in reading order, a rubric rule draws beneath it, the tagline
follows, then the page lifts away and the library is there. The red `M` is the
same rubricated initial everywhere the wordmark is set, so the intro is not a
one-off skin.

Composition, milliseconds from the first frame with the type ready:

| Element | Start | Duration |
| ------- | ----- | -------- |
| Letter *n* | `n × 46` | 430 |
| Rubric rule | 320 | 220 |
| Tagline | 600 | 240 |
| Hand-off (overlay leaves) | 840 | 300 |

Last letter settles at 752ms; the tagline is arriving as it does, so the group
reads as one gesture rather than a sequence. The overlay is centred on both
axes with the rule between the wordmark and the tagline.

Pacing is baked into the timeline (`430ms` letters, `46ms` stagger, `600ms`
tagline) rather than applied as a `playbackRate`, so slowing the letters does not
also slow the hand-off.

## Repo conventions to follow

- Only `opacity` and `transform` animate; the entrance is `--ease-out`
  (`cubic-bezier(0.16, 1, 0.3, 1)`, `ui/src/app.css:77`).
- The overlay sits at `z-index: 40`: over the library page, under the toasts
  (50). It only mounts on `/`; the notebook route's own `z-index: 40` never
  coexists with it.
- The intro is decorative — `aria-hidden="true"`, no focus handling, no tab stop.
  The library underneath already carries the heading and the logo, so nothing is
  announced twice.
- Reduced motion is handled by CSS: the global block (`app.css:292-300`) snaps
  every animation to 0.01ms, and the component zeroes its stagger delays so the
  finished composition is simply present.
- No animation dependencies. Ambient type only — no new tokens, no new fonts.

## Steps

1. `ui/src/lib/components/Intro.svelte` — new component.
   - Phases `idle → running → leaving → gone`. `running` starts after
     `document.fonts.ready`, so Literata cannot swap in mid-stagger. The overlay
     covers from the first frame (opacity of the letters is 0 until `running`);
     only the type waits, never the paper.
   - `sessionStorage['maddylab-intro']` gates it to once per tab, with a `try` so
     a blocked store just plays it every load.
   - `$effect` timers advance `running → leaving` at `SETTLED` (840) and
     `leaving → gone` at `HAND_OFF` (300); both are cleared on cleanup.
   - `pointerdown` / `keydown` while `running` skip straight to `leaving`; the
     listeners only exist while it runs, and `.leaving` sets
     `pointer-events: none` so the outgoing overlay cannot eat the click that
     dismissed it.
   - Timings travel to CSS as custom properties (`--stagger`, `--letter`,
     `--rule-at`, `--rule`, `--tagline-at`, `--tagline`, `--hand-off`) so the
     script and the stylesheet cannot drift.
   - Letters are `inline-block` spans with `--i` for the stagger, written with no
     whitespace between them so the wordmark does not break apart. Per-letter
     spans lose kerning; accepted — it is the chosen variant, and the word is
     short enough that the difference is invisible at this size.
2. `ui/src/routes/+page.svelte` — import and render `<Intro />` above `.page`.
   Not the layout: the layout swaps in `SignIn` when auth is needed, and the
   title page belongs to the library, not to the sign-in screen.
3. `ui/src/lib/components/Logo.svelte` — `<span class="m">M</span>addyLab`, with
   `.logo .m { color: var(--rubric) }`.
4. `ui/src/lib/components/SignIn.svelte` — the same span inside the `<h1>`, same
   `.m` rule.

## Boundaries

- Do NOT add sound, a loading spinner, a progress bar, or a "skip" affordance.
  Any click or key already ends it, and the overlay is 1.14s of a once-per-tab
  page; a visible skip control would cost more than it saves.
- Do NOT animate the library in behind the hand-off. It is already painted
  underneath; the overlay leaving *is* the reveal.
- Do NOT move the intro into `+layout.svelte`, and do not replay it on client-side
  navigation back to `/`.
- Do NOT add an `in:` transition or a Svelte `fly` to the overlay; the CSS
  transition owns the exit and both must stay interruptible.
- Do NOT change the library's own entrance, the masthead, or the `Notebooks`
  heading.
- Do NOT add dependencies.

## Verification

Measured in a built app driven by Playwright, at 1280×860 unless noted.

- **Mechanical**: `npm run check` → 0 errors, 0 warnings. `npm run build` →
  exit 0.
- **Timeline**: with fonts held back 500ms, the overlay is opaque `--page` and
  covers the viewport with all eight letters at `opacity: 0` (no flash of the
  library, no flash of the finished wordmark); it then enters `shown`, `leaving`
  at 840ms and is gone 300ms later.
- **Composition**: eight letters, adjacent spans join with 0px gaps, text centre
  equals viewport centre at 1280 / 1024 / 768 / 375 / 320, the block is centred
  vertically (±4px at 1280), the rule sits between the wordmark and the tagline,
  the tagline is under the wordmark, no horizontal overflow.
- **Rubric**: `.wordmark .m` computes to `rgb(163, 22, 31)`; the masthead `.logo
  .m` computes to the same after hand-off.
- **Skip**: a keypress during the run puts the overlay in `leaving` with
  `pointer-events: none`; it is removed ~300ms later. Same for a click.
- **Once per tab**: reloading `#` leaves no `.intro` in the DOM; navigating to
  Settings and back to `/` does not replay it.
- **Reduced motion**: all eight letters are at `opacity: 1` with identity
  transforms and the rule at `scaleX(1)` within one frame of `shown`; no motion,
  same hand-off.
- **Feel check (yours)**: on a cold tab it should read as blank paper, then the
  word setting itself, then the library. Judge the 840ms > 300ms proportions and
  the tagline's arrival against the last letters.
