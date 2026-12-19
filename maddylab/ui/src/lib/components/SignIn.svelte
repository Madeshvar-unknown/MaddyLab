<script lang="ts">
	import { onMount } from 'svelte';
	import { ApiError, api, describe } from '#lib/api.ts';

	let password = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);
	let input: HTMLInputElement;

	onMount(() => input.focus());

	async function signIn(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			await api.signIn(password);
			location.reload();
		} catch (e) {
			// describe() reads any 401 as a missing token link.
			error = e instanceof ApiError ? e.message : describe(e);
			busy = false;
		}
	}
</script>

<svelte:head><title>Sign in · MaddyLab</title></svelte:head>

<div class="page">
	<h1><span class="m">M</span>addyLab</h1>
	<form onsubmit={signIn}>
		<label for="password">Password</label>
		<div class="inline">
			<input
				id="password"
				type="password"
				autocomplete="current-password"
				aria-describedby="password-hint"
				bind:this={input}
				bind:value={password}
				required
			/>
			<button class="btn btn-primary" disabled={busy || !password}>Sign in</button>
		</div>
		<p class="hint" id="password-hint">
			The password is the <code>MADDYLAB_TOKEN</code> this server was started with. This browser stays signed in for
			30 days.
		</p>
		{#if error}<p class="problem" role="alert">{error}</p>{/if}
	</form>
</div>

<style>
	.page {
		width: min(100% - 2.5rem, 30rem);
		margin: 0 auto;
		padding: 18vh 0 6rem;
	}
	h1 {
		margin: 0 0 2rem;
		font-size: var(--t-display);
		font-weight: 500;
		font-variation-settings: 'opsz' 72;
		line-height: 1.08;
		letter-spacing: -0.02em;
	}
	.m {
		color: var(--rubric);
	}
	label {
		display: block;
		margin-bottom: 0.4rem;
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
	.inline {
		display: flex;
		gap: 0.5rem;
		align-items: center;
	}
	input {
		flex: 1;
		min-width: 0;
		height: var(--control-h);
		padding: 0 0.75rem;
		border: 1px solid var(--edge);
		border-radius: var(--r-sm);
		background: var(--raised);
		transition:
			border-color var(--dur) var(--ease),
			box-shadow var(--dur) var(--ease);
	}
	input:focus {
		outline: none;
		border-color: var(--rubric);
		box-shadow: 0 0 0 3px color-mix(in srgb, var(--rubric) 16%, transparent);
	}
	.hint {
		margin: 0.75rem 0 0;
		font-size: var(--t-xs);
		font-style: italic;
		line-height: 1.5;
		color: var(--ink-2);
	}
	.hint code {
		font-family: var(--mono);
		font-size: 0.9em;
	}
	.problem {
		margin: 0.75rem 0 0;
		color: var(--danger);
	}
</style>
