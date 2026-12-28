<script lang="ts">
	import { tick } from 'svelte';
	import { goto } from '$app/navigation';
	import { api, describe, type Notebook } from '#lib/api.ts';

	let {
		notebook,
		error,
		covered,
		onretry,
		oncontents,
		onsearch,
		onstyle,
		onexportzip,
		onexportbib,
		onrenamed
	}: {
		notebook: Notebook | null;
		/** Why the notebook didn't open. */
		error: string | null;
		/** Something covers the page, so the heading can't be used. */
		covered: boolean;
		onretry: () => void;
		oncontents: () => void;
		onsearch: () => void;
		onstyle: () => void;
		onexportzip: () => void;
		onexportbib: () => void;
		onrenamed: (next: Notebook) => void;
	} = $props();

	const STYLE_NAMES = { default: '', tutor: 'Tutor', custom: 'your own' } as const;

	let renaming = $state(false);
	let newTitle = $state('');
	let deleting = $state(false);
	let exporting = $state(false);
	let moreOpen = $state(false);
	let titleError = $state<string | null>(null);
	let titleVisible = $state(true);
	let heading = $state<HTMLElement>();
	let renameButton = $state<HTMLButtonElement>();
	let deleteButton = $state<HTMLButtonElement>();
	let moreButton = $state<HTMLButtonElement>();
	let cancelDelete = $state<HTMLButtonElement>();

	// On phones the header keeps the notebook's name once its title scrolls away.
	$effect(() => {
		if (!heading) return;
		const watcher = new IntersectionObserver(([entry]) => (titleVisible = entry.isIntersecting));
		watcher.observe(heading);
		return () => watcher.disconnect();
	});

	async function startRename() {
		if (!notebook) return;
		newTitle = notebook.title;
		titleError = null;
		renaming = true;
		await tick();
		const input = document.getElementById('notebook-title');
		input?.focus();
		// The title block scrolls under the sticky header once a conversation is read.
		input?.scrollIntoView({ block: 'center' });
	}

	async function stopRenaming() {
		renaming = false;
		await tick();
		renameButton?.focus();
	}

	async function startDelete() {
		deleting = true;
		titleError = null;
		await tick();
		cancelDelete?.focus();
		cancelDelete?.scrollIntoView({ block: 'center' });
	}

	async function stopDeleting() {
		deleting = false;
		await tick();
		deleteButton?.focus();
	}

	function closeMore() {
		moreOpen = false;
	}

	function runMore(action: () => void) {
		moreOpen = false;
		action();
	}

	async function saveTitle(event: SubmitEvent) {
		event.preventDefault();
		if (!notebook) return;
		try {
			onrenamed(await api.renameNotebook(notebook.slug, newTitle.trim()));
			await stopRenaming();
		} catch (e) {
			titleError = describe(e);
		}
	}

	async function deleteNotebook() {
		if (!notebook) return;
		try {
			await api.deleteNotebook(notebook.slug);
			await goto('/');
		} catch (e) {
			titleError = describe(e);
		}
	}
</script>

<svelte:window
	onkeydown={(e) => {
		if (moreOpen && e.key === 'Escape') {
			e.preventDefault();
			moreOpen = false;
			moreButton?.focus();
		}
	}}
/>

<header class="head" inert={covered}>
	<a class="back" href="/">Notebooks</a>
	{#if notebook}
		<button class="action quiet contents-toggle" onclick={oncontents}>Contents</button>
		<span class="head-title" class:shown={!titleVisible} aria-hidden="true">{notebook.title}</span>
		{#if !renaming && !deleting}
			<span class="tools">
				{#if notebook.sources.length > 0}
					<button class="action quiet" title="Search this notebook (Ctrl+K)" onclick={onsearch}>Search</button>
				{/if}
				<button
					class="action quiet"
					class:styled={notebook.chat.goal !== 'default'}
					aria-label="Answer style{notebook.chat.goal !== 'default' ? `: ${STYLE_NAMES[notebook.chat.goal]}` : ''}"
					onclick={onstyle}
				>
					<span class="long">Answer style</span><span class="short">Style</span>{#if notebook.chat.goal !== 'default'}<span class="goal-name">: {STYLE_NAMES[notebook.chat.goal]}</span>{/if}
				</button>
				{#if exporting}
					<span class="export-group desktop-tool">
						<button
							class="action"
							onclick={() => {
								exporting = false;
								onexportzip();
							}}
						>
							ZIP
						</button>
						{#if notebook.sources.length > 0}
							<button
								class="action"
								onclick={() => {
									exporting = false;
									onexportbib();
								}}
							>
								BibTeX
							</button>
						{/if}
						<button class="action quiet" onclick={() => (exporting = false)}>Cancel</button>
					</span>
				{:else}
					<button class="action quiet desktop-tool" onclick={() => (exporting = true)}>Export</button>
				{/if}
				<button class="action quiet desktop-tool" bind:this={renameButton} onclick={startRename}>Rename</button>
				<button class="action quiet desktop-tool" bind:this={deleteButton} onclick={startDelete}>Delete</button>
				<span class="more-wrap">
					<button
						type="button"
						class="action quiet more-toggle"
						bind:this={moreButton}
						aria-label="More notebook actions"
						aria-haspopup="menu"
						aria-expanded={moreOpen}
						onclick={() => (moreOpen = !moreOpen)}
					>
						More
					</button>
					{#if moreOpen}
						<button type="button" class="menu-scrim" tabindex="-1" aria-label="Close menu" onclick={closeMore}></button>
						<div class="more-menu" role="menu" aria-label="Notebook actions">
							<button type="button" role="menuitem" onclick={() => runMore(onexportzip)}>Export ZIP</button>
							{#if notebook.sources.length > 0}
								<button type="button" role="menuitem" onclick={() => runMore(onexportbib)}>Export BibTeX</button>
							{/if}
							<button type="button" role="menuitem" onclick={() => runMore(startRename)}>Rename</button>
							<button type="button" role="menuitem" class="danger" onclick={() => runMore(startDelete)}>Delete</button>
						</div>
					{/if}
				</span>
			</span>
		{/if}
	{/if}
</header>

<div class="title-block" inert={covered}>
	{#if error}
		<p class="problem">
			{error}
			<button class="action" onclick={onretry}>Try again</button>
		</p>
	{:else if !notebook}
		<p class="lede">Opening the notebook…</p>
	{:else}
		{#if renaming}
			<form class="rename" onsubmit={saveTitle}>
				<label class="visually-hidden" for="notebook-title">Notebook name</label>
				<input
					id="notebook-title"
					bind:value={newTitle}
					required
					onkeydown={(e) => e.key === 'Escape' && stopRenaming()}
				/>
				<button class="action" disabled={!newTitle.trim()}>Save</button>
				<button type="button" class="action quiet" onclick={stopRenaming}>Cancel</button>
			</form>
		{:else}
			<h1 bind:this={heading}>{notebook.title}</h1>
		{/if}
		{#if deleting}
			<div class="confirm" role="alert">
				<p>
					Delete {notebook.title}? Its folder moves to .trash in your MaddyLab library, so you can still get it back
					from there.
				</p>
				<p>
					<button class="action danger" onclick={deleteNotebook}>Delete notebook</button>
					<button class="action quiet" bind:this={cancelDelete} onclick={stopDeleting}>Cancel</button>
				</p>
			</div>
		{/if}
		{#if titleError}<p class="problem" role="alert">{titleError}</p>{/if}
	{/if}
</div>

<style>
	/* The running head, as at the top of a printed page. */
	.head {
		grid-area: head;
		position: sticky;
		top: 0;
		z-index: 5;
		display: flex;
		gap: 1.5rem;
		align-items: baseline;
		padding: 1rem 0 0.75rem;
		border-bottom: 1px solid var(--line);
		background: var(--page);
		font-size: var(--t-xs);
		font-style: italic;
	}
	.back {
		padding: 0.3rem 0;
		color: var(--ink-2);
		text-decoration: none;
		white-space: nowrap;
	}
	.back::before {
		content: '‹ ';
		font-style: normal;
	}
	.back:hover {
		color: var(--ink);
	}
	.head-title {
		flex: 1 1 auto;
		min-width: 0;
		overflow: hidden;
		color: var(--ink);
		text-overflow: ellipsis;
		white-space: nowrap;
		opacity: 0;
		transition: opacity 160ms var(--ease);
	}
	.head-title.shown {
		opacity: 1;
	}
	.tools {
		display: flex;
		flex: none;
		gap: 1.25rem;
		align-items: baseline;
		margin-left: auto;
	}
	.more-wrap {
		display: none;
		position: relative;
	}
	.menu-scrim {
		position: fixed;
		inset: 0;
		z-index: 20;
		border: 0;
		background: transparent;
	}
	.more-menu {
		position: absolute;
		top: calc(100% + 0.35rem);
		right: 0;
		z-index: 21;
		display: flex;
		flex-direction: column;
		min-width: 11.5rem;
		padding: 0.35rem;
		border: 1px solid var(--line-strong);
		border-radius: var(--r-md);
		background: var(--raised);
		box-shadow: var(--shadow-2);
	}
	.more-menu button {
		display: flex;
		align-items: center;
		min-height: 2.75rem;
		padding: 0.5rem 0.75rem;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: var(--ink);
		font-size: var(--t-s);
		font-style: normal;
		font-weight: 500;
		text-align: left;
		white-space: nowrap;
		cursor: pointer;
	}
	.more-menu button:hover,
	.more-menu button:focus-visible {
		background: var(--hover);
	}
	.more-menu button.danger {
		margin-top: 0.2rem;
		border-top: 1px solid var(--line);
		border-radius: 0 0 var(--r-sm) var(--r-sm);
		padding-top: 0.7rem;
		color: var(--danger);
	}
	.export-group {
		display: inline-flex;
		gap: 0.65rem;
		align-items: baseline;
	}
	.title-block {
		grid-area: title;
		padding: 3rem 0 0.5rem;
	}
	h1 {
		margin: 0 0 2rem;
		font-size: var(--t-display);
		font-weight: 500;
		font-variation-settings: 'opsz' 72;
		line-height: 1.08;
		letter-spacing: -0.02em;
		text-wrap: balance;
	}
	.rename {
		display: flex;
		gap: 1rem;
		align-items: center;
		margin: 0 0 2rem;
	}
	.rename input {
		flex: 1;
		min-width: 0;
		height: var(--control-h);
		padding: 0 0.6rem;
		border: 1px solid var(--field-border);
		border-radius: var(--r-sm);
		background: var(--raised);
		font-size: var(--t-xl);
		transition:
			border-color var(--dur) var(--ease),
			box-shadow var(--dur) var(--ease);
	}
	.rename input:hover {
		border-color: var(--field-border-hover);
	}
	.rename input:focus {
		outline: none;
		border-color: var(--rubric);
		box-shadow: var(--ring);
	}
	.action {
		padding: 0;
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
	.action.quiet {
		color: var(--ink-2);
		font-style: italic;
		font-weight: 400;
	}
	.action.quiet:hover:not(:disabled) {
		color: var(--ink);
	}
	.action.danger {
		color: var(--danger);
	}
	.action.danger:hover:not(:disabled) {
		color: color-mix(in srgb, var(--danger) 80%, var(--ink));
	}
	.confirm {
		margin: -1.5rem 0 2rem;
		font-size: var(--t-s);
	}
	.confirm p {
		margin: 0 0 0.5rem;
	}
	.confirm .action + .action {
		margin-left: 1rem;
	}
	.lede {
		margin: 0 0 1.25rem;
		color: var(--ink-2);
		font-size: var(--t-m);
		font-style: italic;
	}
	.problem {
		color: var(--danger);
	}
	.problem .action {
		margin-left: 0.75rem;
	}
	.contents-toggle,
	.short {
		display: none;
	}
	.head .action {
		padding: 0.3rem 0;
		white-space: nowrap;
	}
	/* Fingers need more than the text's height to hit these. */
	@media (pointer: coarse) {
		.head .action,
		.back {
			padding: 0.65rem 0;
		}
	}

	/* Without room for the contents column, the contents open as a drawer
	   from the running head. */
	@media (max-width: 1239px) {
		.contents-toggle {
			display: inline;
		}
	}

	/* Below 900px the inline tools leave too little room for a readable title. */
	@media (max-width: 899px) {
		.head-title {
			display: none;
		}
	}

	@media (max-width: 719px) {
		.head {
			margin-inline: -1rem;
			padding-inline: 1rem;
		}
		.title-block {
			padding-top: 2rem;
		}
		h1 {
			font-size: var(--t-xxl);
			margin-bottom: 1.5rem;
		}
		.contents-toggle,
		.long {
			display: none;
		}
		.short {
			display: inline;
		}
	}

	/* Phones: keep Search, Style and a More menu on one uncluttered line so
	   Export, Rename and Delete are never clipped or hidden off-screen. */
	@media (max-width: 640px) {
		.head {
			gap: 0.75rem;
			align-items: center;
		}
		.back {
			flex: none;
		}
		.tools {
			align-items: center;
			gap: 0.9rem;
		}
		.desktop-tool {
			display: none;
		}
		.more-wrap {
			display: inline-flex;
			align-items: center;
		}
		.more-toggle {
			display: inline-flex;
			align-items: center;
			gap: 0.2rem;
			color: var(--ink);
			font-style: normal;
			font-weight: 500;
		}
		.more-toggle::after {
			content: '▾';
			font-size: 0.75em;
			color: var(--ink-2);
		}
		.goal-name {
			display: none;
		}
		.action.styled::after {
			content: '';
			display: inline-block;
			width: 0.35rem;
			height: 0.35rem;
			margin-left: 0.3rem;
			border-radius: 50%;
			background: var(--rubric);
			vertical-align: 0.15em;
		}
	}
</style>
