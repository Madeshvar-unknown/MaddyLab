// Browser tests of the flows that need no real model: search, export, the
// model list, profiles, and how the page copes when a request goes wrong.
// The app's model is the stand-in server in model-server.mjs. Run them with
// `npm run test:flows`; they need no API key.

import { readFile } from 'node:fs/promises';
import { expect, test, type APIRequestContext, type Page } from '@playwright/test';
import { MODEL_SERVER, TOKEN } from './flows-env.ts';

const auth = { Authorization: `Bearer ${TOKEN}` };
const WRITER = 'stand-in-writer:1b';
const THINKER = 'stand-in-thinker:1b';

const BOWERS =
	'The satin riflebird decorates its bower with ultramarine bottle caps, feathers and berries. Females inspect several bowers before they choose a mate.';
const PEACE =
	'The Peace of Westphalia was signed in 1648 in Münster and Osnabrück. It ended the Thirty Years War in the Holy Roman Empire.';

// Every test starts from the same settings: the stand-in server answers, and
// no profile is saved. Set before any page opens, so nothing here can reach
// a real provider, whatever keys this machine has.
test.beforeEach(async ({ request }) => {
	const saved = await request.put('/api/settings', {
		headers: auth,
		data: { chat_model: WRITER, helper_model: '', thinking: 'default', profiles: [], model_server: MODEL_SERVER }
	});
	expect(saved.ok()).toBeTruthy();
	await request.delete(`${MODEL_SERVER}/asked`);
});

/** Makes a notebook with two short sources, and any more given, and returns its slug. */
async function notebook(request: APIRequestContext, name: string, more: Record<string, string> = {}): Promise<string> {
	const made = await (await request.post('/api/notebooks', { headers: auth, data: { title: `${name} ${Date.now()}` } })).json();
	for (const [title, text] of Object.entries({ Riflebirds: BOWERS, Westphalia: PEACE, ...more })) {
		const added = await request.post(`/api/notebooks/${made.slug}/sources/text`, { headers: auth, data: { title, text } });
		expect(added.ok()).toBeTruthy();
	}
	return made.slug;
}

async function open(page: Page, slug: string) {
	await page.goto(`/n/${slug}#token=${TOKEN}`);
	await expect(page.getByLabel('Question')).toBeVisible();
}

async function ask(page: Page, question: string) {
	await page.getByLabel('Question').fill(question);
	await page.getByLabel('Question').press('Enter');
	const sources = page.locator('details.sources').last();
	await expect(sources).toBeVisible();
	await sources.locator('summary').click();
	await expect(page.locator('.apparatus .entry:not(.unverified)').first()).toBeVisible();
	await expect(page.locator('[aria-busy=true]')).toHaveCount(0);
}

/** What the stand-in model server was asked since the test began. */
async function asked(request: APIRequestContext): Promise<{ model: string; effort: string | null; question: string }[]> {
	return (await request.get(`${MODEL_SERVER}/asked`)).json();
}

test('search in a notebook finds a word, opens its passage with the word marked, and comes back', async ({ page, request }) => {
	await open(page, await notebook(request, 'Search'));
	await page.keyboard.press('Control+k');
	const field = page.getByLabel('Search query');
	await field.fill('zzqqxxvv');
	await expect(page.getByText('No matches for “zzqqxxvv”.')).toBeVisible();

	await field.fill('ultramarine');
	const hit = page.locator('.results .hit').first();
	await expect(hit).toContainText('Riflebirds');
	await hit.click();
	await expect(page.locator('mark', { hasText: 'ultramarine' })).toBeVisible();

	await page.getByRole('button', { name: 'Back to search' }).click();
	await expect(page.getByRole('heading', { name: 'Search notebook' })).toBeVisible();
});

test('search across the library finds a passage in another notebook and opens it there', async ({ page, request }) => {
	// A word no other notebook holds. Notebooks of other tests may still come
	// up beside it, for passages close to it in meaning, so the hit is picked
	// by the notebook it is in.
	const word = `quillwort${Date.now()}`;
	const slug = await notebook(request, 'Library', { Ferns: `The ${word} grows at the edge of cold lakes.` });
	await page.goto(`/#token=${TOKEN}`);
	await page.getByLabel('Search across all notebooks').fill(word);
	const hit = page.locator(`.search-results .hits a[href^="/n/${slug}?source="]`);
	await expect(hit).toHaveCount(1);
	await expect(hit).toContainText('Ferns');
	await hit.click();
	await expect(page).toHaveURL(new RegExp(`/n/${slug}`));
	await expect(page.locator('mark', { hasText: word })).toBeVisible();
});

test('a conversation exports as Markdown with its citation, and a notebook as BibTeX and as a ZIP', async ({ page, request }) => {
	const slug = await notebook(request, 'Export');
	await open(page, slug);
	await ask(page, 'What does the riflebird collect?');

	await page.getByRole('button', { name: 'Notebook options' }).click();
	const [chat] = await Promise.all([
		page.waitForEvent('download'),
		page.getByRole('menuitem', { name: 'Export Markdown' }).click()
	]);
	const markdown = await readFile(await chat.path(), 'utf8');
	expect(markdown).toContain('## 1. What does the riflebird collect?');
	expect(markdown).toContain('[^1]: **[A] Riflebirds** — "The satin riflebird decorates its bower"');

	await page.getByRole('button', { name: 'Notebook options' }).click();
	const [bibtex] = await Promise.all([
		page.waitForEvent('download'),
		page.getByRole('menuitem', { name: 'Export BibTeX' }).click()
	]);
	expect(bibtex.suggestedFilename()).toBe(`${slug}.bib`);
	expect(await readFile(await bibtex.path(), 'utf8')).toContain('title = {Riflebirds}');

	await page.getByRole('button', { name: 'Notebook options' }).click();
	const [zip] = await Promise.all([
		page.waitForEvent('download'),
		page.getByRole('menuitem', { name: 'Export ZIP' }).click()
	]);
	expect(zip.suggestedFilename()).toBe(`${slug}.zip`);
	expect((await readFile(await zip.path())).subarray(0, 2).toString()).toBe('PK');
});

test('a new notebook takes pasted text and answers from it with a checked citation', async ({ page }) => {
	await page.goto(`/#token=${TOKEN}`);
	await page.getByRole('button', { name: 'New notebook' }).click();
	await page.getByLabel('Notebook name').fill(`Pasted ${Date.now()}`);
	await page.getByRole('button', { name: 'Create' }).click();

	// Paste text, as a reader does, through the dialog that opens on create.
	const dialog = page.getByRole('dialog', { name: 'Add sources' });
	await dialog.getByText('Paste text').click();
	await dialog.getByLabel('Title').fill('The Peace of Westphalia');
	await dialog.getByRole('textbox', { name: 'Text' }).fill(PEACE);
	await dialog.getByRole('button', { name: 'Add text' }).click();
	await expect(dialog).toBeHidden();

	const contents = page.getByRole('complementary', { name: 'Contents' });
	await expect(contents.getByRole('button', { name: /^The Peace of Westphalia, source/ })).toBeVisible();

	await ask(page, 'Where was the peace signed?');
	const entry = page.locator('.apparatus .entry:not(.unverified)').first();
	await expect(entry).toContainText(/\S/);
	await entry.click();
	await expect(page.locator('.pane .passage mark').first()).toBeVisible();
});

test('the model list in Settings comes from the chosen server, narrows as you type, and fills the field', async ({ page }) => {
	await page.goto(`/settings#token=${TOKEN}`);
	await page.getByRole('button', { name: 'Browse models' }).click();
	// Chosen by name: the list opens on the first provider that has a key, which depends on the machine.
	await page.getByLabel('Provider', { exact: true }).selectOption('server');
	await expect(page.getByText('Showing 3 of 3 models')).toBeVisible();

	await page.getByLabel('Filter models').fill('thinker');
	await expect(page.locator('.model-list li')).toHaveCount(1);
	await page.locator('.model-list button').click();
	await expect(page.getByLabel('Model for answers')).toHaveValue(THINKER);

	await page.locator('form.model').first().getByRole('button', { name: 'Save', exact: true }).click();
	await expect(page.getByText(`Saved. New questions use ${THINKER}.`)).toBeVisible();
});

test('a saved profile carries its model and its thinking into a question', async ({ page, request }) => {
	const slug = await notebook(request, 'Profiles');
	await page.goto(`/settings#token=${TOKEN}`);
	const thinking = page.getByRole('group', { name: 'Thinking' });
	const save = async (name: string, model: string, level: string) => {
		await page.getByLabel('Model for answers').fill(model);
		await thinking.getByText(level, { exact: true }).click();
		await page.getByLabel('Profile name').fill(name);
		await page.getByRole('button', { name: 'Save profile' }).click();
		await expect(page.getByLabel('Profile name')).toHaveValue('');
	};
	await save('Careful', THINKER, 'Low');
	await save('Plain', WRITER, 'Default');
	const rows = page.locator('.profiles .row');
	await expect(rows.filter({ hasText: 'Careful' })).toContainText(`${THINKER}, thinking: low`);
	// A profile that leaves thinking to the model says nothing about it.
	await expect(rows.filter({ hasText: 'Plain' }).locator('.status')).toHaveText(WRITER);

	// Using a profile sets both of its halves, the model's own default included.
	await rows.filter({ hasText: 'Careful' }).getByRole('button', { name: 'Use' }).click();
	await expect(thinking.getByRole('radio', { name: 'Low' })).toBeChecked();
	await rows.filter({ hasText: 'Plain' }).getByRole('button', { name: 'Use' }).click();
	await expect(page.getByLabel('Model for answers')).toHaveValue(WRITER);
	await expect(thinking.getByRole('radio', { name: 'Default' })).toBeChecked();

	// Picked for one question, the profile's model answers it, at the profile's thinking level.
	await open(page, slug);
	await page.getByRole('button', { name: 'Add source or search options' }).click();
	await page.getByLabel('Model profile').selectOption('Careful');
	await page.keyboard.press('Escape');
	await page.getByLabel('Question').fill('What ended the Thirty Years War?');
	await page.getByLabel('Question').press('Enter');
	await page.getByRole('button', { name: 'Show thinking' }).click();
	await expect(page.getByRole('region', { name: "The model's thinking" })).toContainText('first passage');
	const sources = page.locator('details.sources').last();
	await expect(sources).toBeVisible();
	await sources.locator('summary').click();
	await expect(page.locator('.apparatus .entry:not(.unverified)').first()).toBeVisible();
	const question = (await asked(request)).find((q) => q.question.startsWith('What ended'));
	expect(question).toMatchObject({ model: THINKER, effort: 'low' });
});

test('links pasted together are all added even if the dialog closes first', async ({ page, request }) => {
	const slug = await notebook(request, 'Links');
	await open(page, slug);
	const thrown: string[] = [];
	page.on('pageerror', (e) => thrown.push(e.message));
	// Each link is answered, after a moment, with the notebook as it is.
	const current = await (await request.get(`/api/notebooks/${slug}`, { headers: auth })).json();
	const links: string[] = [];
	await page.route('**/sources/url', async (route) => {
		links.push(route.request().postDataJSON().url);
		await new Promise((resolve) => setTimeout(resolve, 700));
		await route.fulfill({ json: current });
	});
	const contents = page.getByRole('complementary', { name: 'Contents' });
	const dialog = page.getByRole('dialog', { name: 'Add sources' });
	await contents.getByRole('button', { name: 'Add sources' }).click();
	await dialog.getByText('Add multiple links').click();
	await dialog
		.getByLabel('One web page, PDF, or YouTube link per line')
		.fill('https://example.org/one\nhttps://example.org/two');
	await dialog.getByRole('button', { name: 'Add links' }).click();
	await page.keyboard.press('Escape');

	// Opened again for something else while the links are still on their way.
	await contents.getByRole('button', { name: 'Add sources' }).click();
	await dialog.getByText('Paste text').click();
	await dialog.getByLabel('Title').fill('Typed while the links load');
	await expect.poll(() => links).toEqual(['https://example.org/one', 'https://example.org/two']);
	expect(thrown).toEqual([]);

	// The batch is over: the dialog takes a link again, and what was typed in it is still there.
	await dialog.getByLabel('Web page, PDF, or YouTube link', { exact: true }).fill('https://example.org/three');
	await expect(dialog.getByRole('button', { name: 'Add link', exact: true })).toBeEnabled();
	await expect(dialog.getByLabel('Title')).toHaveValue('Typed while the links load');
});

test('a report whose connection drops says so instead of writing on forever', async ({ page, request }) => {
	await open(page, await notebook(request, 'Report'));
	// A stream that ends with neither the note nor an error, as when a proxy cuts it.
	await page.route('**/reports', (route) =>
		route.fulfill({
			status: 200,
			headers: { 'Content-Type': 'text/event-stream' },
			body: 'event: note\ndata: {"title":"Briefing"}\n\nevent: text\ndata: "Half a report."\n\n'
		})
	);
	await page.getByRole('complementary', { name: 'Contents' }).getByRole('button', { name: 'Report' }).click();
	await page.getByRole('button', { name: 'Write the report' }).click();
	const draft = page.getByRole('complementary', { name: /^Writing/ });
	await expect(draft.getByRole('status')).toContainText('The connection dropped');
	await expect(draft.locator('[aria-busy=true]')).toHaveCount(0);
});

test('a Google Doc found in Drive is listed, marked when it is already a source, and added', async ({ page, request }) => {
	const slug = await notebook(request, 'Docs');
	await open(page, slug);
	const current = await (await request.get(`/api/notebooks/${slug}`, { headers: auth })).json();
	const ID = '1AbC_dEf-GhI234567890abcdefghijklmnopqrst';
	const other = '1ZzY_xWv-UtS987654321zyxwvutsrqponmlkji';
	let searched = '';
	const added: { id?: string; url?: string }[] = [];
	await page.route('**/sources/gdoc*', (route) => {
		const req = route.request();
		const url = new URL(req.url());
		if (req.method() === 'POST') {
			added.push(req.postDataJSON());
			return route.fulfill({ json: current });
		}
		searched = url.searchParams.get('q') ?? '';
		return route.fulfill({
			json: {
				docs: [
					{ id: ID, name: 'Birds of Europe', modified_time: '2026-01-02T03:04:05Z', url: `https://docs.google.com/document/d/${ID}/edit`, already: null },
					{ id: other, name: 'Birds of Asia', modified_time: null, url: `https://docs.google.com/document/d/${other}/edit`, already: 'A' }
				]
			}
		});
	});

	const dialog = page.getByRole('dialog', { name: 'Add sources' });
	await page.getByRole('complementary', { name: 'Contents' }).getByRole('button', { name: 'Add sources' }).click();
	await dialog.getByText('Add from Google Docs').click();
	await dialog.getByLabel('Search your Docs').fill(' birds ');
	// Typing settles into one search, not one per letter.
	await expect(dialog.getByText('Birds of Europe')).toBeVisible();
	await expect(dialog.getByText(/^Modified /)).toBeVisible();
	expect(searched).toBe('birds');
	await expect(dialog.getByText('already source A')).toBeVisible();
	await expect(dialog.getByRole('button', { name: 'In notebook' })).toBeDisabled();

	await dialog.getByRole('button', { name: 'Add', exact: true }).click();
	await expect(dialog.getByText('Added')).toBeVisible();
	expect(added).toEqual([{ id: ID }]);

	// A link pasted instead of searched adds and closes, as the other tabs do.
	await dialog.getByLabel('Or paste a Google Docs link').fill(`https://docs.google.com/document/d/${ID}/edit`);
	await dialog.getByRole('button', { name: 'Add Doc' }).click();
	await expect(dialog).toBeHidden();
	expect(added[1]).toEqual({ url: `https://docs.google.com/document/d/${ID}/edit` });
});

test('image search is debounced, filters licenses and adds every selected image before closing', async ({ page, request }) => {
	const slug = await notebook(request, 'Images');
	await open(page, slug);
	const current = await (await request.get(`/api/notebooks/${slug}`, { headers: auth })).json();
	const hits = [
		{ title: 'Riflebird', page_url: 'https://birds.example/riflebird', image_url: 'https://images.example/riflebird.jpg', thumbnail_url: 'https://thumbs.example/riflebird.jpg', width: 640, height: 480, source_domain: 'birds.example', license: 'CC BY', already: null },
		{ title: 'Satin bower', page_url: 'https://birds.example/satin', image_url: 'https://images.example/satin.jpg', thumbnail_url: 'https://thumbs.example/satin.jpg', width: 800, height: 600, source_domain: 'birds.example', license: null, already: null }
	];
	const searches: string[] = [];
	const added: Record<string, unknown>[] = [];
	await page.route(`**/api/notebooks/${slug}/images/search*`, (route) => {
		const url = new URL(route.request().url());
		const license = url.searchParams.get('license') ?? '';
		searches.push(`${url.searchParams.get('q')}|${license}`);
		return route.fulfill({ json: { images: license ? hits.filter((hit) => hit.license === license) : hits } });
	});
	await page.route(`**/api/notebooks/${slug}/images`, async (route) => {
		added.push(route.request().postDataJSON());
		await new Promise((resolve) => setTimeout(resolve, 150));
		return route.fulfill({ json: current });
	});

	const dialog = page.getByRole('dialog', { name: 'Add sources' });
	await page.getByRole('complementary', { name: 'Contents' }).getByRole('button', { name: 'Add sources' }).click();
	await dialog.getByText('Images', { exact: true }).click();
	const query = dialog.getByLabel('Find images');
	await query.fill('bird');
	await query.fill('riflebird');
	await expect(dialog.getByText('Riflebird', { exact: true })).toBeVisible();
	await expect.poll(() => searches).toEqual(['riflebird|']);
	await expect(dialog.locator('.image-frame img').first()).toHaveAttribute('loading', 'lazy');
	await expect(dialog.getByText('Source: https://birds.example/riflebird')).toBeVisible();

	await dialog.getByLabel('License').selectOption('CC BY');
	await expect.poll(() => searches).toEqual(['riflebird|', 'riflebird|CC BY']);
	await expect(dialog.getByLabel('Select Satin bower')).toHaveCount(0);
	await dialog.getByLabel('Select Riflebird').check();
	await dialog.getByLabel('License').selectOption('');
	await expect.poll(() => searches).toEqual(['riflebird|', 'riflebird|CC BY', 'riflebird|']);
	await dialog.getByLabel('Select Riflebird').check();
	await dialog.getByLabel('Select Satin bower').check();
	const add = dialog.getByRole('button', { name: 'Add 2 images' });
	await add.click();
	await expect(dialog).toBeVisible();
	await expect(dialog.getByText('Adding…').first()).toBeVisible();
	await expect(dialog).toBeHidden();
	expect(added).toHaveLength(2);
	expect(added[0]).toMatchObject({ image_url: hits[0].image_url, page_url: hits[0].page_url, title: hits[0].title, license: 'CC BY' });
	expect(added[1]).toMatchObject({ image_url: hits[1].image_url, page_url: hits[1].page_url, title: hits[1].title });
});

test('Settings connects Google Drive, names the account, and disconnects', async ({ page, request }) => {
	const settings = await (await request.get('/api/settings', { headers: auth })).json();
	let connected = false;
	await page.route('**/api/settings', (route) => {
		if (route.request().method() !== 'GET') return route.continue();
		return route.fulfill({
			json: { ...settings, google: connected ? { connected: true, account: 'reader@example.org', expires_at: 1000 } : null }
		});
	});
	await page.route('**/api/settings/google/start', (route) => {
		connected = true;
		return route.fulfill({ json: { url: 'about:blank' } });
	});
	await page.route('**/api/settings/google/disconnect', (route) => {
		connected = false;
		return route.fulfill({ json: { ...settings, google: null } });
	});

	await page.goto(`/settings#token=${TOKEN}`);
	await page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: 'Sources', exact: true }).click();
	const drive = page.locator('section', { has: page.getByRole('heading', { name: 'Google Drive' }) });
	await expect(drive.getByText('Not connected')).toBeVisible();
	await drive.getByRole('button', { name: 'Connect' }).click();
	await expect(drive.locator('.status')).toContainText('Connected as reader@example.org');
	await expect(page.getByRole('status').filter({ hasText: 'Connected as reader@example.org.' })).toBeVisible();

	await drive.getByRole('button', { name: 'Disconnect' }).click();
	await expect(drive.getByText('Not connected')).toBeVisible();
});

test('two study sets written at once each keep their own progress', async ({ page, request }) => {
	await open(page, await notebook(request, 'Studio'));
	await page.route('**/studio/stream', async (route) => {
		await new Promise((resolve) => setTimeout(resolve, 7000));
		await route.fulfill({
			status: 200,
			headers: { 'Content-Type': 'text/event-stream' },
			body: 'event: error\ndata: {"error":"Stopped for the test."}\n\n'
		});
	});
	const contents = page.getByRole('complementary', { name: 'Contents' });
	const write = async () => {
		await contents.getByRole('button', { name: 'Flashcards' }).click();
		await page.getByRole('button', { name: 'Write the flashcards' }).click();
	};
	await write();
	await page.waitForTimeout(2500);
	await write();
	// Two sets of one kind, started seconds apart, count their own seconds.
	const progress = contents.locator('li.pending', { hasText: 'flashcards' }).locator('.meta');
	await expect(progress).toHaveCount(2);
	const seconds = (await progress.allInnerTexts()).map((line) => Number(/(\d+) s/.exec(line)?.[1]));
	expect(seconds[0] - seconds[1]).toBeGreaterThanOrEqual(1);
	// The two streams are still waiting to be answered; they end with the test.
	await page.unrouteAll({ behavior: 'ignoreErrors' });
});

test('a saved conversation is sent by email with a format, and errors stay inline', async ({ page, request }) => {
	await open(page, await notebook(request, 'Email'));
	await ask(page, 'What does the riflebird collect?');

	const sent: { to: string; format: string }[] = [];
	let fail = false;
	await page.route('**/chats/*/email', async (route) => {
		sent.push(route.request().postDataJSON());
		if (fail) {
			return route.fulfill({ status: 400, json: { error: 'Configure email in Settings first.' } });
		}
		await new Promise((resolve) => setTimeout(resolve, 300));
		await route.fulfill({ json: { sent: true } });
	});

	await page.getByRole('button', { name: 'Notebook options' }).click();
	await page.getByRole('menuitem', { name: 'Send by email' }).click();
	const dialog = page.getByRole('dialog', { name: 'Send by email' });
	await expect(dialog).toBeVisible();
	const recipient = dialog.getByLabel('Recipient');
	await expect(recipient).toBeFocused();

	await recipient.fill('reader@example.org');
	await dialog.getByRole('group', { name: 'Format' }).getByText('HTML', { exact: true }).click();
	const send = dialog.getByRole('button', { name: 'Send by email' });
	await send.click();
	await expect(dialog.getByRole('button', { name: 'Sending…' })).toBeDisabled();
	await expect(dialog.getByRole('status')).toContainText('Sent');
	await expect(recipient).toHaveValue('');
	expect(sent).toEqual([{ to: 'reader@example.org', format: 'html' }]);

	// A refused send shows the server's message and leaves the form usable.
	fail = true;
	await recipient.fill('reader@example.org');
	await send.click();
	await expect(dialog.getByRole('alert')).toContainText('Configure email in Settings');
	await expect(send).toBeEnabled();
	await expect(recipient).toHaveValue('reader@example.org');
});

test('a digest is turned on for one mailbox and turned off again', async ({ page, request }) => {
	// The digest needs a server to send through; no message goes out here.
	const saved = await request.put('/api/settings', {
		headers: auth,
		data: {
			email: { host: '127.0.0.1', port: 1025, security: 'none', from: 'maddylab@example.org' },
			digest: { to: '' }
		}
	});
	expect(saved.ok()).toBeTruthy();

	await page.goto(`/settings#token=${TOKEN}`);
	const rail = page.getByRole('navigation', { name: 'Settings sections' });
	await rail.getByRole('button', { name: 'Delivery', exact: true }).click();
	const digest = page.locator('#digest');
	const recipient = digest.getByLabel('Send to');
	await expect(recipient).toBeEnabled();

	await recipient.fill('reader@example.org');
	await digest.getByText('Weekly', { exact: true }).click();
	await digest.getByRole('button', { name: 'Save', exact: true }).click();
	await expect(digest.getByText('Saved.')).toBeVisible();

	// The choice comes back from the server, not just from the form.
	await page.reload();
	await rail.getByRole('button', { name: 'Delivery', exact: true }).click();
	await expect(recipient).toHaveValue('reader@example.org');
	await expect(digest.getByRole('radio', { name: 'Weekly' })).toBeChecked();

	await digest.getByRole('button', { name: 'Turn off' }).click();
	await expect(digest.getByText('Saved.')).toBeVisible();
	await expect(recipient).toHaveValue('');
});

test('a notebook read online is still there after the connection drops', async ({ page, request, context }) => {
	await open(page, await notebook(request, 'Offline'));

	// The first visit registers the worker but is not yet controlled by it.
	// Reload under its control so the page's reads go through the cache.
	await page.waitForFunction(() =>
		navigator.serviceWorker.ready.then(() => !!navigator.serviceWorker.controller)
	);
	await page.reload();
	await expect(page.getByLabel('Question')).toBeVisible();
	await ask(page, 'What does the riflebird collect?');

	// Reload once more so the saved chat and its turns are cached too.
	await page.reload();
	await expect(page.locator('.question', { hasText: 'What does the riflebird collect?' })).toBeVisible();

	// The cache holds reads, and never a request that carried the token.
	const cached = await page.evaluate(async () => {
		let reads = 0;
		let withToken = 0;
		for (const name of await caches.keys()) {
			for (const request of await (await caches.open(name)).keys()) {
				if (!request.url.includes('/api/')) continue;
				reads++;
				if (request.headers.has('Authorization')) withToken++;
			}
		}
		return { reads, withToken };
	});
	expect(cached.reads).toBeGreaterThan(0);
	expect(cached.withToken).toBe(0);

	await context.setOffline(true);
	await page.reload();
	await expect(page.getByLabel('Question')).toBeVisible();
	await expect(page.locator('.question', { hasText: 'What does the riflebird collect?' })).toBeVisible();
	const sources = page.locator('details.sources').last();
	await expect(sources).toBeVisible();
	await sources.locator('summary').click();
	await expect(page.locator('.apparatus .entry:not(.unverified)').first()).toBeVisible();
	await context.setOffline(false);
});

test('phone layout keeps the notebook header menu, composer, and settings tabs inside the viewport', async ({ page, request }) => {
	const longTitle = 'Early Modern European Diplomacy & Evolutionary Ornithology';
	const made = await (await request.post('/api/notebooks', { headers: auth, data: { title: longTitle } })).json();
	await request.post(`/api/notebooks/${made.slug}/sources/text`, { headers: auth, data: { title: 'Riflebirds', text: BOWERS } });
	await request.put('/api/settings', {
		headers: auth,
		data: {
			chat_model: WRITER,
			helper_model: '',
			thinking: 'default',
			profiles: [{ name: 'Fast Draft', model: WRITER, thinking: 'off' }],
			model_server: MODEL_SERVER
		}
	});

	await page.setViewportSize({ width: 360, height: 800 });
	await page.goto(`/n/${made.slug}#token=${TOKEN}`);
	await expect(page.getByLabel('Question')).toBeVisible();

	// Zero horizontal overflow, and Ask stays inside the composer pill frame.
	const layout = await page.evaluate(() => {
		const composer = document.querySelector('form.pill')?.getBoundingClientRect();
		const askBtn = document.querySelector('form.pill button[aria-label="Ask"]')?.getBoundingClientRect();
		return {
			overflow: document.documentElement.scrollWidth - window.innerWidth,
			askInside: !!composer && !!askBtn && askBtn.right <= composer.right + 1
		};
	});
	expect(layout.overflow).toBeLessThanOrEqual(1);
	expect(layout.askInside).toBe(true);

	// The options menu exposes Export, Rename, and Delete without clipping the header.
	await page.getByRole('button', { name: 'Notebook options' }).click();
	const menu = page.getByRole('menu', { name: 'Notebook actions' });
	await expect(menu.getByRole('menuitem', { name: 'Export ZIP' })).toBeVisible();
	await expect(menu.getByRole('menuitem', { name: 'Export BibTeX' })).toBeVisible();
	await expect(menu.getByRole('menuitem', { name: 'Rename' })).toBeVisible();
	await expect(menu.getByRole('menuitem', { name: 'Delete notebook' })).toBeVisible();
	await page.keyboard.press('Escape');
	await expect(menu).toBeHidden();

	// Settings fits all four section tabs and keeps inputs full width inside the page.
	await page.goto(`/settings#token=${TOKEN}`);
	await expect(page.getByLabel('Model for answers')).toBeVisible();
	const settingsOverflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
	expect(settingsOverflow).toBeLessThanOrEqual(1);
	const nav = page.getByRole('navigation', { name: 'Settings sections' });
	for (const label of ['Model', 'Sources', 'Delivery', 'API keys']) {
		await expect(nav.getByRole('button', { name: label, exact: true })).toBeVisible();
	}
	await nav.getByRole('button', { name: 'Delivery', exact: true }).click();
	const fromWidth = await page.evaluate(() => {
		const el = document.getElementById('email-from')?.getBoundingClientRect();
		const parent = document.getElementById('email-from')?.parentElement?.getBoundingClientRect();
		return el && parent ? el.width / parent.width : 0;
	});
	expect(fromWidth).toBeGreaterThan(0.95);
});
