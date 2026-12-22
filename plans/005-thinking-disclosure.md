# 005 — Slide the thinking panel open and shut

- **Status**: DONE — implemented, awaiting feel check
- **Commit**: db508cf
- **Severity**: LOW
- **Category**: Missed opportunities (state indication)
- **Estimated scope**: 1 file, ~12 lines

## Problem

While an answer is streaming, a "Show thinking" link toggles a 12rem scrollable
block of the model's reasoning in and out of the live answer's status line.
The block is inserted and removed with no bridge: everything below it (the
answer footer, the composer offset) jumps by the block's height in one frame.

`ui/src/lib/components/Turn.svelte:173-187` — current:

```svelte
{#if hasThinkingText && showThinking}
	<!-- Scrolls, so it takes keyboard focus; no live region, since it changes with every word. -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<div
		class="thinking"
		id="thinking-{number}"
		tabindex="0"
		role="region"
		aria-label="The model's thinking"
		bind:this={thinkingBox}
		onscroll={scrolledThinking}
	>
		{thinking}
	</div>
{/if}
```

The toggle is at `ui/src/lib/components/Turn.svelte:162-171`; the panel's styles
are at `:351-363` (`max-height: 12rem; overflow-y: auto`). `thinking` changes
word by word while live, which is why nothing inside the panel may animate.

## Target

Animate the panel's own height (and its margins/padding) with Svelte's `slide`.
Do **not** fade or key the inner text: it updates every few hundred milliseconds
while streaming, and any per-update animation would flicker.

```svelte
<!-- target — ui/src/lib/components/Turn.svelte script -->
import { slide } from 'svelte/transition';
import { cubicBezier } from 'svelte/easing';
import { MediaQuery } from 'svelte/reactivity';

const reduced = new MediaQuery('(prefers-reduced-motion: reduce)');
```

```svelte
<!-- target — the same div at :173 -->
<div
	class="thinking"
	id="thinking-{number}"
	tabindex="0"
	role="region"
	aria-label="The model's thinking"
	bind:this={thinkingBox}
	onscroll={scrolledThinking}
	transition:slide={reduced.current
		? { duration: 0 }
		: { duration: 220, easing: cubicBezier(0.16, 1, 0.3, 1) }}
>
	{thinking}
</div>
```

`cubicBezier(0.16, 1, 0.3, 1)` is exactly the repo's `--ease-out`
(`ui/src/app.css:77`). 220ms is deliberate: the reader asked for this content,
so a slightly longer beat is welcome, and it is well inside the 300ms UI budget.
`slide` is the documented exception to transform/opacity for accordions.

`duration: 0` under reduced motion keeps the element mounting instantly (the
global CSS block at `ui/src/app.css:292-300` cannot affect Svelte's JS
transitions, so the gate must be in the component).

## Repo conventions to follow

- `MediaQuery` comes from `svelte/reactivity` (Svelte 5.7+, installed 5.57) and
  is the framework-native reduced-motion gate. The app has SSR disabled
  (`ui/src/routes/+layout.ts:2`), so constructing it at module scope is safe.
- Motion tokens are `--ease`, `--ease-out`, `--dur` in `ui/src/app.css:76-78`.
  Svelte transitions cannot read CSS variables, so pass the identical
  cubic-bezier with `cubicBezier()` from `svelte/easing`.
- This is the first `svelte/transition` use in the app; import directly from
  `'svelte/transition'` (no wrapper module).

## Steps

1. Add the three imports to the `<script lang="ts">` block of
   `ui/src/lib/components/Turn.svelte`, after the existing imports at `:2-5`.
2. Add `const reduced = new MediaQuery('(prefers-reduced-motion: reduce)');`
   next to the other module-level constants, e.g. after `:74` `showThinking`.
3. Add the `transition:slide={…}` directive to the existing `<div
   class="thinking">` exactly as in **Target**. Do not restructure the markup,
   remove the `svelte-ignore` comment, or touch `bind:this` / `onscroll`.

## Boundaries

- Do NOT animate the text node, wrap `{thinking}` in a keyed block, or add
  `in:fade`/`out:fade` anywhere inside this panel — it re-renders continuously
  while live.
- Do NOT change `.thinking` styles (`max-height`, `overflow-y`, border, type).
- Do NOT touch the toggle button, the `hasThinkingText`/`showThinking` logic,
  the scroll-following `$effect`, or anything outside this `{#if}` block.
- Do NOT add a dependency, a wrapper component, or a shared motion module.
- If the code at `ui/src/lib/components/Turn.svelte:173-187` does not match the
  excerpt above (drift since `db508cf`), STOP and report instead of improvising.

## Verification

- **Mechanical**: from `ui/`, `npm run check` — expect 0 errors, 0 warnings
  (in particular no `a11y` warning reintroduced by the directive). Then
  `npm run build` — expect exit 0.
- **Feel check**: open a notebook, ask a question with a mode that emits
  reasoning, and while the status line shows:
  - click **Show thinking**: the panel grows over ~220ms and the footer moves
    down with it; click again: it collapses on the same curve.
  - while the panel is open, confirm the text still follows the newest
    reasoning (auto-scroll) and does not flicker or restart.
  - toggle the link rapidly 5-6 times: the height must reverse from wherever it
    is (Svelte slide is interruptible), never jump to full height first.
  - when the answer finishes and the status line is replaced by the model
    footer, the panel collapses rather than vanishing.
  - In DevTools → Animations at 10% playback, confirm the panel's height moves
    monotonically and the inner text is fully visible at both ends.
- **Reduced motion**: enable `prefers-reduced-motion: reduce` (Rendering panel)
  and confirm the panel appears/disappears instantly, with no height animation.
- **Done when**: the thinking panel grows and collapses smoothly, streaming text
  is unaffected, and both gates pass.
