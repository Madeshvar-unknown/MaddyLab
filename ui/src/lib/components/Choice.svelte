<script lang="ts" generics="T extends string">
	let {
		legend,
		name,
		options,
		value = $bindable()
	}: {
		legend: string;
		name: string;
		options: { value: T; label: string }[];
		value: T;
	} = $props();
</script>

<fieldset>
	<legend>{legend}</legend>
	<span class="options">
		{#each options as option (option.value)}
			<label class:on={value === option.value}>
				<input class="visually-hidden" type="radio" {name} value={option.value} bind:group={value} />
				{option.label}
			</label>
		{/each}
	</span>
</fieldset>

<style>
	fieldset {
		margin: 0;
		padding: 0;
		border: 0;
	}
	legend {
		margin-bottom: 0.5rem;
		padding: 0;
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
	.options {
		display: inline-flex;
		flex-wrap: wrap;
		gap: 2px;
		padding: 3px;
		border: 1px solid var(--line);
		border-radius: var(--r-sm);
		background: var(--sunken);
	}
	label {
		padding: 0.38rem 0.75rem;
		border-radius: 4px;
		font-size: var(--t-xs);
		color: var(--ink-2);
		white-space: nowrap;
		user-select: none;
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
		font-weight: 600;
		box-shadow: var(--shadow-1);
	}
	label:has(:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	@media (max-width: 640px) {
		.options {
			display: flex;
			max-width: 100%;
			width: fit-content;
			flex-wrap: nowrap;
			overflow-x: auto;
			scrollbar-width: none;
		}
		.options::-webkit-scrollbar {
			display: none;
		}
		label {
			flex: none;
			padding: 0.42rem 0.5rem;
		}
	}
	@media (max-width: 420px) {
		label {
			padding-inline: 0.44rem;
			font-size: 0.8125rem;
		}
	}
	@media (pointer: coarse) {
		label {
			padding-block: 0.5rem;
		}
	}
</style>
