# 006 — Fade the plate image in when it decodes

- **Status**: DONE — implemented, awaiting feel check
- **Commit**: db508cf
- **Severity**: LOW
- **Category**: Missed opportunities (preventing a jarring change)
- **Estimated scope**: 1 file, ~10 lines of CSS

## Problem

A plate (a picture lifted from a cited passage) holds its place with a grey
`--line` box while `figureUrl()` resolves, then swaps to the decoded image in a
single frame — at the exact moment an answer finishes. Nothing moves (the
`width`/`height` attributes already reserve the space), but the grey box becomes
a photograph instantly, which reads as a hard cut rather than the picture
"developing".

`ui/src/lib/components/FigureImage.svelte:20-31` — current:

```svelte
<!-- Width and height hold the picture's place while it loads. -->
<img {src} alt={figure.caption} width={figure.width} height={figure.height} class:loading={!src} />

<style>
	img {
		display: block;
		max-width: 100%;
		height: auto;
	}
	.loading {
		background: var(--line);
	}
</style>
```

`src` starts `undefined` (`ui/src/lib/components/FigureImage.svelte:7-16`), so
the element mounts with `.loading` and the grey background; when the promise
resolves the class is dropped. There is no transition in either direction.

## Target

Fade the image in over the placeholder. An `opacity` transition on the `<img>`
would hide the grey placeholder too (the background belongs to the same
element), so keep the grey background on the base `img` and run a one-shot
`opacity` animation when `.loading` is dropped. Opacity only — the box's size is
already reserved, so nothing reflows.

```css
/* target — ui/src/lib/components/FigureImage.svelte <style> */
img {
	display: block;
	max-width: 100%;
	height: auto;
	background: var(--line);
}
/* The class is removed when src arrives; matching this rule starts the fade. */
img:not(.loading) {
	animation: plate-in 180ms var(--ease-out);
}
@keyframes plate-in {
	from {
		opacity: 0;
	}
}
```

`--ease-out` is `cubic-bezier(0.16, 1, 0.3, 1)` (`ui/src/app.css:77`). 180ms is
inside the "preventing a jarring change" budget; this is not a modal.

## Repo conventions to follow

- Motion values come from the existing tokens in `ui/src/app.css:76-78`
  (`--ease`, `--ease-out`, `--dur`). Do not hand-type a cubic-bezier here.
- The grey placeholder token is `--line` (`ui/src/app.css:12`), already used by
  this component.
- The existing entry of a sheet is a 180ms move+fade
  (`ui/src/lib/components/Sheet.svelte:79`); 180ms matches that house rhythm.
- Reduced motion needs no JS gate here: the global block at
  `ui/src/app.css:292-300` collapses `animation-duration` to `0.01ms`.

## Steps

1. In `ui/src/lib/components/FigureImage.svelte`, move
   `background: var(--line);` from `.loading` onto the base `img` rule.
2. Delete the now-empty `.loading { background: var(--line); }` rule. Leave the
   `class:loading={!src}` attribute in the markup untouched — the class is the
   trigger even though it no longer carries styles.
3. Add the `img:not(.loading)` animation rule and the `plate-in` keyframes
   exactly as in **Target**.

## Boundaries

- Do NOT touch `ui/src/lib/components/Turn.svelte` (the `.plates` / `.plate`
  layout) or `ui/src/lib/images.ts`.
- Do NOT change the `<img>` attributes, `figureUrl()` fetching, or the
  `loading` class binding.
- Do NOT animate `width`, `height`, `filter`, or `transform`; the placeholder
  already holds the layout and a scale would blur the picture.
- Do NOT add a new dependency or a shared motion module.
- If the code at `ui/src/lib/components/FigureImage.svelte:20-31` does not match
  the excerpt above (drift since `db508cf`), STOP and report instead of
  improvising.

## Verification

- **Mechanical**: from `ui/`, run `npm run check` — expect 0 errors and 0
  warnings. Then `npm run build` — expect exit 0 (`adapter-static` writes
  `ui/build/200.html`).
- **Feel check**: open a notebook whose answer contains plates (a PDF source
  with figures), send a question that cites them, and confirm:
  - the grey box is visible first, then the photograph fades up over ~180ms —
    it does not pop in;
  - the caption and surrounding text never move (no layout shift);
  - a cached image still fades exactly once (it does not re-fade on unrelated
    re-renders).
  - In DevTools → Animations, set playback to 10%: the fade is monotonic, with
    no flash of full-opacity image before the animation starts.
- **Reduced motion**: enable `prefers-reduced-motion: reduce` (Rendering panel)
  and confirm the image appears immediately with no fade.
- **Done when**: a plate appears by fading from the grey placeholder, layout is
  unchanged, and `npm run check` / `npm run build` are clean.
