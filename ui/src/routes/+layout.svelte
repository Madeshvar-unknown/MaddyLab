<script lang="ts">
	// The optical-size builds: large sizes get the high-contrast display cut.
	import '@fontsource-variable/literata/opsz.css';
	import '@fontsource-variable/literata/opsz-italic.css';
	import '../app.css';
	import { onMount } from 'svelte';
	import { fly } from 'svelte/transition';
	import { MediaQuery } from 'svelte/reactivity';
	import { easeOut } from '#lib/motion.ts';
	import { replaceState } from '$app/navigation';
	import { page } from '$app/state';
	import { SIGN_IN_EVENT, signInNeeded, takeTokenFromUrl } from '#lib/api.ts';
	import { Notifications } from '#lib/notifications.svelte.ts';
	import SignIn from '#lib/components/SignIn.svelte';

	let { children } = $props();
	let signingIn = $state(false);
	const notifications = new Notifications();
	const reduced = new MediaQuery('(prefers-reduced-motion: reduce)');

	// Runs before any page loads data, so the first request already carries the token.
	const cleanUrl = takeTokenFromUrl(new URL(location.href));
	onMount(() => {
		if (cleanUrl) replaceState(cleanUrl, {});
		// Opening the server's link in a tab that already shows MaddyLab only
		// changes the hash, so pick the token up here and reload with it.
		const tokenFromHash = () => {
			const clean = takeTokenFromUrl(new URL(location.href));
			if (clean) location.replace(clean);
		};
		addEventListener('hashchange', tokenFromHash);
		const askForPassword = () => (signingIn = true);
		if (signInNeeded()) askForPassword();
		addEventListener(SIGN_IN_EVENT, askForPassword);
		// Links that open outside the app go to Android's browser in the phone app.
		const android = window.MaddyLabAndroid;
		const openOutside = (event: MouseEvent) => {
			const link = (event.target as Element).closest?.('a[target="_blank"]');
			if (!android || !(link instanceof HTMLAnchorElement)) return;
			event.preventDefault();
			android.openLink(link.href);
		};
		addEventListener('click', openOutside);
		notifications.start();
		return () => {
			removeEventListener('hashchange', tokenFromHash);
			removeEventListener(SIGN_IN_EVENT, askForPassword);
			removeEventListener('click', openOutside);
			notifications.stop();
		};
	});
</script>

{#if signingIn}<SignIn />{:else}
	{@render children()}
	<!-- Kept mounted so the last toast can finish its exit; empty means no height. -->
	<section
		class="toasts"
		class:below-head={/^\/n\/[^/]+\/?$/.test(page.url.pathname)}
		class:below-rail={page.url.pathname.startsWith('/settings')}
		aria-label="Notifications"
		aria-live="polite"
	>
		{#each notifications.items as note (note.id)}
			<div
				class="toast"
				out:fly={{ y: 8, duration: reduced.current ? 0 : 160, easing: easeOut }}
			>
				<div>
					<strong>{note.title}</strong>
					<p>{note.body}</p>
				</div>
				<button type="button" class="btn btn-ghost btn-sm" onclick={() => notifications.dismiss(note.id)}>
					Dismiss
				</button>
			</div>
		{/each}
	</section>
{/if}

<style>
	.toasts {
		position: fixed;
		right: 1.25rem;
		bottom: 1.25rem;
		z-index: 50;
		display: grid;
		gap: 0.5rem;
		width: min(22rem, calc(100vw - 2rem));
	}

	.toast {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: 0.75rem;
		padding: 0.85rem 0.75rem 0.85rem 1rem;
		border: 1px solid var(--line);
		border-left: 3px solid var(--rubric);
		border-radius: var(--r-md);
		background: var(--raised);
		box-shadow: var(--shadow-2);
		font-size: var(--t-xs);
		animation: toast-in 220ms var(--ease-out);
	}

	@keyframes toast-in {
		from {
			opacity: 0;
			transform: translateY(0.5rem);
		}
	}

	.toast strong {
		font-weight: 600;
	}

	.toast p {
		margin: 0.15rem 0 0;
		color: var(--ink-2);
		line-height: 1.45;
	}

	.toast button {
		flex: none;
	}
	@media (pointer: coarse) {
		.toast button {
			min-height: 2.25rem;
		}
	}

	/* Phones: show notices clear of the bottom strip, composer, and keyboard,
	   and below sticky headers so they never block navigation taps. */
	@media (max-width: 719px) {
		.toasts {
			top: max(0.75rem, env(safe-area-inset-top));
			right: 1rem;
			bottom: auto;
			left: 1rem;
			width: auto;
			pointer-events: none;
		}
		.toasts.below-head {
			top: calc(3.75rem + env(safe-area-inset-top));
		}
		.toasts.below-rail {
			top: calc(6.25rem + env(safe-area-inset-top));
		}
		.toast {
			pointer-events: auto;
		}
		@keyframes toast-in {
			from {
				opacity: 0;
				transform: translateY(-0.5rem);
			}
		}
	}
</style>
