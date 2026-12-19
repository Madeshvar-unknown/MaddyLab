// Keeps the app readable offline. The shell and the built assets are cached at
// install; a notebook's reads are fetched from the network first and kept for
// the next visit. A request that carries the token in an Authorization header
// is never cached, because the cached request would hold the token. The tab
// trades its token for the server cookie first (see api.ts), so reads that back
// browsing arrive with a cookie and can be replayed without a network.
import { self } from '$app/service-worker';
import { assets, immutable, prerendered } from '$app/manifest';

const SHELL = '/200.html';
const PREFIX = 'maddylab-';

/** A build path as the browser requests it (the manifest paths have no initial slash). */
const toPath = (path: string) => new URL(path, self.location.href).pathname;

// The name changes when any built asset changes, so a deploy starts clean.
function stamp(paths: string[]): string {
	let hash = 2166136261;
	for (const path of paths) {
		for (let i = 0; i < path.length; i++) {
			hash ^= path.charCodeAt(i);
			hash = Math.imul(hash, 16777619);
		}
	}
	return (hash >>> 0).toString(36);
}

const built = [...immutable, ...assets, ...prerendered].map((file) => toPath(file.path));
const CACHE = PREFIX + stamp(built);
const STATIC = new Set(built);

// What a notebook page reads: the notebook and the library, its chats, notes,
// guide, study sets, source outlines and passages. Settings, search, exports,
// files, images, streams and every write stay online.
const READ = new RegExp(
	'^/api/notebooks(?:/[^/]+(?:/(?:chats(?:/[^/]+)?|notes(?:/[^/]+)?|guide|studio(?:/[^/]+)?|summary|recent|sources/[^/]+/(?:outline|passages/\\d+)))?)?$'
);

self.addEventListener('install', (event) => {
	event.waitUntil(
		caches.open(CACHE).then(async (cache) => {
			// Without a shell there is nothing to show offline, so a failed fetch
			// fails the install and the browser tries again on the next visit.
			await cache.add(SHELL);
			// One missing asset must not throw away a working shell.
			await Promise.all(built.map((path) => cache.add(path).catch(() => undefined)));
		})
	);
});

self.addEventListener('activate', (event) => {
	event.waitUntil(
		caches.keys().then(async (keys) => {
			for (const key of keys) {
				if (key.startsWith(PREFIX) && key !== CACHE) await caches.delete(key);
			}
			await self.clients.claim();
		})
	);
});

self.addEventListener('fetch', (event) => {
	const request = event.request;
	if (request.method !== 'GET') return;
	if (request.headers.has('Authorization')) return;

	if (request.mode === 'navigate') {
		event.respondWith(
			fetch(request).catch(async () => (await caches.match(SHELL)) ?? Response.error())
		);
		return;
	}

	const url = new URL(request.url);
	if (url.origin !== self.location.origin) return;

	if (READ.test(url.pathname)) {
		event.respondWith(read(url, request));
		return;
	}

	if (STATIC.has(url.pathname)) {
		event.respondWith(caches.match(request).then((cached) => cached ?? fetch(request)));
	}
});

/** Network first; the last good answer when the network is gone. */
async function read(url: URL, request: Request): Promise<Response> {
	const cache = await caches.open(CACHE);
	// Key by URL only. The browser sends the cookie, but it must not be stored
	// in the cache alongside the response.
	const key = url.href;
	try {
		const response = await fetch(request);
		if (response.ok) cache.put(key, response.clone()).catch(() => undefined);
		return response;
	} catch {
		const cached = await cache.match(key);
		if (cached) return cached;
		return new Response(JSON.stringify({ error: 'Offline, and this page is not cached.' }), {
			status: 503,
			headers: { 'Content-Type': 'application/json' }
		});
	}
}
