<script lang="ts">
	import { api, describe, type MailFormat } from '#lib/api.ts';
	import Choice from './Choice.svelte';
	import Dialog from './Dialog.svelte';

	let { slug }: { slug: string } = $props();

	let dialog: Dialog;
	let chatId = $state('');
	let chatTitle = $state('');
	let recipient = $state('');
	let format = $state<MailFormat>('markdown');
	let sending = $state(false);
	let error = $state<string | null>(null);
	let sent = $state(false);
	let recipientField = $state<HTMLInputElement>();

	/** Opens the dialog for one saved conversation, with a clean form. */
	export function show(id: string, title: string) {
		chatId = id;
		chatTitle = title;
		recipient = '';
		format = 'markdown';
		sending = false;
		error = null;
		sent = false;
		dialog.show();
		recipientField?.focus();
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const to = recipient.trim();
		if (!chatId || !to || sending) return;
		const chat = chatId;
		sending = true;
		error = null;
		sent = false;
		try {
			await api.emailChat(slug, chat, to, format);
			if (chatId !== chat) return;
			sent = true;
			recipient = '';
		} catch (e) {
			if (chatId === chat) error = describe(e);
		} finally {
			if (chatId === chat) sending = false;
		}
	}
</script>

<Dialog bind:this={dialog} title="Send by email">
	<form class="form" onsubmit={submit}>
		{#if chatTitle}
			<p class="hint">{chatTitle}</p>
		{/if}
		<div class="field">
			<label for="email-recipient">Recipient</label>
			<input
				id="email-recipient"
				bind:this={recipientField}
				bind:value={recipient}
				type="text"
				inputmode="email"
				autocomplete="email"
				placeholder="reader@example.org"
			/>
		</div>
		<p class="hint">Separate several addresses with commas; up to five.</p>
		<Choice
			legend="Format"
			name="email-format"
			options={[
				{ value: 'markdown', label: 'Markdown' },
				{ value: 'html', label: 'HTML' },
				{ value: 'plain', label: 'Plain text' }
			]}
			bind:value={format}
		/>
		{#if error}
			<p class="problem" role="alert">
				{error}
				{#if error.includes('Settings')}<a href="/settings">Open Settings</a>{/if}
			</p>
		{:else if sent}
			<p class="sent" role="status">Sent. It may take a moment to arrive.</p>
		{/if}
		<button class="submit" disabled={sending || !recipient.trim()}>
			{sending ? 'Sending…' : 'Send by email'}
		</button>
	</form>
</Dialog>

<style>
	.form {
		display: flex;
		flex-direction: column;
		gap: 1.25rem;
	}
	.submit:disabled {
		border-color: var(--line);
		background: transparent;
		color: var(--ink-2);
		cursor: default;
	}
	.sent {
		margin: 0;
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
</style>
