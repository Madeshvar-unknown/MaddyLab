<script lang="ts">
	import type { ModelProfile } from '#lib/api.ts';

	let {
		sourceCount,
		busy = false,
		profiles = [],
		selectedProfile = $bindable(''),
		onask,
		onstop
	}: {
		sourceCount: number;
		busy?: boolean;
		profiles?: ModelProfile[];
		/** Name of a saved profile selected for this question, or '' for notebook/Settings default. */
		selectedProfile?: string;
		onask: (question: string, deep: boolean) => void;
		onstop: () => void;
	} = $props();

	let question = $state('');
	let deep = $state(false);
	let field: HTMLTextAreaElement;

	export function focus() {
		field.focus();
	}

	/** Puts a question back after its answer failed, unless a new one is already typed. */
	export function restore(text: string) {
		if (question.trim()) return;
		question = text;
		requestAnimationFrame(grow);
	}

	/** Clears a restored question once it's asked again some other way. */
	export function forget(text: string) {
		if (question.trim() !== text) return;
		question = '';
		requestAnimationFrame(grow);
	}

	function grow() {
		field.style.height = 'auto';
		field.style.height = `${field.scrollHeight}px`;
	}

	function submit(event: SubmitEvent) {
		event.preventDefault();
		const q = question.trim();
		if (!q || busy) return;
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
	}
</script>

<form class="composer" onsubmit={submit}>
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
	<div class="controls">
		{#if profiles.length > 0}
			<select class="profile-select" aria-label="Model profile" bind:value={selectedProfile} disabled={busy}>
				<option value="">Default model</option>
				{#each profiles as p (p.name)}
					<option value={p.name}>{p.name}</option>
				{/each}
			</select>
		{/if}
		<label class="deep">
			<input class="check" type="checkbox" bind:checked={deep} aria-describedby="deep-hint" />
			Deep search
		</label>
		{#if busy}
			<button type="button" class="btn btn-quiet" onclick={onstop}>Stop</button>
		{:else}
			<button type="submit" class="btn btn-primary" disabled={!question.trim()}>Ask</button>
		{/if}
	</div>
</form>
<p id="deep-hint" class={deep ? 'hint' : 'visually-hidden'}>
	Deep search reads every source's outline first, then whole sections that fit. Slower, finds more.
</p>

<style>
	.composer {
		display: flex;
		gap: 0.65rem;
		align-items: flex-end;
		padding: 0.55rem 0.55rem 0.55rem 1rem;
		border: 1px solid var(--field-border);
		border-radius: var(--r-md);
		background: var(--raised);
		box-shadow: var(--shadow-1);
		transition:
			border-color var(--dur) var(--ease),
			box-shadow var(--dur) var(--ease);
	}
	.composer:hover:not(:focus-within) {
		border-color: var(--field-border-hover);
	}
	.composer:focus-within {
		border-color: var(--rubric);
		box-shadow: var(--ring);
	}
	textarea {
		flex: 1;
		min-width: 0;
		max-height: 12rem;
		padding: 0.45rem 0;
		border: 0;
		outline: 0;
		background: transparent;
		font-size: var(--t-m);
		line-height: 1.45;
		resize: none;
	}
	textarea::placeholder {
		color: var(--ink-2);
		font-style: italic;
	}
	.controls {
		display: flex;
		gap: 0.65rem;
		align-items: center;
		min-width: 0;
	}
	.controls button {
		flex: none;
		min-width: 4.5rem;
	}
	.profile-select {
		max-width: 9.5rem;
		min-width: 0;
		height: var(--control-h-sm);
		padding: 0 0.45rem;
		border: 1px solid var(--field-border);
		border-radius: var(--r-sm);
		background: var(--sunken);
		color: var(--ink-2);
		font-size: var(--t-xs);
		font-style: italic;
		cursor: pointer;
		transition:
			border-color var(--dur) var(--ease),
			color var(--dur) var(--ease);
	}
	.profile-select:hover {
		border-color: var(--field-border-hover);
	}
	.profile-select:focus {
		outline: none;
		border-color: var(--rubric);
		box-shadow: var(--ring);
		color: var(--ink);
	}
	.deep {
		display: flex;
		gap: 0.45rem;
		align-items: center;
		padding: 0.5rem 0.15rem;
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
		white-space: nowrap;
		cursor: pointer;
		transition: color var(--dur) var(--ease);
	}
	.deep:hover {
		color: var(--ink);
	}
	.deep:has(:checked) {
		color: var(--ink);
	}
	.hint {
		margin: 0.5rem 0 0;
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}

	/* Phones: the question gets the full width; options wrap cleanly inside
	   the frame so Ask never overflows, and selects stay 16px to avoid iOS zoom. */
	@media (max-width: 719px) {
		.composer {
			flex-wrap: wrap;
			padding: 0.5rem 0.55rem 0.55rem 0.85rem;
		}
		textarea {
			flex-basis: 100%;
		}
		.controls {
			flex: 1 1 100%;
			flex-wrap: wrap;
			gap: 0.45rem 0.65rem;
		}
		.profile-select {
			flex: 1 1 8rem;
			max-width: 100%;
			height: var(--control-h);
			font-size: var(--t-s);
		}
		.controls button {
			margin-left: auto;
		}
	}
	@media (pointer: coarse) {
		.profile-select {
			height: var(--control-h);
			font-size: var(--t-s);
		}
		.deep {
			min-height: 2.5rem;
			padding: 0.45rem 0.15rem;
		}
	}
</style>
