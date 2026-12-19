<script lang="ts">
	import { untrack } from 'svelte';
	import { api, describe, type OcrScript, type Settings } from '#lib/api.ts';

	let { settings, onsaved }: { settings: Settings; onsaved: (settings: Settings) => void } = $props();

	const SCRIPTS: { value: OcrScript; label: string }[] = [
		{ value: 'latin', label: 'Latin (English & European)' },
		{ value: 'cyrillic', label: 'Cyrillic (Russian, Ukrainian, Serbian, Bulgarian)' },
		{ value: 'multilingual', label: 'Chinese, Japanese & English (Multilingual)' },
		{ value: 'korean', label: 'Korean (Hangul & English)' },
		{ value: 'arabic', label: 'Arabic' },
		{ value: 'devanagari', label: 'Devanagari (Hindi, Marathi, Nepali)' },
		{ value: 'greek', label: 'Greek' },
		{ value: 'thai', label: 'Thai' },
		{ value: 'tamil', label: 'Tamil' },
		{ value: 'telugu', label: 'Telugu' }
	];

	// The choice starts from what is saved and is the user's from then on.
	let script = $state<OcrScript>(untrack(() => settings.ocr_script));
	let saved = $state(false);
	let error = $state<string | null>(null);

	async function save(event: SubmitEvent) {
		event.preventDefault();
		saved = false;
		error = null;
		try {
			const next = await api.saveSettings({ ocr_script: script });
			script = next.ocr_script;
			saved = true;
			onsaved(next);
		} catch (e) {
			error = describe(e);
		}
	}
</script>

<form class="model" onsubmit={save}>
	<label for="ocr-script">Script for scanned pages</label>
	<div class="inline">
		<select
			id="ocr-script"
			bind:value={script}
			onchange={() => (saved = false)}
		>
			{#each SCRIPTS as opt (opt.value)}
				<option value={opt.value}>{opt.label}</option>
			{/each}
		</select>
		<button class="primary" disabled={script === settings.ocr_script}>Save</button>
	</div>
	<p class="hint">
		Each script's recognizer downloads once (8 to 16 MB) when it first reads a scanned PDF. After switching scripts,
		open any scanned PDF and choose <strong>Re-read scan</strong>.
	</p>
	{#if saved}<p class="hint">Saved OCR script.</p>{/if}
	{#if error}<p class="problem" role="alert">{error}</p>{/if}
</form>

<style>
	label {
		display: block;
		margin-bottom: 0.4rem;
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
	.inline {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
	}
	.primary {
		min-height: var(--control-h);
		padding: 0 1rem;
		border: 1px solid var(--accent-solid);
		border-radius: var(--r-sm);
		background: var(--accent-solid);
		color: var(--on-accent);
		font-weight: 600;
		cursor: pointer;
		box-shadow: var(--shadow-1);
		transition:
			background-color var(--dur) var(--ease),
			border-color var(--dur) var(--ease),
			transform 90ms var(--ease);
	}
	.primary:hover:not(:disabled) {
		border-color: color-mix(in srgb, var(--accent-solid) 88%, var(--ink));
		background: color-mix(in srgb, var(--accent-solid) 88%, var(--ink));
	}
	.primary:active:not(:disabled) {
		transform: translateY(1px);
	}
	.primary:disabled {
		border-color: var(--line);
		background: transparent;
		color: var(--ink-2);
		box-shadow: none;
		cursor: default;
	}
	.hint {
		margin: 0.6rem 0 0;
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
	.problem {
		margin: 0.6rem 0 0;
		color: var(--danger);
	}
	select {
		flex: 1;
		min-width: 12rem;
		height: var(--control-h);
		padding: 0 0.75rem;
		border: 1px solid var(--edge);
		border-radius: var(--r-sm);
		background: var(--sunken);
		color: var(--ink);
		transition:
			border-color var(--dur) var(--ease),
			box-shadow var(--dur) var(--ease);
	}
	select:focus {
		outline: none;
		border-color: var(--rubric);
		box-shadow: 0 0 0 3px color-mix(in srgb, var(--rubric) 16%, transparent);
	}
</style>
