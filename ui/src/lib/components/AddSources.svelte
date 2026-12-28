<script lang="ts">
	import { UPLOAD_MB, type Found, type GoogleDoc, type ImageHit, type Research } from '#lib/api.ts';
	import { droppedFiles } from '#lib/drop.ts';

	let {
		onfiles,
		onurl,
		ontext,
		onfind,
		ondocsearch,
		ondocadd,
		onimagesearch,
		onimageadd
	}: {
		onfiles: (files: File[]) => void;
		/** Resolve to an error message, or null once the source is added. */
		onurl: (url: string) => Promise<string | null>;
		ontext: (title: string, text: string) => Promise<string | null>;
		/** Searches the web for pages about a question; resolves to an error message on failure. */
		onfind: (question: string) => Promise<Research | string>;
		/** Finds Google Docs by name; resolves to an error message on failure. */
		ondocsearch: (query: string) => Promise<{ docs: GoogleDoc[] } | string>;
		/** Resolve to an error message, or null once the Doc is added. */
		ondocadd: (doc: { id?: string; url?: string; name: string }) => Promise<string | null>;
		/** Finds images; resolves to an error message on failure. */
		onimagesearch: (query: string, license?: string) => Promise<{ images: ImageHit[] } | string>;
		/** Adds one image; resolves to an error message on failure. */
		onimageadd: (image: ImageHit) => Promise<string | null>;
	} = $props();

	import { closeOnBack, popLayer, pushLayer } from '#lib/layers.svelte.ts';

	let dialog: HTMLDialogElement;
	let folderInput: HTMLInputElement;
	let url = $state('');
	let bulkUrls = $state('');
	let bulkProgress = $state<{ done: number; total: number } | null>(null);
	let bulkFailures = $state<string[]>([]);
	let title = $state('');
	let text = $state('');
	let over = $state(false);
	let busy = $state<'url' | 'text' | 'bulk' | null>(null);
	let urlError = $state<string | null>(null);
	let textError = $state<string | null>(null);

	// Google Docs: a debounced name search, and the Docs being added.
	let docQuery = $state('');
	let docSearching = $state(false);
	let docResults = $state<GoogleDoc[] | null>(null);
	let docSearchError = $state<string | null>(null);
	let docAdding = $state<string | null>(null);
	let docAdded = $state<string[]>([]);
	let docProblems = $state<Record<string, string>>({});
	let docUrl = $state('');
	let docUrlBusy = $state(false);
	let docUrlError = $state<string | null>(null);
	let docTimer: ReturnType<typeof setTimeout> | undefined;
	/** Orders searches, so an older answer doesn't replace a newer one. */
	let docSeq = 0;

	// Image search: debounce and ignore stale answers just like Drive search.
	let imageQuery = $state('');
	let imageLicense = $state('');
	let imageLicenseOptions = $state<string[]>([]);
	let imageSearching = $state(false);
	let imageResults = $state<ImageHit[] | null>(null);
	let imageSearchError = $state<string | null>(null);
	let imageChosen = $state(new Set<string>());
	let imageProgress = $state<{ done: number; total: number } | null>(null);
	let imageAdding = $state<string | null>(null);
	let imageProblems = $state<Record<string, string>>({});
	let imageTimer: ReturnType<typeof setTimeout> | undefined;
	let imageSeq = 0;
	const imageLicenses = $derived(imageLicenseOptions);

	/** How many times the dialog has been opened, which tells one showing of it from the next. */
	let showings = 0;

	export function show() {
		showings += 1;
		dialog.showModal();
		pushLayer('dialog');
	}

	closeOnBack('dialog', () => dialog?.open, () => dialog.close());

	let question = $state('');
	let finding = $state(false);
	let found = $state<Found[] | null>(null);
	let chosen = $state(new Set<string>());
	let findError = $state<string | null>(null);
	let progress = $state<{ done: number; total: number } | null>(null);
	let failures = $state<string[]>([]);

	function reset() {
		url = '';
		bulkUrls = '';
		bulkFailures = [];
		title = '';
		text = '';
		urlError = null;
		textError = null;
		found = null;
		findError = null;
		failures = [];
		clearTimeout(docTimer);
		docSeq += 1;
		docQuery = '';
		docSearching = false;
		docResults = null;
		docSearchError = null;
		docAdding = null;
		docAdded = [];
		docProblems = {};
		docUrl = '';
		docUrlError = null;
		clearTimeout(imageTimer);
		imageSeq += 1;
		imageQuery = '';
		imageLicense = '';
		imageLicenseOptions = [];
		imageSearching = false;
		imageResults = null;
		imageSearchError = null;
		imageChosen = new Set();
		imageProgress = null;
		imageAdding = null;
		imageProblems = {};
	}

	async function find(event: SubmitEvent) {
		event.preventDefault();
		finding = true;
		findError = null;
		found = null;
		failures = [];
		const result = await onfind(question.trim());
		finding = false;
		if (typeof result === 'string') {
			findError = result;
			return;
		}
		found = result.results;
		// The best few new pages start ticked; the reader adjusts from there.
		chosen = new Set(result.results.filter((r) => !r.already).slice(0, 4).map((r) => r.url));
	}

	function toggle(link: string) {
		const next = new Set(chosen);
		if (!next.delete(link)) next.add(link);
		chosen = next;
	}

	async function addChosen() {
		const links = [...chosen];
		failures = [];
		progress = { done: 0, total: links.length };
		for (const link of links) {
			const problem = await onurl(link);
			if (problem) failures.push(`${new URL(link).hostname}: ${problem}`);
			progress = { done: progress.done + 1, total: links.length };
		}
		progress = null;
		if (!failures.length) dialog.close();
	}

	const host = (link: string) => new URL(link).hostname.replace(/^www\./, '');

	function pick(files: FileList | File[] | null | undefined) {
		const list = files ? [...files].filter((f) => !f.name.startsWith('.')) : [];
		if (!list.length) return;
		onfiles(list);
		dialog.close();
	}

	async function addBulkUrls(event: SubmitEvent) {
		event.preventDefault();
		const links = [...new Set(bulkUrls.split(/\r?\n/).map((l) => l.trim()).filter(Boolean))];
		if (!links.length) return;
		busy = 'bulk';
		bulkFailures = [];
		const showing = showings;
		try {
			// The batch goes on if the dialog closes, so its place is counted here and not read back from the page.
			for (const [done, link] of links.entries()) {
				bulkProgress = { done, total: links.length };
				const problem = await onurl(link);
				if (problem) bulkFailures.push(`${link}: ${problem}`);
			}
		} finally {
			bulkProgress = null;
			busy = null;
		}
		// Opened again in the meantime, the dialog is in use for something else and stays.
		if (!bulkFailures.length && showing === showings) dialog.close();
	}

	// Links and pasted text stay in the dialog until they're added, so a
	// failure keeps what was typed next to the reason.
	async function addUrl(event: SubmitEvent) {
		event.preventDefault();
		busy = 'url';
		urlError = await onurl(url.trim());
		busy = null;
		if (!urlError) dialog.close();
	}

	async function addText(event: SubmitEvent) {
		event.preventDefault();
		busy = 'text';
		textError = await ontext(title.trim(), text);
		busy = null;
		if (!textError) dialog.close();
	}

	/** Waits for typing to settle, then searches Drive. */
	function searchDocsLater() {
		clearTimeout(docTimer);
		docSearchError = null;
		docAdded = [];
		docProblems = {};
		const query = docQuery.trim();
		if (!query) {
			docSeq += 1;
			docSearching = false;
			docResults = null;
			return;
		}
		docTimer = setTimeout(() => void searchDocs(query), 400);
	}

	async function searchDocs(query: string) {
		const seq = ++docSeq;
		docSearching = true;
		docSearchError = null;
		const result = await ondocsearch(query);
		if (seq !== docSeq) return;
		docSearching = false;
		if (typeof result === 'string') {
			docSearchError = result;
			docResults = null;
			return;
		}
		docResults = result.docs;
	}

	async function addDoc(doc: { id?: string; url?: string; name: string }, key: string) {
		docAdding = key;
		const rest = { ...docProblems };
		delete rest[key];
		docProblems = rest;
		const problem = await ondocadd(doc);
		docAdding = null;
		if (problem) docProblems = { ...docProblems, [key]: problem };
		else docAdded = [...docAdded, key];
	}

	async function addDocUrl(event: SubmitEvent) {
		event.preventDefault();
		docUrlBusy = true;
		docUrlError = await ondocadd({ url: docUrl.trim(), name: docUrl.trim() });
		docUrlBusy = false;
		if (!docUrlError) dialog.close();
	}

	function searchImagesLater() {
		clearTimeout(imageTimer);
		imageSearchError = null;
		imageProblems = {};
		imageChosen = new Set();
		const query = imageQuery.trim();
		if (!query) {
			imageSeq += 1;
			imageSearching = false;
			imageResults = null;
			return;
		}
		imageTimer = setTimeout(() => void searchImages(query), 500);
	}

	async function searchImages(query = imageQuery.trim()) {
		const seq = ++imageSeq;
		imageSearching = true;
		imageSearchError = null;
		let result: { images: ImageHit[] } | string;
		try {
			result = await onimagesearch(query, imageLicense || undefined);
		} catch (e) {
			result = e instanceof Error ? e.message : 'Image search failed.';
		}
		if (seq !== imageSeq) return;
		imageSearching = false;
		if (typeof result === 'string') {
			imageSearchError = result;
			imageResults = null;
			return;
		}
		imageResults = result.images;
		imageLicenseOptions = [...new Set([
			...imageLicenseOptions,
			...result.images.flatMap((image) => image.license ? [image.license] : [])
		])];
		imageChosen = new Set();
	}

	function toggleImage(url: string) {
		const next = new Set(imageChosen);
		if (!next.delete(url)) next.add(url);
		imageChosen = next;
	}

	async function addChosenImages() {
		const images = (imageResults ?? []).filter((image) => imageChosen.has(image.image_url));
		imageProblems = {};
		imageProgress = { done: 0, total: images.length };
		for (const image of images) {
			imageAdding = image.image_url;
			try {
				const problem = await onimageadd(image);
				if (problem) imageProblems = { ...imageProblems, [image.image_url]: problem };
			} catch (e) {
				imageProblems = {
					...imageProblems,
					[image.image_url]: e instanceof Error ? e.message : 'Image could not be added.'
				};
			}
			imageProgress = { done: (imageProgress?.done ?? 0) + 1, total: images.length };
			imageAdding = null;
		}
		imageProgress = null;
		if (!Object.keys(imageProblems).length) dialog.close();
	}

	const modified = (when: string | null) => {
		if (!when) return 'Google Doc';
		const date = new Date(when);
		return Number.isNaN(date.getTime()) ? 'Google Doc' : `Modified ${date.toLocaleDateString()}`;
	};
</script>

<dialog
	bind:this={dialog}
	aria-labelledby="add-title"
	onclose={() => {
		popLayer('dialog');
		reset();
	}}
>
	<header>
		<h2 id="add-title">Add sources</h2>
		<button class="close" disabled={imageProgress !== null} onclick={() => dialog.close()} aria-label="Close">
			<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>
		</button>
	</header>

	<label
		class="drop"
		class:over
		ondragover={(e) => {
			e.preventDefault();
			e.stopPropagation();
			over = true;
		}}
		ondragleave={() => (over = false)}
		ondrop={async (e) => {
			e.preventDefault();
			e.stopPropagation();
			over = false;
			pick(await droppedFiles(e.dataTransfer));
		}}
	>
		<input
			class="visually-hidden"
			type="file"
			multiple
			accept=".pdf,.docx,.epub,.md,.markdown,.txt,.zip,.mp3,.m4a,.aac,.wav,.ogg,.oga,.opus,.flac,.webm,.mp4,.m4v,.mov,.mkv"
			onchange={(e) => pick(e.currentTarget.files)}
		/>
		<span class="drop-main"><span class="link">Choose files</span> or drop files/folders here</span>
		<span class="hint">PDF, Word, EPUB, Markdown, plain text, or .zip archives, up to {UPLOAD_MB} MB each</span>
	</label>
	<p class="folder-row">
		<button type="button" class="folder-pick" onclick={() => folderInput.click()}>Or choose a folder</button>
	</p>

	<form class="field" onsubmit={addUrl}>
		<label for="add-url">Web page, PDF, or YouTube link</label>
		<div class="inline">
			<input
				id="add-url"
				type="url"
				placeholder="https:// (supports YouTube videos & playlists)"
				bind:value={url}
				required
				aria-invalid={urlError ? 'true' : undefined}
				aria-describedby={urlError ? 'add-url-error' : undefined}
			/>
			<button disabled={!url.trim() || busy !== null}>{busy === 'url' ? 'Adding…' : 'Add link'}</button>
		</div>
		{#if urlError}<p class="problem" id="add-url-error" role="alert">{urlError}</p>{/if}
	</form>

	<details>
		<summary>Add multiple links</summary>
		<form class="field" onsubmit={addBulkUrls}>
			<label for="bulk-urls">One web page, PDF, or YouTube link per line</label>
			<textarea id="bulk-urls" rows="4" bind:value={bulkUrls} placeholder="https://example.org/one&#10;https://example.org/two" required></textarea>
			{#each bulkFailures as problem (problem)}<p class="problem" role="alert">{problem}</p>{/each}
			<button disabled={!bulkUrls.trim() || busy !== null}>
				{bulkProgress ? `Adding ${bulkProgress.done + 1} of ${bulkProgress.total}…` : 'Add links'}
			</button>
		</form>
	</details>

	<details>
		<summary>Paste text</summary>
		<form class="field" onsubmit={addText}>
			<label for="add-title-field">Title</label>
			<input id="add-title-field" placeholder="Pasted text" bind:value={title} />
			<label for="add-text">Text</label>
			<textarea id="add-text" rows="6" bind:value={text} required></textarea>
			{#if textError}<p class="problem" role="alert">{textError}</p>{/if}
			<button disabled={!text.trim() || busy !== null}>{busy === 'text' ? 'Adding…' : 'Add text'}</button>
		</form>
	</details>

	<details>
		<summary>Find sources on the web</summary>
		<form class="field" onsubmit={find}>
			<label for="find-question">What do you want to read about?</label>
			<div class="inline">
				<input
					id="find-question"
					bind:value={question}
					placeholder="How did the Peace of Westphalia change diplomacy?"
					required
				/>
				<button disabled={!question.trim() || finding}>{finding ? 'Searching…' : 'Search'}</button>
			</div>
			{#if finding}<p class="hint" role="status">Writing searches and reading the results. This takes about half a minute.</p>{/if}
			{#if findError}<p class="problem" role="alert">{findError}</p>{/if}
		</form>
		{#if found}
			{#if found.length === 0}
				<p class="hint">Nothing found. Try wording the question differently.</p>
			{:else}
				<ul class="found">
					{#each found as page (page.url)}
						<li>
							<label class:already={page.already}>
								<input
									class="check"
									type="checkbox"
									checked={chosen.has(page.url)}
									disabled={page.already !== null || progress !== null}
									onchange={() => toggle(page.url)}
								/>
								<span class="found-text">
									<span class="found-title">{page.title}</span>
									<span class="hint">
										{host(page.url)}{#if page.already}, already source {page.already}{/if}
									</span>
									{#if page.snippet}<span class="snippet">{page.snippet}</span>{/if}
								</span>
							</label>
						</li>
					{/each}
				</ul>
				<div class="field found-actions">
					<button disabled={chosen.size === 0 || progress !== null} onclick={addChosen}>
						{progress
							? `Adding ${progress.done + 1} of ${progress.total}…`
							: chosen.size === 1
								? 'Add 1 source'
								: `Add ${chosen.size} sources`}
					</button>
					{#each failures as failure (failure)}<p class="problem" role="alert">{failure}</p>{/each}
				</div>
			{/if}
		{/if}
	</details>

	<details>
		<summary>Add from Google Docs</summary>
		<form
			class="field"
			onsubmit={(e) => {
				e.preventDefault();
				clearTimeout(docTimer);
				void searchDocs(docQuery.trim());
			}}
		>
			<label for="gdoc-search">Search your Docs</label>
			<div class="inline">
				<input
					id="gdoc-search"
					bind:value={docQuery}
					oninput={searchDocsLater}
					placeholder="Course notes"
					autocapitalize="none"
					autocorrect="off"
					spellcheck="false"
				/>
				<button disabled={!docQuery.trim() || docSearching}>
					{docSearching ? 'Searching…' : 'Search'}
				</button>
			</div>
			{#if docSearchError}<p class="problem" role="alert">{docSearchError}</p>{/if}
		</form>
		{#if docSearching}
			<p class="hint docs-hint" role="status">Searching your Google Docs…</p>
		{:else if docResults}
			{#if docResults.length === 0}
				<p class="hint docs-hint">No Docs found. Try another word from the title.</p>
			{:else}
				<ul class="docs">
					{#each docResults as doc (doc.id)}
						<li>
							<span class="doc-text">
								<span class="doc-title">{doc.name}</span>
								<span class="hint">
									{modified(doc.modified_time)}{#if doc.already}, already source {doc.already}{/if}
								</span>
							</span>
							{#if docAdded.includes(doc.id)}
								<span class="doc-status">Added</span>
							{:else if docAdding === doc.id}
								<span class="doc-status">Adding…</span>
							{:else}
								<button
									type="button"
									class="doc-add"
									disabled={docAdding !== null || doc.already !== null}
									onclick={() => addDoc({ id: doc.id, name: doc.name }, doc.id)}
								>
									{doc.already ? 'In notebook' : 'Add'}
								</button>
							{/if}
							{#if docProblems[doc.id]}<p class="problem docs-problem" role="alert">{docProblems[doc.id]}</p>{/if}
						</li>
					{/each}
				</ul>
			{/if}
		{/if}
		<form class="field" onsubmit={addDocUrl}>
			<label for="gdoc-url">Or paste a Google Docs link</label>
			<div class="inline">
				<input
					id="gdoc-url"
					type="url"
					bind:value={docUrl}
					placeholder="https://docs.google.com/document/d/…"
					required
					aria-invalid={docUrlError ? 'true' : undefined}
					aria-describedby={docUrlError ? 'gdoc-url-error' : undefined}
				/>
				<button disabled={!docUrl.trim() || docUrlBusy}>
					{docUrlBusy ? 'Adding…' : 'Add Doc'}
				</button>
			</div>
			{#if docUrlError}<p class="problem" id="gdoc-url-error" role="alert">{docUrlError}</p>{/if}
		</form>
	</details>

	<details>
		<summary>Images</summary>
		<form class="field" onsubmit={(e) => { e.preventDefault(); clearTimeout(imageTimer); void searchImages(); }}>
			<label for="image-search">Find images</label>
			<div class="inline">
				<input
					id="image-search"
					bind:value={imageQuery}
					oninput={searchImagesLater}
					placeholder="e.g. satin riflebird"
					autocapitalize="none"
				/>
				<button disabled={!imageQuery.trim() || imageSearching}>{imageSearching ? 'Searching…' : 'Search'}</button>
			</div>
			{#if imageLicenses.length}
				<label for="image-license">License</label>
				<select id="image-license" bind:value={imageLicense} onchange={() => imageQuery.trim() && void searchImages()}>
					<option value="">All licenses</option>
					{#each imageLicenses as license (license)}<option value={license}>{license}</option>{/each}
				</select>
			{/if}
			{#if imageSearching}<p class="hint" role="status">Searching images…</p>{/if}
			{#if imageSearchError}<p class="problem" role="alert">{imageSearchError}</p>{/if}
		</form>
		{#if imageResults}
			{#if imageResults.length === 0}
				<p class="hint image-empty">No images found. Try another search.</p>
			{:else}
				<ul class="image-grid" aria-label="Image search results">
					{#each imageResults as image (image.image_url)}
						<li class:already={image.already !== null}>
							<label class="image-choice">
								<input
									class="check"
									type="checkbox"
									aria-label={`Select ${image.title || 'image'}${image.already ? `, already source ${image.already}` : ''}`}
									checked={imageChosen.has(image.image_url)}
									disabled={image.already !== null || imageProgress !== null}
									onchange={() => toggleImage(image.image_url)}
								/>
								<span class="image-frame">
									<img src={image.thumbnail_url} alt="" loading="lazy" />
								</span>
								<span class="image-title">{image.title || 'Untitled image'}</span>
								<span class="hint">{image.source_domain}{#if image.already}, already source {image.already}{/if}</span>
								<span class="image-attribution">Source: {image.page_url}{#if image.license}<br />License: {image.license}{/if}</span>
							</label>
							{#if imageAdding === image.image_url}<p class="hint" role="status">Adding…</p>{/if}
							{#if imageProblems[image.image_url]}<p class="problem" role="alert">{imageProblems[image.image_url]}</p>{/if}
						</li>
					{/each}
				</ul>
				<div class="field image-actions">
					<button disabled={!imageChosen.size || imageProgress !== null} onclick={addChosenImages}>
						{imageProgress
							? `Adding ${Math.min(imageProgress.done + 1, imageProgress.total)} of ${imageProgress.total}…`
							: `Add ${imageChosen.size} ${imageChosen.size === 1 ? 'image' : 'images'}`}
					</button>
				</div>
			{/if}
		{/if}
	</details>
</dialog>

<!-- Kept outside <dialog> so the dialog holds a single file input. -->
<input
	class="visually-hidden"
	type="file"
	multiple
	webkitdirectory
	bind:this={folderInput}
	onchange={(e) => {
		pick(e.currentTarget.files);
		e.currentTarget.value = '';
	}}
/>

<style>
	dialog {
		width: min(100% - 2rem, 34rem);
		max-height: 90dvh;
		overflow-y: auto;
		padding: 0;
		border: 1px solid var(--line);
		border-radius: var(--r-lg);
		background: var(--raised);
		color: var(--ink);
		box-shadow: var(--shadow-2);
	}
	dialog::backdrop {
		background: var(--scrim);
		backdrop-filter: blur(2px);
	}
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 1.25rem 1rem 0.5rem 1.5rem;
	}
	h2 {
		margin: 0;
		font-size: var(--t-xl);
		font-style: italic;
		font-weight: 400;
		font-variation-settings: 'opsz' 48;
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
	.drop {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		align-items: center;
		margin: 0.75rem 1.5rem 0.45rem;
		padding: 1.75rem 1rem;
		border: 1px dashed var(--edge);
		border-radius: var(--r-md);
		text-align: center;
		cursor: pointer;
		transition:
			border-color var(--dur) var(--ease),
			background-color var(--dur) var(--ease);
	}
	.folder-row {
		margin: 0 1.5rem 1.15rem;
		text-align: center;
	}
	.folder-pick {
		padding: 0;
		border: 0;
		background: none;
		color: var(--ink-2);
		font-size: var(--t-xs);
		font-style: italic;
		text-decoration: underline;
		text-underline-offset: 0.2em;
		cursor: pointer;
	}
	.folder-pick:hover {
		color: var(--rubric);
	}
	.drop.over,
	.drop:hover {
		background: var(--page);
	}
	.drop:has(:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.link {
		color: var(--rubric);
		font-weight: 600;
	}
	.hint {
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
		padding: 0 1.5rem 1.25rem;
	}
	.field label {
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
	.inline {
		display: flex;
		gap: 0.5rem;
	}
	input:not([type='file'], [type='checkbox']),
	textarea {
		flex: 1;
		min-width: 0;
		padding: 0.5rem 0.65rem;
		border: 1px solid var(--edge);
		border-radius: var(--r-sm);
		background: var(--sunken);
		font-size: var(--t-s);
		transition:
			border-color var(--dur) var(--ease),
			box-shadow var(--dur) var(--ease);
	}
	input:not([type='file'], [type='checkbox']) {
		height: var(--control-h);
		padding-block: 0;
	}
	input:focus,
	textarea:focus {
		outline: none;
		border-color: var(--rubric);
		box-shadow: 0 0 0 3px color-mix(in srgb, var(--rubric) 16%, transparent);
	}
	textarea {
		resize: vertical;
	}
	.field button {
		align-self: flex-start;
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
	.field button:hover:not(:disabled) {
		border-color: color-mix(in srgb, var(--accent-solid) 88%, var(--ink));
		background: color-mix(in srgb, var(--accent-solid) 88%, var(--ink));
	}
	.field button:active:not(:disabled) {
		transform: translateY(1px);
	}
	.field button:disabled {
		border-color: var(--line);
		background: transparent;
		color: var(--ink-2);
		box-shadow: none;
		cursor: default;
	}
	details {
		padding: 0 1.5rem 1.5rem;
	}
	details .field {
		padding: 0.75rem 0 0;
	}
	summary {
		display: flex;
		gap: 0.4rem;
		align-items: center;
		color: var(--rubric);
		font-style: italic;
		list-style: none;
		cursor: pointer;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary::before {
		content: '';
		width: 0.4rem;
		height: 0.4rem;
		border: solid currentColor;
		border-width: 0 2px 2px 0;
		transform: rotate(-45deg);
		transition: transform 160ms var(--ease);
	}
	details[open] summary::before {
		transform: rotate(45deg);
	}
	.problem {
		margin: 0;
		font-size: var(--t-xs);
		color: var(--danger);
	}
	.found {
		margin: 1rem 0 0;
		padding: 0;
		list-style: none;
	}
	.found li + li {
		border-top: 1px solid var(--line);
	}
	.found label {
		display: flex;
		gap: 0.75rem;
		align-items: flex-start;
		padding: 0.6rem 0;
		cursor: pointer;
	}
	.found label.already {
		color: var(--ink-2);
		cursor: default;
	}
	.found .check {
		margin-top: 0.3rem;
	}
	.found-text {
		display: flex;
		flex-direction: column;
		min-width: 0;
		gap: 0.1rem;
	}
	.found-title {
		font-weight: 600;
		line-height: 1.3;
	}
	.snippet {
		display: -webkit-box;
		overflow: hidden;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		font-size: var(--t-xs);
		color: var(--ink-2);
	}
	.found-actions {
		padding: 0.75rem 0 0;
	}
	.docs-hint {
		padding: 0 1.5rem;
	}
	.docs {
		margin: 1rem 1.5rem 0;
		padding: 0;
		list-style: none;
	}
	.docs li {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 0.75rem;
		align-items: baseline;
		padding: 0.6rem 0;
		border-top: 1px solid var(--line);
	}
	.docs li:first-child {
		border-top: 0;
	}
	.doc-text {
		display: flex;
		flex-direction: column;
		min-width: 0;
		gap: 0.1rem;
	}
	.doc-title {
		font-weight: 600;
		line-height: 1.3;
	}
	.doc-status {
		margin-left: auto;
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
	.doc-add {
		margin-left: auto;
		min-height: var(--control-h-sm);
		padding: 0 0.75rem;
		border: 1px solid var(--rubric);
		border-radius: var(--r-sm);
		background: transparent;
		color: var(--rubric);
		font-weight: 600;
		cursor: pointer;
		transition:
			background-color var(--dur) var(--ease),
			color var(--dur) var(--ease);
	}
	.doc-add:hover:not(:disabled) {
		background: var(--highlight);
	}
	.doc-add:disabled {
		border-color: var(--line);
		color: var(--ink-2);
		cursor: default;
	}
	.docs-problem {
		flex-basis: 100%;
	}
	.image-grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 10rem), 1fr));
		gap: 0.85rem;
		margin: 1rem 1.5rem 0;
		padding: 0;
		list-style: none;
	}
	.image-grid li {
		min-width: 0;
		padding-bottom: 0.5rem;
		border-bottom: 1px solid var(--line);
	}
	.image-grid li.already {
		opacity: 0.72;
	}
	.image-choice {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 0.25rem;
		cursor: pointer;
	}
	.image-choice:has(:focus-visible) .image-frame {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.image-frame {
		display: grid;
		place-items: center;
		width: 100%;
		aspect-ratio: 4 / 3;
		overflow: hidden;
		background: var(--page);
		box-shadow: inset 0 0 0 1px var(--edge);
	}
	.image-frame img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}
	.image-title {
		font-size: var(--t-xs);
		font-weight: 600;
		line-height: 1.3;
	}
	.image-attribution {
		max-width: 100%;
		overflow-wrap: anywhere;
		font-size: 0.68rem;
		color: var(--ink-2);
	}
	.image-actions,
	.image-empty {
		padding-top: 1rem;
	}
	select {
		max-width: 100%;
		height: var(--control-h-sm);
		padding: 0 0.65rem;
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
		select {
			height: var(--control-h);
			font-size: var(--t-s);
		}
	}
	@media (max-width: 420px) {
		.inline {
			flex-direction: column;
		}
		.inline > input:not([type='file'], [type='checkbox']) {
			flex: none;
			width: 100%;
		}
	}
	@media (pointer: coarse) {
		.folder-pick,
		summary {
			min-height: 2.5rem;
		}
		.folder-pick {
			padding: 0.45rem 0.35rem;
		}
		summary {
			padding: 0.45rem 0;
		}
	}
</style>
