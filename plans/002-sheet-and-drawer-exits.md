# 002 — Give sheets and the contents drawer an exit

- **Status**: DONE — implemented, awaiting feel check
- **Commit**: db508cf
- **Severity**: MEDIUM
- **Category**: Missed opportunities (preventing a jarring change)
- **Estimated scope**: 2 files, ~35 lines

## Problem

Every reading pane is a sheet that slides in, then disappears in one frame when
it closes. The entrance has motion; the exit has none, so the pane and its scrim
teleport away. The same is true of the contents drawer in its 720–1239px range.

**A. The passage / note / search / study / draft sheet** —
`ui/src/lib/components/Sheet.svelte:79` and `:192`:

```css
.pane {
	...
	animation: slide-in 180ms var(--ease);
}
@keyframes slide-in {
	from {
		transform: translateX(1.5rem);
		opacity: 0;
	}
}
/* phones */
@media (max-width: 719px) {
	.pane {
		...
		animation-name: rise;
	}
	@keyframes rise {
		from {
			transform: translateY(2rem);
			opacity: 0;
		}
	}
}
```

The sheet is mounted/unmounted by `{#if sheet.pane && …}` in
`ui/src/routes/n/[slug]/+page.svelte:474-560`, so closing removes the component
instantly. The scrim is a second root element
(`ui/src/lib/components/Sheet.svelte:46`) with no motion at all; it appears and
vanishes with the pane.

**B. The contents drawer** — `ui/src/lib/components/Contents.svelte:519-539`:

```css
@media (min-width: 720px) and (max-width: 1239px) {
	.contents:not(.open) {
		display: none;
	}
	.contents.open {
		...
		animation: from-left 180ms var(--ease);
	}
	@keyframes from-left {
		from {
			transform: translateX(-1.5rem);
			opacity: 0;
		}
	}
}
```

It is toggled by a class, so `display: none` on close is a hard cut.

## Target

**A.** Keep the existing entrance keyframes exactly as they are (they are fine
and were deliberately chosen). Add an exit only, using Svelte's `out:` so the
component stays in the DOM until it finishes. Direction follows the breakpoint
the CSS already uses: `x: 24` at ≥720px, `y: 32` below 720px. Exit is faster
than entry (160ms vs 180ms) and uses the strong ease-out curve.

```svelte
<!-- target — ui/src/lib/components/Sheet.svelte script -->
import { fly, fade } from 'svelte/transition';
import { cubicBezier } from 'svelte/easing';
import { MediaQuery } from 'svelte/reactivity';

const phone = new MediaQuery('(max-width: 719px)');
const reduced = new MediaQuery('(prefers-reduced-motion: reduce)');
const exit = $derived(phone.current ? { x: 0, y: 32 } : { x: 24, y: 0 });
```

```svelte
<!-- target — the scrim at :46 -->
<button
	class="scrim"
	aria-label="Close"
	tabindex="-1"
	onclick={onclose}
	out:fade={{ duration: reduced.current ? 0 : 120, easing: cubicBezier(0.16, 1, 0.3, 1) }}
></button>
```

```svelte
<!-- target — the pane at :47 -->
<aside
	class="pane"
	class:wide
	role={modal ? 'dialog' : undefined}
	aria-modal={modal ? 'true' : undefined}
	aria-label={label}
	out:fly={{ ...exit, duration: reduced.current ? 0 : 160, easing: cubicBezier(0.16, 1, 0.3, 1) }}
>
```

`fly` fades opacity out as well, so the pane retraces the 1.5rem slide of its
entrance and fades. `cubicBezier(0.16, 1, 0.3, 1)` is exactly `--ease-out`
(`ui/src/app.css:77`).

**B.** Replace the drawer's entrance keyframes with a symmetric CSS transition
that can also reverse, using `display: … allow-discrete` so the element stays
rendered while it slides out.

```css
/* target — ui/src/lib/components/Contents.svelte, replacing :519-539 */
@media (min-width: 720px) and (max-width: 1239px) {
	.contents {
		display: none;
		opacity: 0;
		transform: translateX(-1.5rem);
		transition:
			opacity 180ms var(--ease-out),
			transform 180ms var(--ease-out),
			display 180ms var(--ease-out) allow-discrete,
			overlay 180ms var(--ease-out) allow-discrete;
	}
	.contents.open {
		display: block;
		position: fixed;
		inset: 0 auto 0 0;
		z-index: 11;
		width: min(22rem, 86vw);
		padding: 1.5rem 1.5rem 2rem;
		overflow-y: auto;
		border-right: 1px solid var(--line);
		background: var(--raised);
		opacity: 1;
		transform: none;
	}
	@starting-style {
		.contents.open {
			opacity: 0;
			transform: translateX(-1.5rem);
		}
	}
	/* .scrim and .open .toggle rules stay exactly as they are */
}
```

The 180ms duration is kept from the current entrance; the curve changes from
`--ease` to `--ease-out`, which matches how every other entering surface in the
app behaves. This transition needs no JS reduced-motion gate — the global block
at `ui/src/app.css:292-300` collapses both durations.

## Repo conventions to follow

- Motion tokens: `--ease` / `--ease-out` / `--dur` at `ui/src/app.css:76-78`.
  Svelte transitions cannot read CSS variables; pass the same values through
  `cubicBezier()` from `svelte/easing`.
- `MediaQuery` from `svelte/reactivity` is the app's reduced-motion and
  breakpoint gate (SSR is off, `ui/src/routes/+layout.ts:2`).
- Existing entry durations are 180ms (`Sheet.svelte:79`, `Contents.svelte:532`);
  the exits stay in that family and never exceed 200ms.
- Svelte scoping accepts `@starting-style`, `display … allow-discrete` and
  pseudo-elements inside component `<style>` blocks (verified on 5.57: no
  warnings, selectors scoped).

## Steps

1. In `ui/src/lib/components/Sheet.svelte`, add the imports and the three
   module-level constants from **Target A** after the `$props()` block.
2. Add `out:fade={…}` to the existing `button.scrim` and `out:fly={…}` to the
   existing `aside.pane`, exactly as shown. Do not add `in:` directives and do
   not remove the entrance keyframes at `:85-90` / `:194-199` or the
   `animation:` / `animation-name:` declarations at `:79` / `:192`.
3. In `ui/src/lib/components/Contents.svelte`, replace the media-query block at
   `:519-539` with **Target B**. Keep the `.scrim` and `.open .toggle` rules
   that follow untouched.
4. Remove nothing else; `.contents` outside that media query must stay the
   static column it is today.

## Boundaries

- Do NOT modify `ui/src/routes/n/[slug]/+page.svelte` — Svelte keeps the
  component's roots in the DOM until all outros finish, so the parent `{#if}`
  needs no change.
- Do NOT change the sheet's entrance, its 180ms keyframes, widths, borders,
  padding, or the `modal`/`wide` logic.
- Do NOT add `in:` transitions to the sheet (the CSS keyframes already own the
  entrance; adding both would double the motion).
- Do NOT animate the contents drawer outside its 720–1239px range.
- Do NOT add dependencies or a shared motion module.
- If the cited code does not match (drift since `db508cf`), STOP and report.

## Verification

- **Mechanical**: from `ui/`, `npm run check` → 0 errors, 0 warnings; then
  `npm run build` → exit 0.
- **Feel check** — open a notebook and:
  - click a citation to open the passage sheet, then close it with ✕ / Escape /
    the scrim: the pane slides ~24px right and fades over 160ms, the scrim fades
    over 120ms, and neither pops. The page text behind stays where it was.
  - at ≤719px width (device emulation), the pane slides *down* ~32px and fades.
  - switch panes rapidly (open a note, close, open a source): the previous pane's
    outro must not block or flash the next entrance.
  - between 720 and 1239px, open and close **Contents**: the drawer slides from
    the left edge in 180ms and back out in 180ms, with no snap at the end.
  - In DevTools → Animations at 10% playback, confirm the sheet's exit runs to
    completion (it is not cut off by an instant unmount).
- **Reduced motion**: enable `prefers-reduced-motion: reduce` and confirm both
  sheets still open/close correctly but without slide or fade movement.
- **Done when**: every sheet and the contents drawer leave with the same motion
  they entered with, and both gates pass.
