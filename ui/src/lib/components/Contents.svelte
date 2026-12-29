<script lang="ts">
	import type { ChatSummary, NoteSummary, Progress, Source, StudyKind, StudySummary } from '#lib/api.ts';
	import { embeddingNote, readingNote, sourceMeta, transcribingNote } from '#lib/format.ts';
	import { closeOnBack, popLayer, pushLayer } from '#lib/layers.svelte.ts';

	let {
		sources,
		embedding,
		active,
		ready,
		inert = false,
		pending = [],
		fresh = new Set<string>(),
		chats,
		chat,
		notes,
		studies,
		writing = [],
		reports = [],
		open = $bindable(false),
		collapsed = $bindable(false),
		onadd,
		onopen,
		onexclude,
		onchat,
		onnewchat,
		onnote,
		onnewnote,
		onnewreport,
		onstudy,
		onnewstudy
	}: {
		sources: Source[];
		embedding?: Progress;
		active: string | null;
		ready: boolean;
		inert?: boolean;
		pending?: string[];
		fresh?: Set<string>;
		chats: ChatSummary[];
		chat: string | null;
		notes: NoteSummary[];
		studies: StudySummary[];
		writing?: { kind: StudyKind; detail: string }[];
		reports?: string[];
		/** Below 960px, opens the off-canvas sidebar drawer. */
		open?: boolean;
		/** On desktop (>= 960px), collapses the sidebar. */
		collapsed?: boolean;
		onadd: () => void;
		onopen: (source: Source) => void;
		onexclude: (sources: Source[], excluded: boolean) => void;
		onchat: (id: string) => void;
		onnewchat: () => void;
		onnote: (id: string) => void;
		onnewnote: () => void;
		onnewreport: () => void;
		onstudy: (set: StudySummary) => void;
		onnewstudy: (kind: Exclude<StudyKind, 'audio'>) => void;
	} = $props();

	const off = $derived(sources.filter((s) => s.excluded));
	const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
	function studyMeta(s: StudySummary): string {
		switch (s.kind) {
			case 'flashcards':
				return `${count(s.count, 'card', 'cards')}${s.due ? `, ${s.due} due` : ''}`;
			case 'quiz':
				return `${count(s.count, 'question', 'questions')}${s.best !== null ? `, best ${s.best}/${s.count}` : ''}`;
			case 'table':
				return `Table, ${count(s.count, 'row', 'rows')}`;
			case 'slides':
				return count(s.count, 'slide', 'slides');
			case 'mindmap':
				return 'Mind map';
			case 'infographic':
				return 'Infographic';
			case 'audio':
				return s.seconds ? `Audio, ${Math.max(1, Math.round(s.seconds / 60))} min` : 'Audio, recording…';
		}
	}
	const WRITING = {
		flashcards: 'Writing flashcards…',
		quiz: 'Writing a quiz…',
		mindmap: 'Drawing a mind map…',
		table: 'Building a table…',
		slides: 'Making slides…',
		infographic: 'Laying out an infographic…',
		audio: 'Writing an audio overview…'
	};

	let panel = $state<HTMLElement>();
	let closeBtn = $state<HTMLButtonElement>();
	let returnTo: HTMLElement | null = null;

	$effect(() => {
		if (open) {
			returnTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
			closeBtn?.focus();
			pushLayer('contents');
		} else if (returnTo) {
			const target = returnTo;
			returnTo = null;
			if (!panel?.contains(document.activeElement) && document.activeElement !== document.body) return;
			target.focus();
		}
	});

	closeOnBack('contents', () => open, () => (open = false));
	$effect(() => {
		if (!open) popLayer('contents');
	});

	const pick =
		<A extends unknown[]>(action: (...args: A) => void) =>
		async (...args: A) => {
			open = false;
			await popLayer('contents');
			action(...args);
		};
</script>

<svelte:window
	onkeydown={(e) => {
		if (open && e.key === 'Escape' && !e.defaultPrevented) {
			e.preventDefault();
			open = false;
		}
	}}
/>

{#if open}
	<button type="button" class="scrim" aria-label="Close sidebar" tabindex="-1" onclick={() => (open = false)}></button>
{/if}

<aside class="sidebar" class:open class:collapsed aria-label="Contents" {inert} bind:this={panel}>
	<div class="sidebar-top">
		<a class="new-nb" href="/">
			<span class="plus" aria-hidden="true">+</span>
			<span>New notebook</span>
		</a>
		<button
			type="button"
			class="icon-btn mobile-close"
			bind:this={closeBtn}
			aria-label="Close sidebar"
			onclick={() => (open = false)}
		>
			<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>
		</button>
		<button
			type="button"
			class="icon-btn desktop-collapse"
			aria-label="Collapse sidebar"
			title="Collapse sidebar"
			onclick={() => (collapsed = true)}
		>
			<svg viewBox="0 0 20 20" aria-hidden="true">
				<rect x="2.5" y="3.5" width="15" height="13" rx="2.5" />
				<path d="M7.5 3.5v13" />
			</svg>
		</button>
	</div>

	<div class="scroll">
		{#if ready}
			{#if sources.length}
				<section class="part">
					<div class="part-head">
						<h2>Conversations</h2>
						<button type="button" class="mini-add" aria-label="New conversation" onclick={pick(onnewchat)}>+</button>
					</div>
					{#if chats.length}
						<ul>
							{#each chats as summary (summary.id)}
								<li class:active={summary.id === chat}>
									<button
										type="button"
										class="row-btn"
										aria-current={summary.id === chat ? 'page' : undefined}
										onclick={() => pick(onchat)(summary.id)}
									>
										<span class="row-title">{summary.title}</span>
									</button>
								</li>
							{/each}
						</ul>
					{:else}
						<p class="empty-note">No conversations yet.</p>
					{/if}
				</section>
			{/if}

			<section class="part sources-part">
				<div class="part-head">
					<h2>Sources</h2>
					<button type="button" class="mini-add" aria-label="Add sources" onclick={pick(onadd)}>+</button>
				</div>
				{#if sources.length || pending.length}
					<ol>
						{#each sources as source (source.id)}
							<li class:active={source.id === active} class:fresh={fresh.has(source.id)} class:off={source.excluded}>
								<button
									type="button"
									class="source"
									aria-label="{source.title}, source {source.letter}{source.excluded ? ', switched off' : ''}"
									aria-current={source.id === active ? 'true' : undefined}
									onclick={() => pick(onopen)(source)}
								>
									<span class="siglum">{source.letter}</span>
									<span class="info">
										<span class="row-title">{source.title}</span>
										{#if source.error}
											<span class="error">{source.error}</span>
										{:else if source.transcribing}
											<span class="meta">{transcribingNote(source.transcribing)}</span>
										{:else if source.reading}
											<span class="meta">{readingNote(source.reading)}</span>
										{:else if source.status === 'indexing'}
											<span class="meta">Indexing…</span>
											<span class="progress" aria-hidden="true"></span>
										{:else if source.status === 'pending'}
											<span class="meta">Pending indexing…</span>
										{:else}
											<span class="meta">{sourceMeta(source.kind, source.pages)}</span>
										{/if}
									</span>
								</button>
								<label class="switch" title="Use in answers and study sets">
									<input
										class="check quiet"
										type="checkbox"
										checked={!source.excluded}
										aria-label="Use {source.title} in answers"
										onchange={(e) => onexclude([source], !e.currentTarget.checked)}
									/>
								</label>
							</li>
						{/each}
						{#each pending as name, i (i)}
							<li class="pending">
								<span class="siglum" aria-hidden="true">…</span>
								<span class="info">
									<span class="row-title">{name}</span>
									<span class="meta">Adding…</span>
									<span class="progress" aria-hidden="true"></span>
								</span>
							</li>
						{/each}
					</ol>
				{:else}
					<p class="empty-note">Add a PDF, link, or text to begin.</p>
				{/if}
				{#if embedding}
					<p class="index-note" role="status">{embeddingNote(embedding)}</p>
				{/if}
				{#if off.length}
					<p class="off-note">
						{off.length === sources.length ? 'All' : off.length} off.
						<button type="button" class="link" onclick={() => onexclude(off, false)}>Switch all on</button>
					</p>
				{/if}
				<button type="button" class="add-row" onclick={pick(onadd)} aria-label="Add sources">
					<span aria-hidden="true">+</span> Add a source
				</button>
			</section>

			{#if sources.length}
				<section class="part">
					<div class="part-head"><h2>Study</h2></div>
					{#if studies.length || writing.length}
						<ul>
							{#each studies as set (set.id)}
								<li class:active={set.id === active}>
									<button
										type="button"
										class="row-btn"
										aria-current={set.id === active ? 'true' : undefined}
										onclick={() => pick(onstudy)(set)}
									>
										<span class="row-title">{set.title}</span>
										<span class="meta">{studyMeta(set)}</span>
									</button>
								</li>
							{/each}
							{#each writing as run, i (i)}
								<li class="pending-row">
									<span class="row-title">{WRITING[run.kind]}</span>
									{#if run.detail}<span class="meta">{run.detail}</span>{/if}
									<span class="progress" aria-hidden="true"></span>
								</li>
							{/each}
						</ul>
					{/if}
					<div class="chips">
						<button type="button" class="chip" onclick={pick(() => onnewstudy('flashcards'))}>Flashcards</button>
						<button type="button" class="chip" onclick={pick(() => onnewstudy('quiz'))}>Quiz</button>
						<button type="button" class="chip" onclick={pick(() => onnewstudy('mindmap'))}>Mind map</button>
						<button type="button" class="chip" onclick={pick(() => onnewstudy('table'))}>Table</button>
						<button type="button" class="chip" onclick={pick(() => onnewstudy('slides'))}>Slides</button>
						<button type="button" class="chip" onclick={pick(() => onnewstudy('infographic'))}>Infographic</button>
					</div>
				</section>

				<section class="part">
					<div class="part-head"><h2>Notes</h2></div>
					{#if notes.length || reports.length}
						<ul>
							{#each notes as note (note.id)}
								<li class:active={note.id === active}>
									<button
										type="button"
										class="row-btn"
										aria-current={note.id === active ? 'true' : undefined}
										onclick={() => pick(onnote)(note.id)}
									>
										<span class="row-title">{note.title}</span>
									</button>
								</li>
							{/each}
							{#each reports as name, i (i)}
								<li class="pending-row">
									<span class="row-title">Writing a {name}…</span>
									<span class="progress" aria-hidden="true"></span>
								</li>
							{/each}
						</ul>
					{/if}
					<div class="chips">
						<button type="button" class="chip" onclick={pick(onnewnote)}>+ New note</button>
						<button type="button" class="chip" onclick={pick(onnewreport)}>+ Report</button>
					</div>
				</section>
			{/if}
		{/if}
	</div>

	<div class="sidebar-foot">
		<a class="foot-link" href="/">All notebooks</a>
		<a class="foot-link" href="/settings">Settings</a>
	</div>
</aside>

<style>
	.sidebar {
		display: flex;
		flex-direction: column;
		width: 16.25rem;
		flex: none;
		height: 100dvh;
		position: sticky;
		top: 0;
		background: var(--sidebar-bg);
		border-right: 1px solid var(--line);
		font-size: var(--t-xs);
		overflow: hidden;
		z-index: 20;
	}
	.sidebar.collapsed {
		display: none;
	}
	.scrim,
	.mobile-close {
		display: none;
	}
	.sidebar-top {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.65rem 0.65rem 0.5rem;
		flex: none;
	}
	.new-nb {
		flex: 1;
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 2.35rem;
		padding: 0 0.7rem;
		border: 1px solid var(--line-strong);
		border-radius: var(--r-sm);
		background: var(--raised);
		color: var(--ink);
		font-size: var(--t-xs);
		font-weight: 500;
		text-decoration: none;
		transition:
			background-color var(--dur) var(--ease),
			border-color var(--dur) var(--ease);
	}
	.new-nb:hover {
		background: var(--hover);
		border-color: var(--edge);
	}
	.new-nb .plus {
		font-size: 1.1rem;
		line-height: 1;
		color: var(--ink-2);
	}
	.icon-btn {
		display: grid;
		place-items: center;
		width: 2.35rem;
		height: 2.35rem;
		flex: none;
		border: 0;
		border-radius: var(--r-sm);
		background: transparent;
		color: var(--ink-2);
		cursor: pointer;
		transition:
			background-color var(--dur) var(--ease),
			color var(--dur) var(--ease);
	}
	.icon-btn:hover {
		background: var(--hover);
		color: var(--ink);
	}
	.icon-btn svg {
		width: 1.05rem;
		height: 1.05rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.6;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.scroll {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		padding: 0.25rem 0.65rem 1rem;
	}
	.part + .part {
		margin-top: 1.25rem;
	}
	.part-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 0 0.45rem;
		margin-bottom: 0.35rem;
	}
	h2 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 600;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		color: var(--ink-2);
	}
	.mini-add {
		display: grid;
		place-items: center;
		width: 1.65rem;
		height: 1.65rem;
		border: 0;
		border-radius: 6px;
		background: transparent;
		color: var(--ink-2);
		font-size: 1rem;
		line-height: 1;
		cursor: pointer;
	}
	.mini-add:hover {
		background: var(--hover);
		color: var(--ink);
	}
	ol,
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.row-btn {
		display: flex;
		flex-direction: column;
		width: 100%;
		padding: 0.48rem 0.55rem;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: var(--ink);
		font-size: var(--t-xs);
		text-align: left;
		cursor: pointer;
		transition: background-color var(--dur) var(--ease);
	}
	.row-btn:hover {
		background: var(--hover);
	}
	li.active > .row-btn,
	li.active > .source {
		background: var(--hover);
		font-weight: 500;
	}
	.row-title {
		display: -webkit-box;
		overflow: hidden;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 1;
		line-clamp: 1;
		line-height: 1.35;
		overflow-wrap: anywhere;
	}
	.sources-part li {
		display: flex;
		align-items: flex-start;
		gap: 0.15rem;
		border-radius: var(--r-sm);
	}
	.sources-part li:hover {
		background: var(--hover);
	}
	.source {
		display: grid;
		flex: 1;
		grid-template-columns: 1.4rem minmax(0, 1fr);
		gap: 0.25rem;
		min-width: 0;
		padding: 0.45rem 0.45rem;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: var(--ink);
		text-align: left;
		cursor: pointer;
	}
	.switch {
		display: grid;
		place-items: center;
		padding: 0.5rem 0.45rem 0.5rem 0.15rem;
		cursor: pointer;
	}
	.check.quiet:checked {
		background: none;
		box-shadow: inset 0 0 0 1px var(--edge);
	}
	.check.quiet:checked::after {
		border-color: var(--ink-2);
	}
	.siglum {
		font-size: 0.78rem;
		font-weight: 600;
		color: var(--ink-2);
		line-height: 1.45;
	}
	li.off .row-title,
	li.off .siglum {
		color: var(--ink-2);
		opacity: 0.65;
	}
	.info {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.pending,
	.pending-row {
		padding: 0.4rem 0.55rem;
	}
	.meta,
	.empty-note,
	.index-note,
	.off-note {
		font-size: 0.76rem;
		line-height: 1.35;
		color: var(--ink-2);
	}
	.empty-note,
	.index-note,
	.off-note {
		margin: 0.25rem 0.5rem 0;
	}
	.error {
		font-size: 0.76rem;
		color: var(--danger);
	}
	.link {
		padding: 0;
		border: 0;
		background: none;
		color: var(--ink);
		font-size: inherit;
		font-weight: 600;
		text-decoration: underline;
		cursor: pointer;
	}
	.progress {
		display: block;
		height: 2px;
		margin-top: 0.35rem;
		border-radius: 999px;
		background: linear-gradient(var(--ink), var(--ink)) no-repeat left / 35% 100%, var(--line);
		animation: draw 1.6s var(--ease) infinite;
	}
	@keyframes draw {
		from {
			background-size: 0 100%, auto;
		}
		to {
			background-size: 100% 100%, auto;
		}
	}
	.add-row {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		width: 100%;
		margin-top: 0.3rem;
		padding: 0.45rem 0.55rem;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: var(--ink-2);
		font-size: var(--t-xs);
		text-align: left;
		cursor: pointer;
	}
	.add-row:hover {
		background: var(--hover);
		color: var(--ink);
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		margin: 0.45rem 0.35rem 0;
	}
	.chip {
		padding: 0.28rem 0.6rem;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: var(--raised);
		color: var(--ink-2);
		font-size: 0.78rem;
		cursor: pointer;
		transition:
			background-color var(--dur) var(--ease),
			color var(--dur) var(--ease),
			border-color var(--dur) var(--ease);
	}
	.chip:hover {
		border-color: var(--line-strong);
		background: var(--hover);
		color: var(--ink);
	}
	.sidebar-foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 0.6rem 0.9rem max(0.6rem, env(safe-area-inset-bottom));
		border-top: 1px solid var(--line);
		flex: none;
	}
	.foot-link {
		color: var(--ink-2);
		font-size: 0.82rem;
		text-decoration: none;
		padding: 0.3rem 0.25rem;
	}
	.foot-link:hover {
		color: var(--ink);
	}

	/* Mobile & tablet (< 960px): hidden off-canvas by default, opened via ≡ */
	@media (max-width: 959px) {
		.desktop-collapse {
			display: none;
		}
		.mobile-close {
			display: grid;
		}
		.sidebar {
			position: fixed;
			inset: 0 auto 0 0;
			width: min(17.5rem, 84vw);
			transform: translateX(-100%);
			transition:
				transform 200ms var(--ease-out),
				visibility 200ms var(--ease-out);
			visibility: hidden;
			box-shadow: var(--shadow-2);
			z-index: 40;
		}
		.sidebar.open,
		.sidebar.collapsed.open {
			display: flex;
			transform: translateX(0);
			visibility: visible;
		}
		.scrim {
			display: block;
			position: fixed;
			inset: 0;
			z-index: 39;
			border: 0;
			background: var(--scrim);
		}
	}
	@media (pointer: coarse) {
		.row-btn,
		.source,
		.add-row,
		.chip,
		.foot-link {
			min-height: 2.35rem;
		}
		.switch {
			padding: 0.65rem 0.6rem;
		}
	}
</style>
