# 001 — Open and close every dialog with motion

- **Status**: DONE — implemented, awaiting feel check
- **Commit**: db508cf
- **Severity**: MEDIUM
- **Category**: Missed opportunities (preventing a jarring change)
- **Estimated scope**: 1 file, ~40 lines of CSS

## Problem

Every dialog in the app — Add sources, Answer style, Report, Study, Table, Email
chat — uses the shared `Dialog.svelte` shell, which calls `dialog.showModal()`
and `dialog.close()` on a native `<dialog>`. Both directions are instantaneous:
the panel, the dimmed scrim and its 2px blur all appear and vanish in one frame.
On phones the same element is a bottom sheet, and it still pops instead of
rising. This is the only surface in the app with motion in neither direction.

`ui/src/lib/components/Dialog.svelte:18-27` — current:

```svelte
export function show() {
	dialog.showModal();
	pushLayer('dialog');
}

export function close() {
	dialog.close();
}
```

`ui/src/lib/components/Dialog.svelte:48-60` — current:

```css
dialog {
	width: min(100% - 2rem, 34rem);
	padding: 0;
	border: 1px solid var(--line);
	border-radius: var(--r-lg);
	background: var(--raised);
	color: var(--ink);
	box-shadow: var(--shadow-2);
}
dialog::backdrop {
	background: var(--scrim);
	backdrop-filter: blur(2px);
}
```

`ui/src/lib/components/Dialog.svelte:185-200` — phones:

```css
@media (max-width: 719px) {
	dialog {
		width: 100%;
		max-width: none;
		max-height: 90dvh;
		margin: auto 0 0;
		border-radius: var(--r-lg) var(--r-lg) 0 0;
		padding-bottom: env(safe-area-inset-bottom);
	}
	...
}
```

## Target

CSS only — no JS, no markup change. Native `<dialog>` supports entry and exit
transitions through `@starting-style` and `transition-behavior: allow-discrete`
on `display` and `overlay`; the same 180ms duration on `display` keeps the
element rendered for the whole exit instead of cutting it off.

```css
/* target — ui/src/lib/components/Dialog.svelte, add after the dialog rule at :56 */
dialog {
	/* closed state; [open] below overrides it */
	opacity: 0;
	transform: translateY(0.5rem) scale(0.97);
	transition:
		opacity 180ms var(--ease-out),
		transform 180ms var(--ease-out),
		overlay 180ms var(--ease-out) allow-discrete,
		display 180ms var(--ease-out) allow-discrete;
}
dialog[open] {
	opacity: 1;
	transform: none;
}
@starting-style {
	dialog[open] {
		opacity: 0;
		transform: translateY(0.5rem) scale(0.97);
	}
}
```

```css
/* target — replace the ::backdrop rule at :57-60 */
dialog::backdrop {
	background: var(--scrim);
	backdrop-filter: blur(2px);
	opacity: 0;
	transition: opacity 180ms var(--ease-out);
}
dialog[open]::backdrop {
	opacity: 1;
}
@starting-style {
	dialog[open]::backdrop {
		opacity: 0;
	}
}
```

```css
/* target — add inside the existing (max-width: 719px) block at :185 */
@media (max-width: 719px) {
	dialog[open] {
		transform: none;
	}
	@starting-style {
		dialog[open] {
			transform: translateY(1.5rem);
		}
	}
	dialog:not([open]) {
		transform: translateY(1.5rem);
	}
}
```

On phones the panel rises 1.5rem from the bottom edge with no scale, matching
its role as a bottom sheet. On wider screens it fades up 0.5rem and scales from
0.97 (never from 0) — centered, so no trigger origin is needed.

`--ease-out` is `cubic-bezier(0.16, 1, 0.3, 1)` (`ui/src/app.css:77`). 180ms is
inside the 200–500ms modal budget and 4ms above the app's `--dur`, so dialogs
feel related to the rest of the UI rather than slower than it.

## Repo conventions to follow

- Use the tokens at `ui/src/app.css:76-78`; do not hand-type curves.
- The rest of the app enters with a short move + fade on `--ease-out` (see
  `ui/src/lib/components/Sheet.svelte:79-90`); this applies the same idea to the
  modal layer.
- The global reduced-motion block (`ui/src/app.css:292-300`) already collapses
  these transitions to 0.01ms, so this plan needs no JS gate — but note that at
  0.01ms `display` flips effectively instantly, which is the intended reduced
  behaviour.
- Svelte scoping was verified against 5.57 for this exact CSS shape:
  `@starting-style` is preserved with the scope class and emits no warnings.

## Steps

1. In `ui/src/lib/components/Dialog.svelte`, append the four closed/open/
   `@starting-style` blocks to the existing `dialog` rule area (after `:56`),
   exactly as in **Target**.
2. Replace the `dialog::backdrop` rule at `:57-60` with the four backdrop
   declarations from **Target** (keep `background` and `backdrop-filter`).
3. Add the three phone overrides inside the existing
   `@media (max-width: 719px)` block at `:185`, before the `header` rule.
4. Do not touch the device-pixel border, radius, padding, or `.content` rules.

## Boundaries

- Do NOT change `ui/src/lib/components/Dialog.svelte`'s script, `show()`,
  `close()`, `onclose`, `pushLayer`/`popLayer`, or the markup.
- Do NOT touch the six dialogs that use this shell (`AddSources`, `StyleDialog`,
  `ReportDialog`, `StudyDialog`, `TableDialog`, `EmailChatDialog`) or
  `ui/src/app.css`.
- Do NOT add `transform-origin` overrides, a `data-mounted` attribute, or any
  JS-driven animation. Modals are exempt from trigger-anchored origins.
- Do NOT animate `backdrop-filter` itself; only the scrim's opacity.
- If the cited code does not match (drift since `db508cf`), STOP and report.

## Verification

- **Mechanical**: from `ui/`, `npm run check` → 0 errors, 0 warnings (watch for
  `css_unused_selector` — there should be none). Then `npm run build` → exit 0.
- **Feel check**: on a notebook page, trigger each shell at least once —
  **Add sources**, **Answer style**, **Report**, **Study**, **Table**,
  **Email chat** — and confirm:
  - on open, the scrim fades in and the panel rises/fades up over 180ms; the
    page text behind stays put;
  - on close (✕ button, Escape, and a backdrop click if the browser provides
    one), the panel fades and settles instead of vanishing, and the scrim fades
    out with it;
  - pressing Escape twice quickly, or closing during the opening animation,
    reverses smoothly (CSS transitions retarget; the dialog must not flash);
  - at ≤719px width, the panel rises from the bottom edge by 1.5rem without
    scaling, and still closes with its own motion.
  - In DevTools → Animations at 10% playback, confirm the exit is not cut off
    at frame 0 and that the backdrop fade runs the full 180ms.
- **Backdrop blur check**: the scrim's 2px blur should fade with the tint. If a
  target build shows the blur popping on at full strength at t=0, drop the
  `opacity` from `dialog::backdrop` and `dialog[open]::backdrop`, set `background:
  transparent` on the closed backdrop, `background: var(--scrim)` on
  `dialog[open]::backdrop`, and transition `background 180ms var(--ease-out)`
  instead. Leave `backdrop-filter` unanimated. Do not do this pre-emptively.
- **Reduced motion**: enable `prefers-reduced-motion: reduce`; dialogs must open
  and close instantly with no movement and no leftover scrim.
- **Done when**: all six dialogs open and close with the same 180ms motion and
  both gates pass.
