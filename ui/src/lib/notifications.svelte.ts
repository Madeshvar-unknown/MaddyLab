// What finished in the background while the reader was on another page. The
// server keeps a small feed; this polls it, shows a notice in the corner, and
// asks the browser for a desktop notification when the reader allowed it.

import { api, type AppNotification } from '#lib/api.ts';

/** Where this browser remembers the last notice it saw. */
const MARK_KEY = 'maddylab-notifications';
const POLL_MS = 5000;
/** At most this many notices wait in the corner. */
const SHOWN = 4;

type Mark = { boot: number; after: number };

export class Notifications {
	items = $state<AppNotification[]>([]);
	#mark: Mark = { boot: 0, after: 0 };
	#timer: ReturnType<typeof setInterval> | null = null;
	#polling = false;

	start() {
		if (this.#timer) return;
		try {
			const saved = JSON.parse(localStorage.getItem(MARK_KEY) ?? 'null') as Mark | null;
			if (saved && typeof saved.boot === 'number' && typeof saved.after === 'number') {
				this.#mark = saved;
			}
		} catch {
			// Storage blocked; this page still gets new notices.
		}
		void this.poll();
		this.#timer = setInterval(() => void this.poll(), POLL_MS);
	}

	stop() {
		if (this.#timer) clearInterval(this.#timer);
		this.#timer = null;
	}

	dismiss(id: number) {
		this.items = this.items.filter((note) => note.id !== id);
	}

	async poll() {
		if (this.#polling) return;
		this.#polling = true;
		try {
			const feed = await api.notifications(this.#mark.after);
			if (feed.boot !== this.#mark.boot) {
				// A new server process started its ids again. Start just past
				// what it has now rather than replaying another process's
				// notices.
				this.#remember({ boot: feed.boot, after: feed.latest });
				return;
			}
			for (const note of feed.notifications) {
				this.items = [...this.items, note].slice(-SHOWN);
				this.#announce(note);
			}
			if (feed.notifications.length) {
				this.#remember({ boot: feed.boot, after: feed.notifications.at(-1)!.id });
			}
		} catch {
			// Offline or signed out; the next tick tries again.
		} finally {
			this.#polling = false;
		}
	}

	#remember(mark: Mark) {
		this.#mark = mark;
		try {
			localStorage.setItem(MARK_KEY, JSON.stringify(mark));
		} catch {
			// Storage blocked; the mark still lives for this page.
		}
	}

	#announce(note: AppNotification) {
		if (typeof Notification === 'undefined' || Notification.permission !== 'granted') return;
		try {
			new Notification(note.title, { body: note.body, tag: `maddylab-${note.id}` });
		} catch {
			// Some webviews expose the API but refuse the call; the corner
			// notice still shows.
		}
	}
}
