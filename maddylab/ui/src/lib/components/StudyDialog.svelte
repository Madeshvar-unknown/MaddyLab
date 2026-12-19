<script lang="ts">
	import type { Difficulty, StudyKind } from '#lib/api.ts';
	import Choice from './Choice.svelte';
	import Dialog from './Dialog.svelte';

	type Kind = Exclude<StudyKind, 'mindmap' | 'table' | 'infographic' | 'audio'>;

	let {
		oncreate
	}: {
		oncreate: (kind: Kind, count: number, difficulty: Difficulty, topic: string) => void;
	} = $props();

	let dialog: Dialog;
	let kind = $state<Kind>('flashcards');
	let size = $state<'fewer' | 'standard' | 'more'>('standard');
	let difficulty = $state<Difficulty>('medium');
	let topic = $state('');

	const COUNTS = {
		flashcards: { fewer: 10, standard: 20, more: 30 },
		quiz: { fewer: 5, standard: 10, more: 15 },
		slides: { fewer: 6, standard: 10, more: 15 }
	};
	const counts = $derived(COUNTS[kind]);
	const WORDS = {
		flashcards: { title: 'New flashcards', items: 'Cards', item: 'card', action: 'Write the flashcards' },
		quiz: { title: 'New quiz', items: 'Questions', item: 'question', action: 'Write the quiz' },
		slides: { title: 'New slides', items: 'Slides', item: 'slide', action: 'Make the slides' }
	};

	export function show(next: Kind) {
		kind = next;
		topic = '';
		dialog.show();
	}

	function submit(event: SubmitEvent) {
		event.preventDefault();
		oncreate(kind, counts[size], difficulty, topic.trim());
		dialog.close();
	}
</script>

<Dialog bind:this={dialog} title={WORDS[kind].title}>
	<form class="form" onsubmit={submit}>
		<div class="field">
			<label for="study-topic">Topic, if you want to focus on one</label>
			<input id="study-topic" bind:value={topic} placeholder="Leave empty to cover every source" />
		</div>
		<Choice
			legend={WORDS[kind].items}
			name="study-size"
			options={[
				{ value: 'fewer', label: `Fewer (${counts.fewer})` },
				{ value: 'standard', label: `Standard (${counts.standard})` },
				{ value: 'more', label: `More (${counts.more})` }
			]}
			bind:value={size}
		/>
		{#if kind === 'flashcards' || kind === 'quiz'}
			<Choice
				legend="Difficulty"
				name="study-difficulty"
				options={[
					{ value: 'easy', label: 'Easy' },
					{ value: 'medium', label: 'Medium' },
					{ value: 'hard', label: 'Hard' }
				]}
				bind:value={difficulty}
			/>
		{/if}
		<p class="hint">
			{#if kind === 'slides'}
				Titles, points, and speaker notes, from an opening slide to a summary.
			{:else}
				{difficulty === 'easy'
					? 'Key terms, people, places, and dates.'
					: difficulty === 'medium'
						? 'Facts plus how and why: causes, effects, connections.'
						: 'Reasoning: comparisons, consequences, applying ideas to new cases.'}
			{/if}
			Each {WORDS[kind].item} links to the passages it comes from.
		</p>
		<button class="submit">{WORDS[kind].action}</button>
	</form>
</Dialog>

<style>
	.form {
		display: flex;
		flex-direction: column;
		gap: 1.25rem;
	}
</style>
