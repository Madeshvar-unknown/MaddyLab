<script lang="ts">
	import { tick } from 'svelte';
	import { goto } from '$app/navigation';
	import { api, describe, type Notebook } from '#lib/api.ts';

	let {
		notebook,
		error,
		covered,
		sidebarCollapsed = false,
		hasChat = false,
		onretry,
		oncontents,
		onsearch,
		onstyle,
		onexportzip,
		onexportbib,
		onnewchat,
		onexportchat,
		onemailchat,
		ondeletechat,
		onrenamed
	}: {
		notebook: Notebook | null;
		error: string | null;
		covered: boolean;
		sidebarCollapsed?: boolean;
		hasChat?: boolean;
		onretry: () => void;
		oncontents: () => void;
		onsearch: () => void;
		onstyle: () => void;
		onexportzip: () => void;
		onexportbib: () => void;
		onnewchat?: () => void;
		onexportchat?: () => void;
		onemailchat?: () => void;
		ondeletechat?: () => void;
		onrenamed: (next: Notebook) => void;
	} = $props();

	const STYLE_NAMES = { default: '', tutor: 'Tutor', custom: 'Custom' } as const;

	let renaming = $state(false);
	let newTitle = $state('');
	let deleting = $state(false);
	let moreOpen = $state(false);
	let titleError = $state<string | null>(null);
	let loadingSeconds = $state(0);
	let renameButton = $state<HTMLButtonElement>();
	let deleteButton = $state<HTMLButtonElement>();
	let moreButton = $state<HTMLButtonElement>();
	let cancelDelete = $state<HTMLButtonElement>();

	$effect(() => {
		if (notebook || error) {
			loadingSeconds = 0;
			return;
		}
		const started = Date.now();
		const timer = setInterval(() => {
			loadingSeconds = Math.floor((Date.now() - started) / 1000);
		}, 1000);
		return () => clearInterval(timer);
	});

	async function startRename() {
		if (!notebook) return;
		newTitle = notebook.title;
		titleError = null;
		renaming = true;
		await tick();
		document.getElementById('notebook-title')?.focus();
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
	}

	async function stopDeleting() {
		deleting = false;
		await tick();
		deleteButton?.focus();
	}

	function closeMore() {
		moreOpen = false;
	}

	function runMore(action?: () => void) {
		moreOpen = false;
		action?.();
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

<header class="topbar" inert={covered}>
	<div class="left">
		<button
			type="button"
			class="icon-btn sidebar-toggle"
			class:always-show={sidebarCollapsed}
			aria-label="Open sidebar"
			title="Toggle sidebar"
			onclick={oncontents}
		>
			<svg viewBox="0 0 20 20" aria-hidden="true">
				<path d="M3 5.5h14M3 10h14M3 14.5h14" />
			</svg>
		</button>
		<h1 class="nb-title">{notebook?.title ?? 'MaddyLab'}</h1>
	</div>

	{#if notebook && !renaming && !deleting}
		<div class="more-wrap">
			<button
				type="button"
				class="icon-btn more-toggle"
				bind:this={moreButton}
				aria-label="Notebook options"
				aria-haspopup="menu"
				aria-expanded={moreOpen}
				onclick={() => (moreOpen = !moreOpen)}
			>
				<svg viewBox="0 0 20 20" aria-hidden="true">
					<circle cx="4.5" cy="10" r="1.4" />
					<circle cx="10" cy="10" r="1.4" />
					<circle cx="15.5" cy="10" r="1.4" />
				</svg>
			</button>
			{#if moreOpen}
				<button type="button" class="menu-scrim" tabindex="-1" aria-label="Close menu" onclick={closeMore}></button>
				<div class="more-menu" role="menu" aria-label="Notebook actions">
					{#if notebook.sources.length > 0}
						<button type="button" role="menuitem" onclick={() => runMore(onsearch)}>
							Search
						</button>
					{/if}
					<button type="button" role="menuitem" onclick={() => runMore(onstyle)}>
						Style{notebook.chat.goal !== 'default' ? `: ${STYLE_NAMES[notebook.chat.goal]}` : ''}
					</button>
					<button type="button" role="menuitem" onclick={() => runMore(onexportzip)}>
						Export ZIP
					</button>
					{#if notebook.sources.length > 0}
						<button type="button" role="menuitem" onclick={() => runMore(onexportbib)}>
							Export BibTeX
						</button>
					{/if}
					<button type="button" role="menuitem" bind:this={renameButton} onclick={() => runMore(startRename)}>
						Rename
					</button>
					{#if hasChat}
						<div class="sep" role="separator"></div>
						<button type="button" role="menuitem" onclick={() => runMore(onnewchat)}>
							New conversation
						</button>
						<button type="button" role="menuitem" onclick={() => runMore(onexportchat)}>
							Export Markdown
						</button>
						<button type="button" role="menuitem" onclick={() => runMore(onemailchat)}>
							Send by email
						</button>
						<button type="button" role="menuitem" class="danger" onclick={() => runMore(ondeletechat)}>
							Delete conversation
						</button>
					{/if}
					<div class="sep" role="separator"></div>
					<button type="button" role="menuitem" class="danger" bind:this={deleteButton} onclick={() => runMore(startDelete)}>
						Delete notebook
					</button>
				</div>
			{/if}
		</div>
	{/if}
</header>

{#if error || !notebook || renaming || deleting || titleError}
	<div class="status-strip" inert={covered}>
		{#if error}
			<p class="problem" role="alert">
				{error}
				<button type="button" class="link-btn" onclick={onretry}>Try again</button>
			</p>
		{:else if !notebook}
			<p class="lede" role="status">
				Opening the notebook…{#if loadingSeconds >= 3} ({loadingSeconds} s — still waiting for the server){/if}
			</p>
			{#if loadingSeconds >= 6}
				<p class="hint">
					Large notebooks index in the background. <button type="button" class="link-btn" onclick={onretry}>Retry</button>
				</p>
			{/if}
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
					<button type="submit" class="btn btn-primary btn-sm" disabled={!newTitle.trim()}>Save</button>
					<button type="button" class="btn btn-quiet btn-sm" onclick={stopRenaming}>Cancel</button>
				</form>
			{/if}
			{#if deleting}
				<div class="confirm" role="alert">
					<p>
						Delete <strong>{notebook.title}</strong>? Its folder moves to <code>.trash</code> in your library.
					</p>
					<div class="confirm-actions">
						<button type="button" class="btn btn-sm danger-btn" onclick={deleteNotebook}>Delete notebook</button>
						<button type="button" class="btn btn-quiet btn-sm" bind:this={cancelDelete} onclick={stopDeleting}>Cancel</button>
					</div>
				</div>
			{/if}
			{#if titleError}<p class="problem" role="alert">{titleError}</p>{/if}
		{/if}
	</div>
{/if}

<style>
	.topbar {
		position: sticky;
		top: 0;
		z-index: 15;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.75rem;
		height: 3.5rem;
		padding: 0 0.75rem;
		background: color-mix(in srgb, var(--page) 92%, transparent);
		backdrop-filter: blur(8px);
		border-bottom: 1px solid var(--line);
	}
	.left {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		min-width: 0;
		flex: 1;
	}
	.nb-title {
		margin: 0;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: var(--t-s);
		font-weight: 600;
		letter-spacing: -0.01em;
		color: var(--ink);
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
		width: 1.2rem;
		height: 1.2rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.75;
		stroke-linecap: round;
	}
	.more-toggle svg {
		fill: currentColor;
		stroke: none;
	}
	@media (min-width: 960px) {
		.sidebar-toggle:not(.always-show) {
			display: none;
		}
		.topbar {
			padding-inline: 1.25rem;
		}
	}
	.more-wrap {
		position: relative;
		flex: none;
	}
	.menu-scrim {
		position: fixed;
		inset: 0;
		z-index: 25;
		border: 0;
		background: transparent;
	}
	.more-menu {
		position: absolute;
		top: calc(100% + 0.35rem);
		right: 0;
		z-index: 26;
		display: flex;
		flex-direction: column;
		min-width: 13rem;
		padding: 0.35rem;
		border: 1px solid var(--line-strong);
		border-radius: var(--r-md);
		background: var(--raised);
		box-shadow: var(--shadow-2);
	}
	.more-menu button {
		display: flex;
		align-items: center;
		min-height: 2.4rem;
		padding: 0.45rem 0.75rem;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: var(--ink);
		font-size: var(--t-xs);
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
		color: var(--danger);
	}
	.sep {
		height: 1px;
		margin: 0.3rem 0.35rem;
		background: var(--line);
	}
	.status-strip {
		width: min(100% - 2rem, var(--measure));
		margin: 1rem auto 0;
	}
	.lede,
	.hint {
		margin: 0.4rem 0;
		color: var(--ink-2);
		font-size: var(--t-s);
	}
	.problem {
		margin: 0.4rem 0;
		color: var(--danger);
		font-size: var(--t-s);
	}
	.link-btn {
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
	.rename {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
	}
	.rename input {
		flex: 1 1 12rem;
		min-width: 0;
		height: var(--control-h);
		padding: 0 0.75rem;
		border: 1px solid var(--field-border);
		border-radius: var(--r-sm);
		background: var(--raised);
		font-size: var(--t-s);
	}
	.rename input:focus {
		outline: none;
		border-color: var(--ink);
		box-shadow: var(--ring);
	}
	.confirm {
		padding: 0.85rem 1rem;
		border: 1px solid var(--line-strong);
		border-radius: var(--r-md);
		background: var(--sunken);
		font-size: var(--t-xs);
	}
	.confirm p {
		margin: 0 0 0.65rem;
	}
	.confirm-actions {
		display: flex;
		gap: 0.5rem;
	}
	.danger-btn {
		border-color: var(--danger);
		background: var(--danger);
		color: #fff;
	}
	@media (pointer: coarse) {
		.more-menu button {
			min-height: 2.75rem;
		}
	}
</style>
