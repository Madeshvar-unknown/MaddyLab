<script lang="ts">
	import { onMount } from 'svelte';
	import { MediaQuery } from 'svelte/reactivity';
	import { page } from '$app/state';
	import { api, describe, type Citation, type Source, type StudySet } from '#lib/api.ts';
	import { clip } from '#lib/format.ts';

	const slug = $derived(page.params.slug ?? '');
	const id = $derived(page.params.id ?? '');
	// Phones fold the quotations to keep the card clean; wider screens keep
	// them in view, and the printed deck always prints them.
	const phone = new MediaQuery('(max-width: 640px)');

	let deck = $state<StudySet | null>(null);
	let sources = $state(new Map<string, Source>());
	let notebookTitle = $state('');
	let error = $state<string | null>(null);
	let at = $state(0);
	let notes = $state(false);
	let stage = $state<HTMLElement>();
	let exportProblem = $state<string | null>(null);
	let touchStartX: number | null = null;
	let touchStartY: number | null = null;

	function swipeStart(e: TouchEvent) {
		if (e.touches.length !== 1) return;
		touchStartX = e.touches[0].clientX;
		touchStartY = e.touches[0].clientY;
	}

	function swipeEnd(e: TouchEvent) {
		if (touchStartX === null || touchStartY === null || e.changedTouches.length !== 1) return;
		const dx = e.changedTouches[0].clientX - touchStartX;
		const dy = e.changedTouches[0].clientY - touchStartY;
		touchStartX = null;
		touchStartY = null;
		if (Math.abs(dx) < 48 || Math.abs(dx) < Math.abs(dy) * 1.4) return;
		go(dx < 0 ? at + 1 : at - 1);
	}

	onMount(async () => {
		try {
			const [loaded, nb] = await Promise.all([api.study(slug, id), api.notebook(slug)]);
			deck = loaded;
			notebookTitle = nb.title;
			sources = new Map(nb.sources.map((s) => [s.id, s]));
		} catch (e) {
			error = describe(e);
		}
	});

	const slides = $derived(deck?.slides ?? []);
	const slide = $derived(slides[at]);
	const go = (n: number) => (at = Math.max(0, Math.min(slides.length - 1, n)));

	function keys(e: KeyboardEvent) {
		if ((e.target as HTMLElement).closest('input, textarea') || e.metaKey || e.ctrlKey || e.altKey) return;
		if (['ArrowRight', 'PageDown', ' '].includes(e.key)) {
			e.preventDefault();
			go(at + 1);
		} else if (['ArrowLeft', 'PageUp'].includes(e.key)) {
			e.preventDefault();
			go(at - 1);
		} else if (e.key === 'Home') go(0);
		else if (e.key === 'End') go(slides.length - 1);
	}

	async function exportPptx() {
		if (!deck) return;
		exportProblem = null;
		try {
			const link = document.createElement('a');
			link.href = URL.createObjectURL(await api.slidesPptx(slug, id));
			link.download = `${deck.title}.pptx`;
			link.click();
			URL.revokeObjectURL(link.href);
		} catch (e) {
			exportProblem = describe(e);
		}
	}

	const where = (c: Citation) => {
		const source = c.source_id ? sources.get(c.source_id) : undefined;
		return [source?.title ?? 'a removed source', c.page ? `p. ${c.page}` : ''].filter(Boolean).join(', ');
	};
</script>

<svelte:window onkeydown={keys} />
<svelte:head><title>{deck ? `${deck.title} · MaddyLab` : 'MaddyLab'}</title></svelte:head>

{#snippet face(s: (typeof slides)[number], number: number, expanded = false)}
	<div class="slide" class:opening={number === 1}>
		<p class="folio">{number} / {slides.length}</p>
		<h2>{s.title}</h2>
		{#if s.points.length}
			<ul>
				{#each s.points as point, i (i)}<li>{point}</li>{/each}
			</ul>
		{/if}
		{#if s.citations.length}
			<!-- Folded on phones, as in the answers, so the slide reads as a
			     slide; wider screens and print keep the quotations open. -->
			<details class="sources" open={expanded || !phone.current}>
				<summary>View sources ({s.citations.length})</summary>
				<ol class="apparatus">
					{#each s.citations as c, i (i)}
						<li>
							<span class="siglum">{c.letter}{#if !c.verified}†{/if}</span>
							{where(c)}: “{clip(c.quote, 80)}”
						</li>
					{/each}
				</ol>
			</details>
		{/if}
	</div>
{/snippet}

<div class="page">
	<nav class="head">
		<a class="back" href="/n/{encodeURIComponent(slug)}">{notebookTitle || 'Notebook'}</a>
		{#if deck}
			<span class="tools">
				<button
					class="action"
					aria-label={notes ? 'Hide notes' : 'Speaker notes'}
					onclick={() => (notes = !notes)}
				>
					<span class="long">{notes ? 'Hide notes' : 'Speaker notes'}</span><span class="short">{notes ? 'Hide notes' : 'Notes'}</span>
				</button>
				<button class="action" onclick={() => stage?.requestFullscreen()}>Present</button>
				<button class="action" aria-label="Print or save as PDF" onclick={() => print()}>
					<span class="long">Print or save as PDF</span><span class="short">PDF</span>
				</button>
				<button class="action" aria-label="Download PowerPoint" onclick={exportPptx}>
					<span class="long">Download PowerPoint</span><span class="short">PPTX</span>
				</button>
			</span>
		{/if}
	</nav>
	{#if exportProblem}
		<p class="problem" role="alert">{exportProblem}</p>
	{/if}

	{#if error}
		<p class="problem">{error}</p>
	{:else if !deck}
		<p class="lede">Opening the slides…</p>
	{:else if slide}
		<h1>{deck.title}</h1>
		<div
			class="stage"
			bind:this={stage}
			role="region"
			aria-label="Slide {at + 1} of {slides.length}"
			aria-live="polite"
			ontouchstart={swipeStart}
			ontouchend={swipeEnd}
		>
			{@render face(slide, at + 1)}
		</div>
		<div class="controls">
			<button class="action" disabled={at === 0} onclick={() => go(at - 1)}>Previous</button>
			<span class="count">Slide {at + 1} of {slides.length}</span>
			<button class="action" disabled={at === slides.length - 1} onclick={() => go(at + 1)}>Next</button>
		</div>
		{#if notes && slide.notes}
			<section class="notes" aria-label="Speaker notes"><p>{slide.notes}</p></section>
		{/if}
		<p class="hint"><span class="long">Arrow keys move between slides.</span><span class="short">Swipe the slide or tap Previous and Next.</span></p>
		<!-- Every slide, one per printed page. -->
		<div class="printed" aria-hidden="true">
			{#each slides as s, i (i)}{@render face(s, i + 1, true)}{/each}
		</div>
	{/if}
</div>

<style>
	.page {
		width: min(100% - 2.5rem, 64rem);
		margin: 0 auto;
		padding-bottom: 5rem;
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		gap: 0 1.5rem;
		align-items: baseline;
		padding: 1rem 0 0.7rem;
		border-bottom: 1px solid var(--line);
		font-size: var(--t-xs);
		font-style: italic;
	}
	.back {
		max-width: 100%;
		overflow: hidden;
		margin-right: auto;
		padding: 0.3rem 0;
		color: var(--ink-2);
		text-decoration: none;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.short {
		display: none;
	}
	.back::before {
		content: '‹ ';
		font-style: normal;
	}
	.tools {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 1.25rem;
	}
	.action {
		padding: 0.3rem 0;
		border: 0;
		background: none;
		color: var(--rubric);
		font-size: inherit;
		font-style: normal;
		font-weight: 600;
		cursor: pointer;
		transition: color var(--dur) var(--ease);
	}
	.action:hover:not(:disabled) {
		color: color-mix(in srgb, var(--rubric) 80%, var(--ink));
		text-decoration: underline;
		text-underline-offset: 0.2em;
	}
	.action:disabled {
		color: var(--ink-2);
		font-weight: 400;
		cursor: default;
	}
	h1 {
		margin: 2.5rem 0 1.5rem;
		font-size: var(--t-xl);
		font-style: italic;
		font-weight: 400;
		color: var(--ink-2);
	}
	.lede,
	.hint {
		color: var(--ink-2);
		font-size: var(--t-xs);
		font-style: italic;
	}
	.problem {
		margin-top: 3rem;
		color: var(--danger);
	}
	/* The slide is a sheet of paper in both themes, as it would be projected. */
	.stage {
		--paper: #fafaf8;
		--paper-ink: #1f1f1d;
		--paper-ink-2: #5f5e59;
		--paper-rubric: #a3161f;
		container-type: inline-size;
		background: var(--paper);
		box-shadow: 0 0 0 1px var(--line);
	}
	.stage:fullscreen {
		display: grid;
		place-items: center;
		box-shadow: none;
	}
	.slide {
		position: relative;
		display: flex;
		flex-direction: column;
		width: 100%;
		aspect-ratio: 16 / 9;
		padding: 6cqi 7cqi 4cqi;
		color: var(--paper-ink);
		font-size: 2.4cqi;
	}
	.stage:fullscreen .slide {
		width: min(100vw, 177.78vh);
	}
	.folio {
		position: absolute;
		top: 3cqi;
		right: 4cqi;
		margin: 0;
		font-size: 1.4cqi;
		font-style: italic;
		color: var(--paper-rubric);
	}
	h2 {
		margin: 0 0 3cqi;
		font-size: 4.6cqi;
		font-style: italic;
		font-weight: 500;
		font-variation-settings: 'opsz' 72;
		line-height: 1.12;
		text-wrap: balance;
	}
	.opening h2 {
		margin-top: 8cqi;
		font-size: 6.2cqi;
	}
	ul {
		margin: 0;
		padding-left: 1.2em;
		line-height: 1.4;
	}
	li + li {
		margin-top: 0.6em;
	}
	li::marker {
		color: var(--paper-rubric);
	}
	.sources {
		margin: auto 0 0;
		padding: 1.4cqi 0 0;
		border-top: 1px solid #d3d4ce;
		font-size: 1.35cqi;
		line-height: 1.4;
		color: var(--paper-ink-2);
	}
	.sources summary {
		width: fit-content;
		color: var(--paper-rubric);
		font-style: italic;
		font-weight: 600;
		cursor: pointer;
	}
	.apparatus {
		margin: 0.4em 0 0;
		padding: 0;
		list-style: none;
	}
	.apparatus li + li {
		margin-top: 0.2em;
	}
	.siglum {
		margin-right: 0.35em;
		color: var(--paper-rubric);
		font-style: italic;
		font-weight: 600;
	}
	/* At phone width a 16:9 frame would shrink the text below 9 px, so the
	   slide becomes a card at reading sizes. Present on a wide screen and
	   print keep the frame. */
	@container (width < 36rem) {
		.slide {
			aspect-ratio: auto;
			min-height: 56.25cqi;
			padding: 2.5rem 1.25rem 1.25rem;
			font-size: var(--t-m);
		}
		.folio {
			top: 1rem;
			right: 1.25rem;
			font-size: var(--t-xs);
		}
		h2,
		.opening h2 {
			margin: 0 0 1rem;
			font-size: var(--t-xl);
		}
		.sources {
			margin-top: 1.5rem;
			padding-top: 0.6rem;
			font-size: var(--t-xs);
		}
	}
	/* Phones: the back link takes its own truncated line and the actions become
	   concise pills that fit on one screen without clipping. */
	@media (max-width: 640px) {
		.head {
			flex-direction: column;
			flex-wrap: nowrap;
			align-items: stretch;
			gap: 0.45rem;
		}
		.back {
			align-self: flex-start;
			margin-right: 0;
		}
		.long {
			display: none;
		}
		.short {
			display: inline;
		}
		.tools {
			flex-wrap: wrap;
			gap: 0.45rem;
			padding-bottom: 0.15rem;
		}
		.tools .action {
			flex: none;
			min-height: 2.25rem;
			padding: 0.45rem 0.78rem;
			border: 1px solid var(--line-strong);
			border-radius: 999px;
			background: var(--raised);
			font-size: var(--t-xs);
			white-space: nowrap;
		}
		.tools .action:hover:not(:disabled) {
			border-color: var(--edge);
			background: var(--hover);
			text-decoration: none;
		}
		.tools .action:active:not(:disabled) {
			background: var(--press);
		}
		h1 {
			margin: 1.75rem 0 1.25rem;
		}
	}
	@media (pointer: coarse) {
		.back,
		.controls .action,
		.sources summary {
			min-height: 2.5rem;
			padding-block: 0.55rem;
		}
		.hint .long {
			display: none;
		}
		.hint .short {
			display: inline;
		}
	}
	.controls {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 0.9rem 0 0;
		font-size: var(--t-s);
	}
	.count {
		font-style: italic;
		color: var(--ink-2);
	}
	.notes {
		margin-top: 1.25rem;
		padding: 0.9rem 1rem;
		border-left: 2px solid var(--rubric);
		background: var(--raised);
		font-size: var(--t-m);
	}
	.notes p {
		margin: 0;
	}
	.printed {
		display: none;
	}
	@media print {
		@page {
			size: landscape;
			margin: 0;
		}
		:global(body) {
			background: #fff;
		}
		.head,
		h1,
		.stage,
		.controls,
		.notes,
		.hint {
			display: none !important;
		}
		.page {
			width: auto;
			padding: 0;
		}
		.printed {
			--paper-ink: #1f1f1d;
			--paper-ink-2: #5f5e59;
			--paper-rubric: #a3161f;
			display: block;
			container-type: inline-size;
		}
		.printed .slide {
			break-after: page;
		}
		.printed .sources summary {
			display: none;
		}
	}
</style>
