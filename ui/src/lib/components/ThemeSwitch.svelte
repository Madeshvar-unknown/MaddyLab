<script lang="ts">
	import { applyTheme, loadTheme, type ThemeChoice } from '#lib/theme.ts';

	const options: { value: ThemeChoice; label: string }[] = [
		{ value: 'system', label: 'Auto' },
		{ value: 'light', label: 'Light' },
		{ value: 'dark', label: 'Dark' }
	];
	let choice = $state(loadTheme());
</script>

<fieldset>
	<legend class="visually-hidden">Theme</legend>
	{#each options as option (option.value)}
		<label class:on={choice === option.value}>
			<input
				class="visually-hidden"
				type="radio"
				name="theme"
				value={option.value}
				bind:group={choice}
				onchange={() => applyTheme(option.value)}
			/>
			{option.label}
		</label>
	{/each}
</fieldset>

<style>
	fieldset {
		display: inline-flex;
		gap: 2px;
		margin: 0;
		padding: 3px;
		border: 1px solid var(--line);
		border-radius: var(--r-sm);
		background: var(--sunken);
	}
	label {
		padding: 0.22rem 0.55rem;
		border-radius: 4px;
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
		cursor: pointer;
		transition:
			background-color var(--dur) var(--ease),
			color var(--dur) var(--ease),
			box-shadow var(--dur) var(--ease);
	}
	label:hover {
		color: var(--ink);
	}
	label.on {
		background: var(--raised);
		color: var(--ink);
		box-shadow: var(--shadow-1);
	}
	label:has(:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	@media (pointer: coarse) {
		label {
			padding: 0.4rem 0.58rem;
		}
	}
</style>
