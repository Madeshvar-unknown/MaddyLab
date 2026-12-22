<script lang="ts">
	import type { Snippet } from 'svelte';
	import { closeOnBack, popLayer, pushLayer } from '#lib/layers.svelte.ts';

	let {
		title,
		onclose,
		children
	}: {
		title: string;
		onclose?: () => void;
		children: Snippet;
	} = $props();

	let dialog: HTMLDialogElement;
	const id = `dialog-${Math.random().toString(36).slice(2)}`;

	export function show() {
		dialog.showModal();
		pushLayer('dialog');
	}

	closeOnBack('dialog', () => dialog?.open, () => dialog.close());

	export function close() {
		dialog.close();
	}
</script>

<dialog
	bind:this={dialog}
	aria-labelledby={id}
	onclose={() => {
		popLayer('dialog');
		onclose?.();
	}}
>
	<header>
		<h2 {id}>{title}</h2>
		<button class="close" onclick={() => dialog.close()} aria-label="Close">
			<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>
		</button>
	</header>
	<div class="content">{@render children()}</div>
</dialog>

<style>
	dialog {
		width: min(100% - 2rem, 34rem);
		padding: 0;
		border: 1px solid var(--line);
		border-radius: var(--r-lg);
		background: var(--raised);
		color: var(--ink);
		box-shadow: var(--shadow-2);
		/* Closed state; [open] below overrides it. The same 180ms on display
		   keeps the element rendered for the whole exit. */
		opacity: 0;
		transform: translateY(0.5rem) scale(0.97);
		transition:
			opacity 180ms var(--ease-out),
			transform 180ms var(--ease-out),
			overlay 180ms var(--ease-out) allow-discrete,
			display 180ms var(--ease-out) allow-discrete;
	}
	dialog[open] {
		opacity: 1;
		transform: none;
	}
	@starting-style {
		dialog[open] {
			opacity: 0;
			transform: translateY(0.5rem) scale(0.97);
		}
	}
	dialog::backdrop {
		background: var(--scrim);
		backdrop-filter: blur(2px);
		opacity: 0;
		transition: opacity 180ms var(--ease-out);
	}
	dialog[open]::backdrop {
		opacity: 1;
	}
	@starting-style {
		dialog[open]::backdrop {
			opacity: 0;
		}
	}
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 1.35rem 1.1rem 0.9rem 1.6rem;
		border-bottom: 1px solid var(--line);
	}
	h2 {
		margin: 0;
		font-size: var(--t-xl);
		font-style: italic;
		font-weight: 400;
		font-variation-settings: 'opsz' 48;
		line-height: 1.2;
		letter-spacing: -0.01em;
	}
	.close {
		display: grid;
		place-items: center;
		width: 2.25rem;
		height: 2.25rem;
		border: 0;
		border-radius: var(--r-sm);
		background: transparent;
		color: var(--ink-2);
		cursor: pointer;
		transition:
			background-color var(--dur) var(--ease),
			color var(--dur) var(--ease);
	}
	.close:hover {
		background: var(--hover);
		color: var(--ink);
	}
	.close svg {
		width: 1rem;
		height: 1rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.75;
		stroke-linecap: round;
	}
	.content {
		display: flex;
		flex-direction: column;
		gap: 1.4rem;
		padding: 1.25rem 1.6rem 1.6rem;
	}
	/* Fields of the forms dialogs hold. */
	.content :global(.field) {
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
	}
	.content :global(.field > label),
	.content :global(.hint) {
		margin: 0;
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
	.content :global(input:not([type='radio'])),
	.content :global(textarea) {
		min-width: 0;
		min-height: var(--control-h);
		padding: 0.5rem 0.7rem;
		border: 1px solid var(--field-border);
		border-radius: var(--r-sm);
		background: var(--sunken);
		font-size: var(--t-s);
		transition:
			border-color var(--dur) var(--ease),
			box-shadow var(--dur) var(--ease);
	}
	.content :global(input:not([type='radio']):hover),
	.content :global(textarea:hover) {
		border-color: var(--field-border-hover);
	}
	.content :global(input:not([type='radio']):focus),
	.content :global(textarea:focus) {
		outline: none;
		border-color: var(--rubric);
		box-shadow: var(--ring);
	}
	.content :global(textarea) {
		resize: vertical;
	}
	.content :global(.submit) {
		align-self: flex-start;
		min-height: var(--control-h);
		padding: 0 1.1rem;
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
	.content :global(.submit:hover:not(:disabled)) {
		border-color: color-mix(in srgb, var(--accent-solid) 88%, var(--ink));
		background: color-mix(in srgb, var(--accent-solid) 88%, var(--ink));
	}
	.content :global(.submit:active:not(:disabled)) {
		transform: translateY(1px);
	}
	.content :global(.submit:disabled) {
		border-color: var(--line);
		background: transparent;
		color: var(--ink-2);
		box-shadow: none;
		cursor: default;
	}
	.content :global(.problem) {
		margin: 0;
		font-size: var(--t-xs);
		color: var(--danger);
	}

	/* Phones: a bottom sheet, like the passage sheet. */
	@media (max-width: 719px) {
		dialog {
			width: 100%;
			max-width: none;
			max-height: 90dvh;
			margin: auto 0 0;
			border-radius: var(--r-lg) var(--r-lg) 0 0;
			padding-bottom: env(safe-area-inset-bottom);
		}
		/* On phones the panel rises from the bottom edge, with no scale. */
		@starting-style {
			dialog[open] {
				transform: translateY(1.5rem);
			}
		}
		dialog:not([open]) {
			transform: translateY(1.5rem);
		}
		header {
			padding: 1.15rem 0.9rem 0.85rem 1.25rem;
		}
		.content {
			padding: 1rem 1.25rem 1.25rem;
		}
	}
</style>
