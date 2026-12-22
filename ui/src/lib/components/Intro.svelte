<script lang="ts">
	import { onMount } from 'svelte';

	// The title page: the wordmark sets letter by letter, a rubric rule draws
	// under it, the tagline follows, and then the page hands off to the library.
	// The type is vertically centred and the whole thing is a single glance, not
	// a sequence to sit through. Times are milliseconds from the start, and they
	// travel to the stylesheet as custom properties so the hand-off below is
	// computed from the same numbers the animations use.
	const STAGGER = 46; // between letters
	const LETTER = 430; // one letter settling onto the baseline
	const RULE_AT = 320; // when the rule starts drawing under the word
	const RULE = 220;
	const TAGLINE_AT = 600;
	const TAGLINE = 240;
	const HAND_OFF = 300; // the title page leaving, once the tagline has landed

	// The tagline is the last thing to arrive.
	const SETTLED = TAGLINE_AT + TAGLINE;

	// Once per tab. Storage can be blocked, in which case it plays every load.
	const SEEN_KEY = 'maddylab-intro';

	const WORD = [...'MaddyLab'];

	type Phase = 'idle' | 'running' | 'leaving' | 'gone';
	let phase = $state<Phase>('idle');

	onMount(() => {
		let cancelled = false;

		try {
			if (sessionStorage.getItem(SEEN_KEY) === '1') {
				phase = 'gone';
				return;
			}
			sessionStorage.setItem(SEEN_KEY, '1');
		} catch {
			// No storage: play it on every load.
		}

		// The wordmark is nothing but type, and Literata still swaps in on a cold
		// start, so hold the run until the metrics are final rather than reflow
		// mid-letter.
		void document.fonts.ready.then(() => {
			if (!cancelled) phase = 'running';
		});

		return () => {
			cancelled = true;
		};
	});

	// The run advances itself: the composition settles, then the title page
	// leaves. A timer tied to the phase keeps both steps cancellable.
	$effect(() => {
		if (phase === 'running') {
			const timer = setTimeout(() => (phase = 'leaving'), SETTLED);
			return () => clearTimeout(timer);
		}
		if (phase === 'leaving') {
			const timer = setTimeout(() => (phase = 'gone'), HAND_OFF);
			return () => clearTimeout(timer);
		}
	});

	// Any click or key ends it early. The listeners exist only while it runs.
	$effect(() => {
		if (phase !== 'running') return;
		const skip = () => (phase = 'leaving');
		addEventListener('pointerdown', skip);
		addEventListener('keydown', skip);
		return () => {
			removeEventListener('pointerdown', skip);
			removeEventListener('keydown', skip);
		};
	});
</script>

<!-- Decorative: the library underneath already carries the title and the logo. -->
{#if phase !== 'gone'}
	<div
		class="intro"
		class:shown={phase === 'running' || phase === 'leaving'}
		class:leaving={phase === 'leaving'}
		style="--stagger: {STAGGER}ms; --letter: {LETTER}ms; --rule-at: {RULE_AT}ms; --rule: {RULE}ms; --tagline-at: {TAGLINE_AT}ms; --tagline: {TAGLINE}ms; --hand-off: {HAND_OFF}ms"
		aria-hidden="true"
	>
		<div class="title">
			<!-- The letters are spans so each one can settle on its own; no
			     whitespace between them, or the wordmark would break apart. -->
			<p class="wordmark">
				{#each WORD as letter, i}<span class:m={i === 0} style="--i: {i}">{letter}</span>{/each}
			</p>
			<span class="rule"></span>
			<p class="tagline">Your personal learning companion</p>
		</div>
	</div>
{/if}

<style>
	.intro {
		position: fixed;
		inset: 0;
		z-index: 40;
		display: grid;
		overflow: auto;
		padding: 1.5rem 1.25rem;
		background: var(--page);
		transition:
			opacity var(--hand-off) var(--ease-out),
			transform var(--hand-off) var(--ease-out);
	}
	/* The page is covered from the first frame; only the type waits, so a slow
	   font on a cold start cannot flash the library underneath. */
	.intro:not(.shown) .wordmark span {
		opacity: 0;
	}
	.intro.leaving {
		opacity: 0;
		transform: translateY(-14px);
		pointer-events: none;
	}
	.title {
		width: min(100%, 34rem);
		margin: auto;
		text-align: center;
	}
	.wordmark {
		margin: 0;
		font-size: clamp(2.25rem, 11vw, 4.5rem);
		font-weight: 500;
		font-variation-settings: 'opsz' 72;
		line-height: 1.05;
		letter-spacing: -0.03em;
		white-space: nowrap;
	}
	.wordmark span {
		display: inline-block;
	}
	/* The rubricated initial: the mark is red wherever it is set. */
	.wordmark .m {
		color: var(--rubric);
	}
	.rule {
		display: block;
		width: 5rem;
		height: 2px;
		margin: 1.15rem auto 0;
		background: var(--rubric);
		transform-origin: center center;
		transform: scaleX(0);
	}
	.tagline {
		max-width: 23rem;
		margin: 1.1rem auto 0;
		font-size: var(--t-l);
		font-style: italic;
		color: var(--ink-2);
		line-height: 1.5;
		opacity: 0;
	}

	@keyframes settle {
		from {
			opacity: 0;
			transform: translateY(0.3em);
		}
		to {
			opacity: 1;
			transform: none;
		}
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(8px);
		}
		to {
			opacity: 1;
			transform: none;
		}
	}
	@keyframes draw {
		from {
			transform: scaleX(0);
		}
		to {
			transform: scaleX(1);
		}
	}

	.shown .wordmark span {
		animation: settle var(--letter) var(--ease-out) both;
		animation-delay: calc(var(--i) * var(--stagger));
	}
	.shown .rule {
		animation: draw var(--rule) var(--ease-out) var(--rule-at) both;
	}
	.shown .tagline {
		animation: rise var(--tagline) var(--ease-out) var(--tagline-at) both;
	}

	/* Reduced motion: everything is already set when the page appears, and the
	   global block in app.css cuts the hand-off. */
	@media (prefers-reduced-motion: reduce) {
		.shown .wordmark span,
		.shown .rule,
		.shown .tagline {
			animation-delay: 0ms;
		}
	}
</style>
