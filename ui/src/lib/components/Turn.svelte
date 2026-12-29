<script lang="ts">
	import type { Citation, Reading, Source, Turn } from '#lib/api.ts';
	import { seconds } from '#lib/format.ts';
	import CitedText from './CitedText.svelte';
	import FigureImage from './FigureImage.svelte';
	import { slide } from 'svelte/transition';
	import { MediaQuery } from 'svelte/reactivity';
	import { easeOut } from '#lib/motion.ts';

	let {
		slug,
		turn,
		number,
		sources,
		active,
		live = false,
		fill = false,
		error = null,
		stopped = false,
		reading = null,
		thinking = '',
		since = 0,
		onopen,
		onretry,
		onsave,
		onopennote
	}: {
		slug: string;
		turn: Turn;
		number: number;
		sources: Map<string, Source>;
		active: Citation[] | null;
		live?: boolean;
		fill?: boolean;
		error?: string | null;
		stopped?: boolean;
		reading?: Reading | null;
		thinking?: string;
		since?: number;
		onopen: (citations: Citation[], el: HTMLElement) => void;
		onretry?: () => void;
		onsave?: () => Promise<string | null>;
		onopennote?: () => void;
	} = $props();

	let saved = $state(false);
	let saveError = $state<string | null>(null);
	let copied = $state(false);

	async function save() {
		if (!onsave) return;
		saveError = await onsave();
		saved = saveError === null;
	}

	async function copyAnswer() {
		const text = turn.pieces
			.map((p) => ('text' in p ? p.text : ''))
			.join('')
			.trim();
		if (!text) return;
		try {
			await navigator.clipboard.writeText(text);
			copied = true;
			setTimeout(() => (copied = false), 1800);
		} catch {
			// Clipboard unavailable in some restricted webviews.
		}
	}

	const missing = $derived(turn.citations.filter((c) => !c.verified).length);
	const total = $derived(turn.citations.length);
	const writing = $derived(live && !error && !stopped);

	let now = $state(Date.now());
	$effect(() => {
		if (!writing) return;
		now = Date.now();
		const timer = setInterval(() => (now = Date.now()), 1000);
		return () => clearInterval(timer);
	});
	const elapsed = $derived(Math.max(0, Math.round((now - since) / 1000)));

	let showThinking = $state(false);
	const reduced = new MediaQuery('(prefers-reduced-motion: reduce)');
	let thinkingBox = $state<HTMLElement>();
	let followThinking = true;
	const hasThinkingText = $derived(thinking.trim().length > 0);
	$effect(() => {
		if (!thinking) {
			followThinking = true;
			return;
		}
		if (thinkingBox && followThinking) thinkingBox.scrollTop = thinkingBox.scrollHeight;
	});
	function scrolledThinking() {
		if (!thinkingBox) return;
		followThinking = thinkingBox.scrollHeight - thinkingBox.scrollTop - thinkingBox.clientHeight < 24;
	}

	const list = (letters: string[]) =>
		letters.length < 3 ? letters.join(' and ') : `${letters.slice(0, -1).join(', ')} and ${letters.at(-1)}`;

	let article: HTMLElement;
	let plates = $state<HTMLElement>();
	let tail = $state<HTMLElement>();
	$effect(() => {
		if (fill && plates && tail && plates.getBoundingClientRect().top < innerHeight) {
			tail.scrollIntoView({ block: 'nearest' });
		}
	});

	let nextUnverified = 0;
	function showUnverified() {
		const details = article.querySelector<HTMLDetailsElement>('details.sources');
		if (details) details.open = true;
		const entries = article.querySelectorAll<HTMLElement>('.apparatus .entry.unverified');
		if (!entries.length) return;
		const entry = entries[nextUnverified++ % entries.length];
		setTimeout(
			() => {
				entry.scrollIntoView({ block: 'center' });
				entry.focus();
			},
			reduced.current ? 0 : 200
		);
	}
</script>

<article class="turn" class:fill aria-busy={writing} bind:this={article}>
	<div class="user-row">
		<h2 class="question user-bubble">{turn.question}</h2>
	</div>

	<div class="assistant-body">
		<CitedText pieces={turn.pieces} citations={turn.citations} {sources} {active} {onopen} />

		{#if turn.figures?.length}
			<div class="plates" bind:this={plates}>
				{#each turn.figures as figure (figure.file)}
					{@const citation = turn.citations[figure.citation ?? 0]}
					{#if citation?.source_id}
						<button
							type="button"
							class="plate"
							aria-label="{figure.caption || 'Picture'}, from source {citation.letter}"
							onclick={(e) => onopen([citation], e.currentTarget)}
						>
							<FigureImage {slug} sourceId={citation.source_id} {figure} />
							<span class="caption">{figure.caption}</span>
						</button>
					{/if}
				{/each}
			</div>
		{/if}

		{#if error}
			<p class="meta problem" role="alert">
				{error}
				{#if error.includes('Settings')}<a class="action" href="/settings">Open Settings</a>{/if}
				{#if onretry}<button type="button" class="action" onclick={onretry}>Try again</button>{/if}
			</p>
		{:else if stopped}
			<p class="meta">
				Stopped.
				{#if onretry}<button type="button" class="action" onclick={onretry}>Try again</button>{/if}
			</p>
		{:else if live}
			<p class="meta live">
				<span class="dot" aria-hidden="true"></span>
				{#if turn.pieces.length}
					Writing, {elapsed} s
				{:else if thinking}
					Thinking, {elapsed} s
				{:else if reading}
					Reading {reading.count === 1 ? '1 passage' : `${reading.count} passages`} from {list(reading.sources)}, {elapsed} s
				{:else}
					Finding passages, {elapsed} s
				{/if}
				{#if hasThinkingText}
					<button
						type="button"
						class="action"
						aria-expanded={showThinking}
						aria-controls="thinking-{number}"
						onclick={() => (showThinking = !showThinking)}
					>
						{showThinking ? 'Hide thinking' : 'Show thinking'}
					</button>
				{/if}
			</p>
			{#if hasThinkingText && showThinking}
				<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
				<div
					class="thinking"
					id="thinking-{number}"
					tabindex="0"
					role="region"
					aria-label="The model's thinking"
					bind:this={thinkingBox}
					onscroll={scrolledThinking}
					transition:slide={reduced.current ? { duration: 0 } : { duration: 220, easing: easeOut }}
				>
					{thinking}
				</div>
			{/if}
		{:else}
			<div class="assistant-foot" bind:this={tail}>
				<div class="icon-actions">
					<button
						type="button"
						class="icon-action"
						title={copied ? 'Copied' : 'Copy answer'}
						aria-label={copied ? 'Copied answer' : 'Copy answer'}
						onclick={copyAnswer}
					>
						{#if copied}
							<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.5l3 3 7-7" /></svg>
						{:else}
							<svg viewBox="0 0 16 16" aria-hidden="true">
								<rect x="5" y="5" width="8" height="8" rx="1.5" />
								<path d="M3.5 11H3a1.5 1.5 0 0 1-1.5-1.5V3A1.5 1.5 0 0 1 3 1.5h6.5A1.5 1.5 0 0 1 11 3v.5" />
							</svg>
						{/if}
					</button>
					{#if onsave && saved && onopennote}
						<button type="button" class="text-action" onclick={onopennote}>Open saved note</button>
					{:else if onsave}
						<button
							type="button"
							class="icon-action"
							title="Save to note"
							aria-label="Save to note"
							onclick={save}
						>
							<svg viewBox="0 0 16 16" aria-hidden="true">
								<path d="M4 2.5h8a1 1 0 0 1 1 1v10l-5-3-5 3v-10a1 1 0 0 1 1-1z" />
							</svg>
						</button>
					{/if}
				</div>
				<p class="meta-inline">
					{turn.model}{#if turn.deep}, Deep search{/if} · {seconds(turn.timings.total_ms)} s
					{#if total > 0 && missing > 0}
						· <button type="button" class="action problem" onclick={showUnverified}>
							{missing} unverified
						</button>
					{/if}
				</p>
			</div>
			{#if saveError}<p class="meta problem" role="alert">{saveError}</p>{/if}
		{/if}
	</div>
</article>

<style>
	.turn {
		display: flex;
		flex-direction: column;
		gap: 1.1rem;
	}
	.turn + :global(.turn) {
		margin-top: 2rem;
	}
	.turn.fill {
		min-height: calc(100dvh - var(--reserved, 12rem));
	}
	.user-row {
		display: flex;
		justify-content: flex-end;
	}
	.user-bubble {
		margin: 0;
		max-width: min(82%, 34rem);
		padding: 0.7rem 1.05rem;
		border-radius: 1.25rem;
		background: var(--user-bubble);
		color: var(--ink);
		font-size: var(--t-m);
		font-weight: 400;
		line-height: 1.5;
		overflow-wrap: anywhere;
		scroll-margin-top: 4.5rem;
	}
	.assistant-body {
		width: 100%;
		min-width: 0;
	}
	.plates {
		display: flex;
		flex-wrap: wrap;
		gap: 0.85rem 1.1rem;
		margin: 1rem 0 0;
	}
	.plate {
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
		width: min-content;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		text-align: left;
		cursor: pointer;
	}
	.plate :global(img) {
		height: 7.5rem;
		width: auto;
		max-width: none;
		border-radius: var(--r-sm);
	}
	.caption {
		display: -webkit-box;
		overflow: hidden;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		color: var(--ink-2);
		font-size: 0.8rem;
		line-height: 1.35;
	}
	.assistant-foot {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.45rem 0.85rem;
		margin-top: 0.5rem;
		scroll-margin-bottom: 7.5rem;
	}
	.icon-actions {
		display: inline-flex;
		align-items: center;
		gap: 0.25rem;
	}
	.icon-action {
		display: grid;
		place-items: center;
		width: 1.95rem;
		height: 1.95rem;
		border: 0;
		border-radius: var(--r-sm);
		background: transparent;
		color: var(--ink-2);
		cursor: pointer;
		transition:
			background-color var(--dur) var(--ease),
			color var(--dur) var(--ease);
	}
	.icon-action:hover {
		background: var(--hover);
		color: var(--ink);
	}
	.icon-action svg {
		width: 0.95rem;
		height: 0.95rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.6;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.text-action {
		padding: 0.25rem 0.4rem;
		border: 0;
		border-radius: var(--r-sm);
		background: transparent;
		color: var(--ink);
		font-size: 0.8rem;
		font-weight: 500;
		text-decoration: underline;
		cursor: pointer;
	}
	.meta,
	.meta-inline {
		margin: 0;
		font-size: 0.8rem;
		color: var(--ink-2);
	}
	.meta {
		margin-top: 0.65rem;
	}
	.problem {
		color: var(--danger);
	}
	.action {
		margin-left: 0.4rem;
		padding: 0;
		border: 0;
		background: none;
		color: var(--ink);
		font-size: inherit;
		font-weight: 600;
		text-decoration: underline;
		cursor: pointer;
	}
	.action.problem {
		margin-left: 0;
		color: var(--danger);
	}
	.live {
		display: flex;
		gap: 0.5rem;
		align-items: center;
	}
	.dot {
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--ink);
		animation: pulse 1.2s ease-in-out infinite;
	}
	@keyframes pulse {
		50% {
			opacity: 0.25;
		}
	}
	.thinking {
		max-height: 12rem;
		margin: 0.5rem 0 0;
		padding: 0.25rem 0 0.25rem 0.85rem;
		overflow-y: auto;
		border-left: 2px solid var(--line);
		color: var(--ink-2);
		font-size: 0.82rem;
		line-height: 1.55;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	@media (max-width: 719px) {
		.plates {
			flex-wrap: nowrap;
			overflow-x: auto;
			padding-bottom: 0.25rem;
		}
		.plate :global(img) {
			height: 6rem;
		}
	}
	@media (pointer: coarse) {
		.icon-action {
			width: 2.35rem;
			height: 2.35rem;
		}
	}
</style>
