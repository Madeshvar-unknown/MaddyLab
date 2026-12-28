<script lang="ts">
	import type { Block, Inline } from '#lib/markdown.ts';

	let { blocks }: { blocks: Block[] } = $props();
</script>

<!-- Inline branches stay on one line so the template adds no stray spaces.
     A citation marker adds no text: sources follow the answer (CitedText). -->
{#snippet inlines(nodes: Inline[])}{#each nodes as node, i (i)}{#if node.kind === 'text'}{node.text}{:else if node.kind === 'strong'}<strong>{@render inlines(node.children)}</strong>{:else if node.kind === 'em'}<em>{@render inlines(node.children)}</em>{:else if node.kind === 'code'}<code>{node.text}</code>{:else if node.kind === 'link'}<a href={node.href} target="_blank" rel="noopener noreferrer">{@render inlines(node.children)}</a>{:else if node.kind === 'glue'}{@render inlines(node.children)}{/if}{/each}{/snippet}

{#each blocks as block, i (i)}
	{#if block.kind === 'p'}
		<p>{@render inlines(block.children)}</p>
	{:else if block.kind === 'h'}
		<h3>{@render inlines(block.children)}</h3>
	{:else if block.kind === 'ul'}
		<ul>
			{#each block.items as item, j (j)}<li>{@render inlines(item)}</li>{/each}
		</ul>
	{:else if block.kind === 'ol'}
		<ol>
			{#each block.items as item, j (j)}<li>{@render inlines(item)}</li>{/each}
		</ol>
	{:else if block.kind === 'quote'}
		<blockquote>{@render inlines(block.children)}</blockquote>
	{:else if block.kind === 'table'}
		<div class="table-wrap">
			<table>
				<thead>
					<tr>{#each block.rows[0] as cell, j (j)}<th>{@render inlines(cell)}</th>{/each}</tr>
				</thead>
				<tbody>
					{#each block.rows.slice(1) as row, r (r)}
						<tr>{#each row as cell, j (j)}<td>{@render inlines(cell)}</td>{/each}</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{:else if block.kind === 'pre'}
		<pre><code>{block.text}</code></pre>
	{/if}
{/each}

<style>
	p,
	ul,
	ol,
	blockquote,
	pre {
		margin: 0 0 1em;
	}
	h3 {
		margin: 1.8em 0 0.55em;
		font-size: var(--t-l);
		font-style: italic;
		font-weight: 600;
		line-height: 1.35;
	}
	h3:first-child {
		margin-top: 0;
	}
	ul,
	ol {
		padding-left: 1.4em;
		line-height: 1.6;
	}
	li {
		margin-bottom: 0.4em;
		line-height: 1.55;
	}
	li:last-child {
		margin-bottom: 0;
	}
	blockquote {
		padding-left: 1em;
		border-left: 1px solid var(--rubric);
		color: var(--ink-2);
	}
	code {
		padding: 0.05em 0.3em;
		border-radius: 3px;
		background: var(--sunken);
		font-family: var(--mono);
		font-size: 0.85em;
	}
	pre {
		padding: 0.75rem 1rem;
		overflow-x: auto;
		border-radius: var(--r-sm);
		background: var(--sunken);
	}
	.table-wrap {
		width: 100%;
		max-width: 100%;
		margin: 1rem 0;
		overflow-x: auto;
		-webkit-overflow-scrolling: touch;
	}
	table {
		display: table;
		width: 100%;
		max-width: 100%;
		table-layout: fixed;
		border-collapse: collapse;
		font-size: var(--t-s);
		line-height: 1.45;
	}
	tr {
		border-bottom: 1px solid var(--line);
	}
	th,
	td {
		padding: 0.65rem 0.75rem;
		border: 1px solid var(--line);
		text-align: left;
		vertical-align: top;
		white-space: normal;
		word-wrap: break-word;
		overflow-wrap: anywhere;
	}
	th {
		background: var(--sunken);
		font-weight: 600;
	}
	pre code {
		padding: 0;
		background: none;
	}
	/* Phones: scroll wider tables horizontally instead of crushing words mid-syllable. */
	@media (max-width: 640px) {
		table {
			width: max-content;
			min-width: 100%;
			max-width: none;
			table-layout: auto;
		}
		th,
		td {
			min-width: 7rem;
			max-width: 16rem;
			padding: 0.55rem 0.65rem;
			overflow-wrap: break-word;
		}
	}
</style>
