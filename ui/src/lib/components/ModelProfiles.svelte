<script lang="ts">
	import { api, describe, type ModelProfile, type Settings, type Thinking } from '#lib/api.ts';

	let {
		settings,
		model,
		thinking,
		onsaved,
		onuse
	}: {
		settings: Settings;
		/** The model and thinking level in the form above, which a new profile saves. */
		model: string;
		thinking: Thinking;
		onsaved: (settings: Settings) => void;
		onuse: (profile: ModelProfile) => void;
	} = $props();

	let name = $state('');
	let error = $state<string | null>(null);

	async function add(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		const cleanName = name.trim();
		if (!cleanName) return;
		// A profile saved under a name already in use takes that profile's place.
		const next: ModelProfile[] = [
			...settings.profiles.filter((p) => p.name.toLowerCase() !== cleanName.toLowerCase()),
			{ name: cleanName, model: model.trim() || settings.default_model, thinking }
		];
		try {
			onsaved(await api.saveSettings({ profiles: next }));
			name = '';
		} catch (e) {
			error = describe(e);
		}
	}

	async function remove(profile: string) {
		error = null;
		try {
			onsaved(await api.saveSettings({ profiles: settings.profiles.filter((p) => p.name !== profile) }));
		} catch (e) {
			error = describe(e);
		}
	}
</script>

<div class="profiles">
	<h3>Saved profiles</h3>
	<p class="hint">Save model &amp; thinking presets to switch in one click here or inside any notebook.</p>
	{#if settings.profiles.length > 0}
		<ul class="providers">
			{#each settings.profiles as profile (profile.name)}
				<li>
					<div class="row">
						<span class="name">{profile.name}</span>
						<span class="status">
							<code>{profile.model}</code>{#if profile.thinking !== 'default'}, thinking: {profile.thinking}{/if}
						</span>
						<span class="row-actions">
							<button type="button" class="action" onclick={() => onuse(profile)}>Use</button>
							<button type="button" class="action quiet" onclick={() => remove(profile.name)}>Remove</button>
						</span>
					</div>
				</li>
			{/each}
		</ul>
	{/if}
	<form class="inline profile-add" onsubmit={add}>
		<label class="visually-hidden" for="profile-name">Profile name</label>
		<input
			id="profile-name"
			bind:value={name}
			placeholder="Save current model + thinking as… (e.g. Fast, Deep reasoning)"
		/>
		<button class="primary" disabled={!name.trim()}>Save profile</button>
	</form>
	{#if error}<p class="problem" role="alert">{error}</p>{/if}
</div>

<style>
	.inline {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
	}
	input {
		flex: 1;
		min-width: 12rem;
		height: var(--control-h);
		padding: 0 0.75rem;
		border: 1px solid var(--edge);
		border-radius: var(--r-sm);
		background: var(--sunken);
		transition:
			border-color var(--dur) var(--ease),
			box-shadow var(--dur) var(--ease);
	}
	input:focus {
		outline: none;
		border-color: var(--rubric);
		box-shadow: 0 0 0 3px color-mix(in srgb, var(--rubric) 16%, transparent);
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
	.hint + form {
		margin-top: 1rem;
	}
	code {
		font-family: var(--mono);
		font-size: 0.9em;
	}
	.problem {
		margin: 0.6rem 0 0;
		color: var(--danger);
	}
	.providers {
		display: grid;
		gap: 0.4rem;
		margin: 1.25rem 0 0;
		padding: 0;
		list-style: none;
	}
	.providers li {
		padding: 0.65rem 0.85rem;
		border: 1px solid var(--line);
		border-radius: var(--r-sm);
		background: var(--sunken);
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem 1rem;
		align-items: center;
	}
	.name {
		font-weight: 600;
	}
	.status {
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
	.row-actions {
		display: flex;
		gap: 1.25rem;
		align-items: center;
		margin-left: auto;
	}
	.action {
		padding: 0;
		border: 0;
		background: none;
		color: var(--rubric);
		font-size: var(--t-xs);
		font-weight: 600;
		cursor: pointer;
		transition: color var(--dur) var(--ease);
	}
	.action:hover {
		text-decoration: underline;
		text-underline-offset: 0.2em;
	}
	.action.quiet {
		color: var(--ink-2);
		font-weight: 400;
	}
	.action.quiet:hover {
		color: var(--ink);
	}
	h3 {
		margin: 0;
		font-size: var(--t-m);
		font-style: italic;
		font-weight: 400;
	}
	.profile-add {
		margin-top: 0.85rem;
	}
	@media (max-width: 40rem) {
		.row-actions {
			margin-left: 0;
		}
	}
	@media (pointer: coarse) {
		.action {
			min-height: 2.25rem;
			padding: 0.45rem 0.25rem;
		}
	}
</style>
