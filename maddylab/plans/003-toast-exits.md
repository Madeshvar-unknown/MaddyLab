# 003 — Let toasts leave instead of vanishing

- **Status**: DONE — implemented, awaiting feel check
- **Commit**: db508cf
- **Severity**: MEDIUM
- **Category**: Missed opportunities (preventing a jarring change)
- **Estimated scope**: 1 file, ~25 lines

## Problem

Background notices (a report finished, a source finished processing) rise into
the corner with a 220ms fade-and-rise, then disappear with no motion at all —
and the last one cannot animate even if it wanted to, because the whole toast
region is removed the moment the list empties.

`ui/src/routes/+layout.svelte:51-65` — current:

```svelte
{#if notifications.items.length}
	<section class="toasts" aria-label="Notifications" aria-live="polite">
		{#each notifications.items as note (note.id)}
			<div class="toast">
				<div>
					<strong>{note.title}</strong>
					<p>{note.body}</p>
				</div>
				<button type="button" class="btn btn-ghost btn-sm" onclick={() => notifications.dismiss(note.id)}>
					Dismiss
				</button>
			</div>
		{/each}
	</section>
{/if}
```

`ui/src/routes/+layout.svelte:79-99` — current:

```css
.toast {
	...
	animation: toast-in 220ms var(--ease-out);
}
@keyframes toast-in {
	from {
		opacity: 0;
		transform: translateY(0.5rem);
	}
}
```

Removal paths: `ui/src/lib/notifications.svelte.ts:40-42` (`dismiss` filters the
item out) and `:57` (`.slice(-SHOWN)` drops the oldest when a fifth arrives).
Both mutate the array, so the element is destroyed at once.

## Target

1. Keep the toast region mounted so an empties-to-zero list still has a DOM
   parent to animate inside. It has zero height when empty and cannot intercept
   clicks.
2. Give each toast an exit that retraces the 0.5rem entrance, on the strong
   ease-out curve, faster than the entrance.

```svelte
<!-- target — ui/src/routes/+layout.svelte script, after :10 -->
import { fly } from 'svelte/transition';
import { cubicBezier } from 'svelte/easing';
import { MediaQuery } from 'svelte/reactivity';

const reduced = new MediaQuery('(prefers-reduced-motion: reduce)');
```

```svelte
<!-- target — replace :51-65 -->
<section class="toasts" aria-label="Notifications" aria-live="polite">
	{#each notifications.items as note (note.id)}
		<div
			class="toast"
			out:fly={{ y: 8, duration: reduced.current ? 0 : 160, easing: cubicBezier(0.16, 1, 0.3, 1) }}
		>
			<div>
				<strong>{note.title}</strong>
				<p>{note.body}</p>
			</div>
			<button type="button" class="btn btn-ghost btn-sm" onclick={() => notifications.dismiss(note.id)}>
				Dismiss
			</button>
		</div>
	{/each}
</section>
```

Do not add an `in:` transition: the existing `toast-in` keyframes already own
the entrance and run once on mount. Keep them untouched.

## Repo conventions to follow

- `--ease-out` is `cubic-bezier(0.16, 1, 0.3, 1)` (`ui/src/app.css:77`); pass it
  with `cubicBezier()` from `svelte/easing` because Svelte transitions cannot
  read CSS variables.
- The entrance is 220ms (`+layout.svelte:91`); exits in this plan are 160ms, so
  leaving is quicker than arriving (the standard asymmetry).
- `MediaQuery` from `svelte/reactivity` is the app's reduced-motion gate (SSR is
  off, `ui/src/routes/+layout.ts:2`). The global CSS block cannot gate Svelte
  transitions.
- The list is keyed (`(note.id)`), which is required for any Svelte transition
  on a repeated element; keep the key expression exactly.

## Steps

1. Add the three imports and the `reduced` constant to
   `ui/src/routes/+layout.svelte` as shown.
2. Replace the `{#if notifications.items.length}` … `{/if}` wrapper and its
   `<section>` with the always-rendered `<section>` from **Target**, keeping the
   `aria-label`, `aria-live`, keyed `{#each}`, and the Dismiss button markup
   byte-for-byte.
3. Add the single `out:fly={…}` directive to the `.toast` div.
4. Leave `.toasts { position: fixed; bottom: 1.25rem; display: grid; gap: 0.5rem }`
   and the `toast-in` keyframes exactly as they are.

## Boundaries

- Do NOT change `ui/src/lib/notifications.svelte.ts` (dismissal, the `SHOWN = 4`
  cap, polling, or desktop notifications).
- Do NOT add `animate:flip` or any reflow animation. Svelte keeps an outroing
  element in normal flow until its transition ends, so a FLIP measurement sees
  no movement; the stack would still settle in a single frame *after* the exit,
  and the extra directive would only add a second, conflicting motion. The
  one-row settle that remains when a toast leaves a full stack is accepted here
  and should not be "fixed" in this plan.
- Do NOT add auto-dismiss timers, change toast copy, or restyle the toast.
- Do NOT add dependencies.
- If the cited code does not match (drift since `db508cf`), STOP and report.

## Verification

- **Mechanical**: from `ui/`, `npm run check` → 0 errors, 0 warnings. Then
  `npm run build` → exit 0.
- **Feel check**: trigger at least one background notice (start a report or add
  a slow source, then leave the notebook page so the notice arrives), and:
  - confirm it still rises and fades in once, exactly as before;
  - click **Dismiss**: it fades and drops 8px over 160ms, then leaves;
  - dismiss the **last** remaining toast: it must animate out (this is the bug
    the container change fixes), and no empty box or invisible layer may sit in
    the corner afterwards (the region is 0-height when empty — click where it
    was to confirm);
  - dismiss quickly several times: each exit completes and none is cut short;
  - keep a screen reader running (or use the accessibility tree): the
    `aria-live="polite"` region must still exist and announce new notices even
    when it starts empty.
  - In DevTools → Animations at 10% playback, confirm the exit runs the full
    160ms and the toast is not removed at frame 0.
- **Reduced motion**: enable `prefers-reduced-motion: reduce`; toasts must still
  appear/disappear and be dismissable, with no movement.
- **Done when**: toasts leave with motion, the final toast animates, the empty
  region is inert, and both gates pass.
