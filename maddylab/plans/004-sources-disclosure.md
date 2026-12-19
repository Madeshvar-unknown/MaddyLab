# 004 — Animate the "View sources" disclosure

- **Status**: DONE — implemented, awaiting feel check
- **Commit**: db508cf
- **Severity**: LOW
- **Category**: Missed opportunities (state indication)
- **Estimated scope**: 2 files, ~25 lines

## Problem

Each answer ends with a folded quote list, `<details class="sources">` labelled
"View sources (N)". Opening or closing it snaps the list in or out and pushes
the whole answer footer down or up in a single frame. The list is also opened
programmatically when the reader asks which quotes were not found, so the snap
happens without any click on the summary.

`ui/src/lib/components/CitedText.svelte:40-42` — current:

```svelte
<details class="sources">
	<summary>View sources ({joined.groups.length})</summary>
	<ol class="apparatus" aria-label="Quotes in this text">
```

`ui/src/lib/components/CitedText.svelte:75-87` — current:

```css
.sources {
	margin: 1.25rem 0 0;
	padding: 0.75rem 0 0;
	border-top: 1px solid var(--line);
}
.sources summary {
	width: fit-content;
	color: var(--rubric);
	font-size: var(--t-xs);
	font-weight: 600;
	cursor: pointer;
	transition: color var(--dur) var(--ease);
}
```

Programmatic open, `ui/src/lib/components/Turn.svelte:106-116` — current:

```ts
function showUnverified() {
	// The quote list is folded away by default; open it, then show a quote.
	const sources = article.querySelector<HTMLDetailsElement>('details.sources');
	if (sources) sources.open = true;
	const entries = article.querySelectorAll<HTMLElement>('.apparatus .entry.unverified');
	if (!entries.length) return;
	const entry = entries[nextUnverified++ % entries.length];
	entry.scrollIntoView({ block: 'center' });
	entry.focus();
}
```

## Target

Use the native `::details-content` pseudo-element with `interpolate-size:
allow-keywords` so the closed list animates from `0` to `auto`. Browsers without
support keep today's instant open (the rules simply do not apply), so this is
safe to ship unconditionally.

```css
/* target — ui/src/lib/components/CitedText.svelte, replace .sources rules at :75-90 */
.sources {
	margin: 1.25rem 0 0;
	padding: 0.75rem 0 0;
	border-top: 1px solid var(--line);
}
.sources summary {
	width: fit-content;
	color: var(--rubric);
	font-size: var(--t-xs);
	font-weight: 600;
	cursor: pointer;
	transition: color var(--dur) var(--ease);
}
.sources summary:hover {
	color: color-mix(in srgb, var(--rubric) 80%, var(--ink));
}

@supports selector(::details-content) {
	.sources {
		interpolate-size: allow-keywords;
	}
	.sources::details-content {
		block-size: 0;
		overflow-y: clip;
		opacity: 0;
		transition:
			block-size 180ms var(--ease-out),
			opacity 180ms var(--ease-out),
			content-visibility 180ms var(--ease-out) allow-discrete;
	}
	.sources[open]::details-content {
		block-size: auto;
		opacity: 1;
	}
}
```

Notes on the declarations:

- `interpolate-size: allow-keywords` is what makes `auto` interpolable. It is
  inherited by `::details-content`.
- `content-visibility … allow-discrete` is required so the closed content is
  not removed from rendering before the height collapses (and is available
  immediately when opening). The UA already sets it for closed `details`; the
  transition just needs to be declared.
- `overflow-y: clip` (not `overflow: clip`) hides the collapsed list vertically
  without clipping the horizontal `:focus-visible` outline of the quote buttons.
- `block-size`, not `height`, to stay logical.

Because the list now grows over 180ms, the programmatic open must scroll after
the growth, or the focused quote lands off-screen:

```ts
/* target — ui/src/lib/components/Turn.svelte:106-116 */
function showUnverified() {
	// The quote list is folded away by default; open it, then show a quote.
	const sources = article.querySelector<HTMLDetailsElement>('details.sources');
	if (sources) sources.open = true;
	const entries = article.querySelectorAll<HTMLElement>('.apparatus .entry.unverified');
	if (!entries.length) return;
	const entry = entries[nextUnverified++ % entries.length];
	// The list grows over 180ms; scroll once it has its final height.
	setTimeout(
		() => {
			entry.scrollIntoView({ block: 'center' });
			entry.focus();
		},
		reduced.current ? 0 : 200
	);
}
```

`reduced` is the same `new MediaQuery('(prefers-reduced-motion: reduce)')` gate
used by the other plans; add it to the `Turn.svelte` script next to
`showThinking` (`:74`) with the import from `svelte/reactivity`.

## Repo conventions to follow

- `--ease-out` is `cubic-bezier(0.16, 1, 0.3, 1)` and `--dur` is 140ms
  (`ui/src/app.css:76-78`). 180ms is chosen so the disclosure reads as a reveal
  rather than a hover; it stays far below the 300ms UI ceiling because readers
  open this list repeatedly while studying.
- The summary's own state feedback (color, weight) is already correct and must
  not change; do not remove the disclosure marker.
- Svelte scoping was verified against 5.57 for exactly this shape: `@supports`,
  `::details-content`, and `[open]` survive compilation with the scope class and
  emit no warnings.

## Steps

1. In `ui/src/lib/components/CitedText.svelte`, keep `.sources` and
   `.sources summary` as they are, and add the `@supports
   selector(::details-content)` block from **Target** immediately after
   `.sources summary:hover` (`:88-90`).
2. In `ui/src/lib/components/Turn.svelte`, replace `showUnverified()` (`:106-116`)
   with the version from **Target**, and add
   `import { MediaQuery } from 'svelte/reactivity';` plus
   `const reduced = new MediaQuery('(prefers-reduced-motion: reduce)');`.
3. Do not alter the `<details>` markup, the `<summary>` text, or the
   `.apparatus` / `.entry` styles.

## Boundaries

- Do NOT remove the native disclosure marker, restyle the summary, or replace
  `<details>` with a custom disclosure widget.
- Do NOT animate `height` directly, add `will-change`, or add JS that measures
  the list.
- Do NOT touch `ui/src/routes/n/[slug]/+page.svelte`, the answer footer, or the
  apparatus button handlers (`onopen`).
- Do NOT change the 180ms value without re-running the feel check; longer
  delays are felt on a list readers open several times per answer.
- If the cited code does not match (drift since `db508cf`), STOP and report.

## Verification

- **Mechanical**: from `ui/`, `npm run check` → 0 errors, 0 warnings (no
  `css_unused_selector` for `::details-content` or `[open]`). Then
  `npm run build` → exit 0.
- **Feel check**: on an answer with citations:
  - click **View sources (N)**: the quote list unfolds over 180ms while fading
    in and the answer footer moves down with it; click again: it folds shut on
    the same curve and the footer returns.
  - toggle it rapidly: the height reverses from its current value; it never
    jumps to full height first.
  - click **"N of M quotes weren't found"** (in the footer): the list opens,
    then the first unverified quote is centred and focused *after* the list has
    finished growing — it must not end up below the viewport.
  - keyboard: Tab to the summary and press Enter/Space; focus stays on the
    summary and the quote buttons' focus rings are not clipped.
  - In DevTools → Animations at 10% playback, confirm height and opacity move
    together and the content is not clipped mid-way in a way that cuts glyphs.
- **Fallback**: in a browser without `::details-content` support (or with the
  `@supports` block disabled in DevTools), the list must still open and close
  instantly — no invisible or unreachable content.
- **Reduced motion**: enable `prefers-reduced-motion: reduce`; the list must
  open/close instantly and the programmatic scroll must be immediate.
- **Done when**: the quote list unfolds and folds smoothly, the programmatic
  jump lands correctly, and both gates pass.
