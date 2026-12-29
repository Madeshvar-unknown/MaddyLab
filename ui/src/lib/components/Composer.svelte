<script lang="ts">
	import type { ModelProfile } from '#lib/api.ts';

	let {
		sourceCount,
		busy = false,
		profiles = [],
		selectedProfile = $bindable(''),
		onask,
		onstop,
		onadd
	}: {
		sourceCount: number;
		busy?: boolean;
		profiles?: ModelProfile[];
		selectedProfile?: string;
		onask: (question: string, deep: boolean) => void;
		onstop: () => void;
		onadd?: () => void;
	} = $props();

	let question = $state('');
	let deep = $state(false);
	let menuOpen = $state(false);
	let field: HTMLTextAreaElement;

	export function focus() {
		field.focus();
	}

	export function restore(text: string) {
		if (question.trim()) return;
		question = text;
		requestAnimationFrame(grow);
	}

	export function forget(text: string) {
		if (question.trim() !== text) return;
		question = '';
		requestAnimationFrame(grow);
	}

	function grow() {
		if (!field) return;
		field.style.height = 'auto';
		field.style.height = `${field.scrollHeight}px`;
	}

	function submit(event: SubmitEvent) {
		event.preventDefault();
		const q = question.trim();
		if (!q || busy) return;
		menuOpen = false;
		onask(q, deep);
		question = '';
		deep = false;
		requestAnimationFrame(grow);
	}

	function keydown(event: KeyboardEvent) {
		if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
			event.preventDefault();
			field.form?.requestSubmit();
		}
		if (event.key === 'Escape' && menuOpen) {
			event.preventDefault();
			menuOpen = false;
		}
	}
</script>

<div class="composer-wrap">
	{#if deep || selectedProfile}
		<div class="active-chips">
			{#if deep}
				<button type="button" class="pill-chip" onclick={() => (deep = false)}>
					Deep search ×
				</button>
			{/if}
			{#if selectedProfile}
				<button type="button" class="pill-chip" onclick={() => (selectedProfile = '')}>
					{selectedProfile} ×
				</button>
			{/if}
		</div>
	{/if}

	<form class="pill" onsubmit={submit}>
		<div class="plus-wrap">
			<button
				type="button"
				class="plus-btn"
				aria-label="Add source or search options"
				aria-expanded={menuOpen}
				aria-haspopup="menu"
				onclick={() => (menuOpen = !menuOpen)}
			>
				<svg viewBox="0 0 20 20" aria-hidden="true">
					<path d="M10 4v12M4 10h12" />
				</svg>
			</button>
			{#if menuOpen}
				<button type="button" class="menu-scrim" tabindex="-1" aria-label="Close options" onclick={() => (menuOpen = false)}></button>
				<div class="plus-menu" role="menu">
					{#if onadd}
						<button
							type="button"
							role="menuitem"
							onclick={() => {
								menuOpen = false;
								onadd?.();
							}}
						>
							Add a source
						</button>
					{/if}
					<label class="menu-check">
						<input class="check" type="checkbox" bind:checked={deep} />
						<span>Deep search</span>
					</label>
					{#if profiles.length > 0}
						<div class="menu-profile">
							<label for="composer-profile">Model profile</label>
							<select
								id="composer-profile"
								aria-label="Model profile"
								bind:value={selectedProfile}
								disabled={busy}
							>
								<option value="">Default model</option>
								{#each profiles as p (p.name)}
									<option value={p.name}>{p.name}</option>
								{/each}
							</select>
						</div>
					{/if}
				</div>
			{/if}
		</div>

		<label class="visually-hidden" for="question">Question</label>
		<textarea
			id="question"
			rows="1"
			placeholder={sourceCount === 1 ? 'Ask this source' : `Ask the ${sourceCount} sources`}
			bind:value={question}
			bind:this={field}
			oninput={grow}
			onkeydown={keydown}
		></textarea>

		{#if busy}
			<button type="button" class="send-btn stop" aria-label="Stop" onclick={onstop}>
				<svg viewBox="0 0 16 16" aria-hidden="true">
					<rect x="4" y="4" width="8" height="8" rx="1.5" />
				</svg>
			</button>
		{:else}
			<button
				type="submit"
				class="send-btn"
				aria-label="Ask"
				disabled={!question.trim()}
			>
				<svg viewBox="0 0 20 20" aria-hidden="true">
					<path d="M10 15V5M5.5 9.5L10 5l4.5 4.5" />
				</svg>
			</button>
		{/if}
	</form>
</div>

<style>
	.composer-wrap {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
	}
	.active-chips {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		padding-inline: 0.5rem;
	}
	.pill-chip {
		padding: 0.22rem 0.65rem;
		border: 1px solid var(--line-strong);
		border-radius: 999px;
		background: var(--sunken);
		color: var(--ink);
		font-size: 0.78rem;
		font-weight: 500;
		cursor: pointer;
	}
	.pill-chip:hover {
		background: var(--hover);
	}
	.pill {
		display: flex;
		align-items: flex-end;
		gap: 0.4rem;
		padding: 0.45rem 0.45rem 0.45rem 0.5rem;
		border: 1px solid var(--line-strong);
		border-radius: 1.5rem;
		background: var(--raised);
		box-shadow: var(--shadow-2);
		transition:
			border-color var(--dur) var(--ease),
			box-shadow var(--dur) var(--ease);
	}
	.pill:focus-within {
		border-color: var(--edge);
	}
	.plus-wrap {
		position: relative;
		flex: none;
	}
	.plus-btn {
		display: grid;
		place-items: center;
		width: 2.25rem;
		height: 2.25rem;
		border: 0;
		border-radius: 999px;
		background: transparent;
		color: var(--ink-2);
		cursor: pointer;
		transition:
			background-color var(--dur) var(--ease),
			color var(--dur) var(--ease);
	}
	.plus-btn:hover {
		background: var(--hover);
		color: var(--ink);
	}
	.plus-btn svg {
		width: 1.15rem;
		height: 1.15rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linecap: round;
	}
	.menu-scrim {
		position: fixed;
		inset: 0;
		z-index: 29;
		border: 0;
		background: transparent;
	}
	.plus-menu {
		position: absolute;
		bottom: calc(100% + 0.55rem);
		left: 0;
		z-index: 30;
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
		min-width: 13.5rem;
		padding: 0.4rem;
		border: 1px solid var(--line-strong);
		border-radius: var(--r-md);
		background: var(--raised);
		box-shadow: var(--shadow-2);
	}
	.plus-menu > button {
		display: flex;
		align-items: center;
		min-height: 2.4rem;
		padding: 0.45rem 0.7rem;
		border: 0;
		border-radius: var(--r-sm);
		background: none;
		color: var(--ink);
		font-size: var(--t-xs);
		font-weight: 500;
		text-align: left;
		cursor: pointer;
	}
	.plus-menu > button:hover {
		background: var(--hover);
	}
	.menu-check {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		min-height: 2.4rem;
		padding: 0.45rem 0.7rem;
		border-radius: var(--r-sm);
		font-size: var(--t-xs);
		cursor: pointer;
	}
	.menu-check:hover {
		background: var(--hover);
	}
	.menu-profile {
		display: flex;
		flex-direction: column;
		gap: 0.3rem;
		padding: 0.45rem 0.7rem 0.35rem;
		border-top: 1px solid var(--line);
		margin-top: 0.2rem;
	}
	.menu-profile label {
		font-size: 0.75rem;
		color: var(--ink-2);
	}
	.menu-profile select {
		width: 100%;
		height: var(--control-h-sm);
		padding: 0 0.5rem;
		border: 1px solid var(--field-border);
		border-radius: var(--r-sm);
		background: var(--sunken);
		color: var(--ink);
		font-size: 0.9rem;
	}
	textarea {
		flex: 1;
		min-width: 0;
		max-height: 11rem;
		padding: 0.48rem 0.25rem;
		border: 0;
		outline: 0;
		background: transparent;
		color: var(--ink);
		font-size: 1rem;
		line-height: 1.45;
		resize: none;
	}
	textarea::placeholder {
		color: var(--ink-2);
	}
	.send-btn {
		display: grid;
		place-items: center;
		flex: none;
		width: 2.25rem;
		height: 2.25rem;
		border: 0;
		border-radius: 999px;
		background: var(--accent-solid);
		color: var(--on-accent);
		cursor: pointer;
		transition:
			opacity var(--dur) var(--ease),
			transform 90ms var(--ease);
	}
	.send-btn:hover:not(:disabled) {
		opacity: 0.88;
	}
	.send-btn:active:not(:disabled) {
		transform: scale(0.95);
	}
	.send-btn:disabled {
		background: var(--line);
		color: var(--ink-2);
		cursor: default;
	}
	.send-btn svg {
		width: 1.1rem;
		height: 1.1rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.send-btn.stop svg {
		fill: currentColor;
		stroke: none;
	}
	@media (pointer: coarse) {
		.plus-btn,
		.send-btn {
			width: 2.45rem;
			height: 2.45rem;
		}
		.menu-profile select {
			height: var(--control-h);
			font-size: 1rem;
		}
	}
</style>
