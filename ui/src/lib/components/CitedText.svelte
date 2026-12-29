<script lang="ts">
	import type { Citation, Piece, Source } from '#lib/api.ts';
	import { clip } from '#lib/format.ts';
	import { joinPieces, parse } from '#lib/markdown.ts';
	import Rich from './Rich.svelte';

	let {
		pieces,
		citations,
		sources,
		active,
		apparatus = true,
		onopen
	}: {
		pieces: Piece[];
		citations: Citation[];
		sources: Map<string, Source>;
		active: Citation[] | null;
		/** List the quotes after the text, where they can be opened. */
		apparatus?: boolean;
		onopen: (citations: Citation[], el: HTMLElement) => void;
	} = $props();

	// Citations become private-use placeholders before parse() sees the text,
	// so a quote's "|" cannot be mistaken for a table column separator.
	const joined = $derived(joinPieces(pieces, citations));
	const blocks = $derived(parse(joined.text));
	const groupCitations = (group: number) => joined.groups[group].map((i) => citations[i]);
	const groupPage = (group: Citation[]) => group.find((c) => c.page !== null)?.page;
</script>

<!-- The answer reads as plain study text: no superscript sigla and no quote
     callouts among the sentences. The passages follow it, folded away. -->
<div class="answer">
	<Rich {blocks} />
</div>
{#if apparatus && joined.groups.length}
	<!-- Folded away by default, so the answer reads as clean notes; the
	     summary sits at the answer's foot, beside its footer. -->
	<details class="sources">
		<summary>View sources ({joined.groups.length})</summary>
		<ol class="apparatus" aria-label="Quotes in this text">
			{#each joined.groups as _, group (group)}
				{@const cited = groupCitations(group)}
				{@const page = groupPage(cited)}
				{@const verified = cited.every((c) => c.verified)}
				{@const source = cited[0].source_id ? sources.get(cited[0].source_id) : undefined}
				{@const title = `${source?.title ?? 'a removed source'}${page ? `, page ${page}` : ''}`}
				<li>
					<button
						class="entry"
						class:unverified={!verified}
						class:active={active !== null && active[0] === cited[0]}
						{title}
						onclick={(e) => onopen(cited, e.currentTarget)}
					>
						<span class="siglum">{cited[0].letter}{#if !verified}†{/if}</span>
						{#if page}<span class="loc">p. {page}</span>{/if}
						“{clip(cited[0].quote, 120)}”
					</button>
				</li>
			{/each}
		</ol>
	</details>
{/if}

<style>
	.answer {
		font-size: var(--t-m);
		line-height: 1.65;
		color: var(--ink);
	}
	.answer:empty {
		display: none;
	}
	.sources {
		margin: 0.9rem 0 0;
		padding: 0.55rem 0 0;
		border-top: 1px solid var(--line);
	}
	.sources summary {
		display: inline-flex;
		align-items: center;
		width: fit-content;
		color: var(--ink-2);
		font-size: 0.82rem;
		font-weight: 500;
		cursor: pointer;
		transition: color var(--dur) var(--ease);
	}
	.sources summary:hover {
		color: var(--ink);
	}
	/* Fold and unfold the quotes instead of snapping. Browsers without
	   ::details-content keep today's instant open. */
	@supports selector(::details-content) {
		.sources {
			interpolate-size: allow-keywords;
		}
		.sources::details-content {
			block-size: 0;
			overflow-y: clip;
			opacity: 0;
			transition:
				block-size 180ms var(--ease-out),
				opacity 180ms var(--ease-out),
				content-visibility 180ms var(--ease-out) allow-discrete;
		}
		.sources[open]::details-content {
			block-size: auto;
			opacity: 1;
		}
	}
	.apparatus {
		margin: 0.4rem 0 0;
		padding: 0;
		list-style: none;
	}
	.entry {
		display: block;
		width: 100%;
		padding: 0.3rem 0;
		border: 0;
		background: none;
		color: var(--ink);
		font-size: var(--t-s);
		line-height: 1.45;
		text-align: left;
		cursor: pointer;
	}
	.entry:hover,
	.entry.active {
		background: var(--highlight);
	}
	.siglum {
		margin-right: 0.3em;
		color: var(--rubric);
		font-style: italic;
		font-weight: 600;
	}
	.loc {
		margin-right: 0.3em;
		font-style: italic;
	}
	.unverified .siglum {
		color: var(--ink-2);
	}
	@media (pointer: coarse) {
		.sources summary {
			min-height: 2.25rem;
			padding-block: 0.45rem;
		}
		.entry {
			padding: 0.5rem 0;
		}
	}
</style>
