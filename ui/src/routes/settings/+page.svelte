<script lang="ts">
	import { onDestroy, onMount, tick } from 'svelte';
	import {
		api,
		describe,
		type DigestCadence,
		type EmailSecurity,
		type ModelProfile,
		type Provider,
		type SearchBackend,
		type Settings,
		type Thinking
	} from '#lib/api.ts';
	import Choice from '#lib/components/Choice.svelte';
	import ModelBrowser from '#lib/components/ModelBrowser.svelte';
	import ModelProfiles from '#lib/components/ModelProfiles.svelte';
	import OcrScriptForm from '#lib/components/OcrScriptForm.svelte';

	let settings = $state<Settings | null>(null);
	let error = $state<string | null>(null);

	let model = $state('');
	let helperModel = $state('');
	let thinking = $state<Thinking>('default');
	let modelSaved = $state(false);
	let modelError = $state<string | null>(null);

	let testing = $state(false);
	let tested = $state<string | null>(null);
	let testError = $state<string | null>(null);

	/** The field the model list is open for. */
	let browsingFor = $state<'chat' | 'helper' | null>(null);
	let browseProvider = $state('');

	let server = $state('');
	let serverSaved = $state(false);
	let serverError = $state<string | null>(null);

	let backend = $state<SearchBackend>('duckduckgo');
	let searxng = $state('');
	let searchSaved = $state(false);
	let searchError = $state<string | null>(null);

	let googleBusy = $state(false);
	let googleError = $state<string | null>(null);
	let googleNote = $state<string | null>(null);
	let googleWatch: ReturnType<typeof setInterval> | undefined;

	let emailHost = $state('');
	let emailPort = $state(587);
	let emailSecurity = $state<EmailSecurity>('starttls');
	let emailUsername = $state('');
	let emailPassword = $state('');
	let emailFrom = $state('');
	let emailReplyTo = $state('');
	let emailSaved = $state(false);
	let emailError = $state<string | null>(null);
	let emailTesting = $state(false);
	let emailTested = $state<string | null>(null);

	let digestTo = $state('');
	let digestCadence = $state<DigestCadence>('daily');
	let digestSaved = $state(false);
	let digestError = $state<string | null>(null);

	let notificationsOffered = $state(false);
	let notificationsAllowed = $state<NotificationPermission>('default');

	let editing = $state<string | null>(null);
	let key = $state('');
	let keyError = $state<string | null>(null);

	// The module and block the reader is in, so the index shows where they are.
	let atModule = $state('model');
	let atBlock = $state('');
	let frame = 0;

	function pointIndex() {
		frame = 0;
		let moduleId = 'model';
		let blockId = '';
		for (const el of document.querySelectorAll<HTMLElement>('.module[id], .block[id]')) {
			if (el.getBoundingClientRect().top > 96) continue;
			if (el.classList.contains('block')) {
				blockId = el.id;
			} else {
				moduleId = el.id;
				blockId = '';
			}
		}
		atModule = moduleId;
		atBlock = blockId;
	}

	function watchIndex() {
		if (!frame) frame = requestAnimationFrame(pointIndex);
	}

	onMount(async () => {
		addEventListener('scroll', watchIndex, { passive: true });
		notificationsOffered = typeof Notification !== 'undefined';
		if (notificationsOffered) notificationsAllowed = Notification.permission;
		try {
			settings = await api.settings();
			model = settings.chat_model;
			helperModel = settings.helper_model ?? '';
			thinking = settings.thinking;
			server = settings.model_server ?? '';
			backend = settings.search.backend;
			searxng = settings.search.searxng_url ?? '';
			if (settings.email) {
				emailHost = settings.email.host;
				emailPort = settings.email.port;
				emailSecurity = settings.email.security;
				emailUsername = settings.email.username;
				emailFrom = settings.email.from;
				emailReplyTo = settings.email.reply_to ?? '';
			}
			if (settings.digest) {
				digestTo = settings.digest.to;
				digestCadence = settings.digest.cadence;
			}
			await tick();
			pointIndex();
		} catch (e) {
			error = describe(e);
		}
	});

	onDestroy(() => {
		clearInterval(googleWatch);
		removeEventListener('scroll', watchIndex);
	});

	async function askNotifications() {
		notificationsAllowed = await Notification.requestPermission();
	}

	const modelChanged = $derived(
		settings !== null &&
			(model.trim() !== settings.chat_model ||
				helperModel.trim() !== (settings.helper_model ?? '') ||
				thinking !== settings.thinking)
	);

	const THINKING_ABOUT: Record<Thinking, string> = {
		default: "Leaves thinking up to the model. If a reasoning model thinks too long before answering, try Low or Off.",
		off: 'Asks the model to answer without a thinking step. Some models ignore or refuse this.',
		low: 'Keeps thinking short before the answer starts.',
		medium: 'Balanced thinking before the answer.',
		high: 'Allows longer thinking for harder questions. With a cloud model, MaddyLab stops waiting after 3 minutes of thinking with no answer.'
	};

	// Providers with a key first, so the ones in use are at hand.
	const providers = $derived(
		[...(settings?.providers ?? [])].sort((a, b) => Number(b.has_key) - Number(a.has_key) || a.name.localeCompare(b.name))
	);

	const status = (p: Provider) => (p.saved ? 'Key saved' : p.has_key ? 'Key from the environment' : 'No key');

	function openBrowser(target: 'chat' | 'helper') {
		browsingFor = browsingFor === target ? null : target;
	}

	function pickModel(id: string) {
		if (browsingFor === 'helper') helperModel = id;
		else model = id;
		modelSaved = false;
		forgetTest();
		browsingFor = null;
	}

	async function saveModel(event: SubmitEvent) {
		event.preventDefault();
		modelSaved = false;
		modelError = null;
		forgetTest();
		try {
			settings = await api.saveSettings({
				chat_model: model.trim(),
				helper_model: helperModel.trim(),
				thinking
			});
			model = settings.chat_model;
			helperModel = settings.helper_model ?? '';
			thinking = settings.thinking;
			modelSaved = true;
		} catch (e) {
			modelError = describe(e);
		}
	}

	async function useProfile(profile: ModelProfile) {
		modelSaved = false;
		modelError = null;
		forgetTest();
		try {
			settings = await api.saveSettings({ chat_model: profile.model, thinking: profile.thinking });
			model = settings.chat_model;
			thinking = settings.thinking;
			modelSaved = true;
		} catch (e) {
			modelError = describe(e);
		}
	}

	async function saveServer(event: SubmitEvent) {
		event.preventDefault();
		serverSaved = false;
		serverError = null;
		forgetTest();
		try {
			settings = await api.saveSettings({ model_server: server.trim() });
			server = settings.model_server ?? '';
			serverSaved = true;
			if (server) window.MaddyLabAndroid?.askForLocalNetwork();
		} catch (e) {
			serverError = describe(e);
		}
	}

	function forgetTest() {
		tested = null;
		testError = null;
	}

	async function testModel() {
		forgetTest();
		testing = true;
		try {
			const { provider } = await api.testModel();
			tested = `It works: ${provider} answered.`;
		} catch (e) {
			testError = describe(e);
		} finally {
			testing = false;
		}
	}

	const EMAIL_ABOUT: Record<EmailSecurity, string> = {
		starttls: 'Starts plain on port 587, then upgrades with TLS. The usual choice.',
		implicit: 'TLS from the first byte, usually port 465.',
		none: 'No encryption, allowed only for a mail sink on this machine such as MailHog.'
	};

	const SEARCH_ABOUT: Record<SearchBackend, string> = {
		duckduckgo: 'Needs no setup. DuckDuckGo sometimes refuses automated searches; MaddyLab says so when it does.',
		searxng: 'A search engine you run yourself, free and private. Turn on JSON results in its settings.yml.',
		brave: 'Brave Search API, with your key. Its free plan covers a few thousand searches a month.',
		tavily: 'Tavily, a search API made for research tools, with your key.',
		exa: 'Exa, a search API that is good at finding papers and long articles, with your key.'
	};
	const KEY_FOR: Partial<Record<SearchBackend, string>> = {
		brave: 'BRAVE_SEARCH_API_KEY',
		tavily: 'TAVILY_API_KEY',
		exa: 'EXA_API_KEY'
	};
	const searchKey = $derived(settings?.search_keys.find((k) => k.key_env === KEY_FOR[backend]));

	async function saveSearch(event: SubmitEvent) {
		event.preventDefault();
		searchSaved = false;
		searchError = null;
		try {
			settings = await api.saveSettings({ search: { backend, searxng_url: searxng.trim() || undefined } });
			searchSaved = true;
		} catch (e) {
			searchError = describe(e);
		}
	}

	const emailChanged = $derived(
		settings !== null &&
			(emailHost.trim() !== (settings.email?.host ?? '') ||
				emailPort !== (settings.email?.port ?? 587) ||
				emailSecurity !== (settings.email?.security ?? 'starttls') ||
				emailUsername.trim() !== (settings.email?.username ?? '') ||
				emailPassword.trim() !== '' ||
				emailFrom.trim() !== (settings.email?.from ?? '') ||
				emailReplyTo.trim() !== (settings.email?.reply_to ?? ''))
	);

	async function saveEmail(event: SubmitEvent) {
		event.preventDefault();
		emailSaved = false;
		emailError = null;
		emailTested = null;
		try {
			settings = await api.saveSettings({
				email: {
					host: emailHost.trim(),
					port: emailPort,
					security: emailSecurity,
					username: emailUsername.trim(),
					password: emailPassword.trim(),
					from: emailFrom.trim(),
					reply_to: emailReplyTo.trim()
				}
			});
			emailPassword = '';
			emailSaved = true;
			if (settings.email) {
				emailHost = settings.email.host;
				emailPort = settings.email.port;
				emailSecurity = settings.email.security;
				emailUsername = settings.email.username;
				emailFrom = settings.email.from;
				emailReplyTo = settings.email.reply_to ?? '';
			}
		} catch (e) {
			emailError = describe(e);
		}
	}

	async function testEmail() {
		emailSaved = false;
		emailError = null;
		emailTested = null;
		emailTesting = true;
		try {
			const { to } = await api.testEmail();
			emailTested = `Sent a test message to ${to}.`;
		} catch (e) {
			emailError = describe(e);
		} finally {
			emailTesting = false;
		}
	}

	async function clearEmail() {
		emailSaved = false;
		emailError = null;
		emailTested = null;
		try {
			settings = await api.saveSettings({ email: { host: '', from: '' } });
			emailHost = '';
			emailPort = 587;
			emailSecurity = 'starttls';
			emailUsername = '';
			emailPassword = '';
			emailFrom = '';
			emailReplyTo = '';
			digestTo = '';
			digestCadence = 'daily';
			emailSaved = true;
		} catch (e) {
			emailError = describe(e);
		}
	}

	const digestChanged = $derived(
		settings !== null &&
			(digestTo.trim() !== (settings.digest?.to ?? '') ||
				digestCadence !== (settings.digest?.cadence ?? 'daily'))
	);

	async function saveDigest(event: SubmitEvent) {
		event.preventDefault();
		digestSaved = false;
		digestError = null;
		try {
			settings = await api.saveSettings({
				digest: { to: digestTo.trim(), cadence: digestCadence }
			});
			digestTo = settings.digest?.to ?? '';
			digestCadence = settings.digest?.cadence ?? 'daily';
			digestSaved = true;
		} catch (e) {
			digestError = describe(e);
		}
	}

	async function clearDigest() {
		digestSaved = false;
		digestError = null;
		try {
			settings = await api.saveSettings({ digest: { to: '' } });
			digestTo = '';
			digestCadence = 'daily';
			digestSaved = true;
		} catch (e) {
			digestError = describe(e);
		}
	}

	async function connectGoogle() {
		googleBusy = true;
		googleError = null;
		googleNote = null;
		const before = settings?.google ?? null;
		try {
			const { url } = await api.googleStart();
			const popup = window.open(url, 'maddylab-google', 'width=520,height=680');
			if (!popup) {
				googleError = 'Your browser blocked the Google sign-in window. Allow pop-ups for this site and try again.';
				return;
			}
			const started = Date.now();
			clearInterval(googleWatch);
			googleWatch = setInterval(async () => {
				if (popup.closed || Date.now() - started > 300_000) {
					clearInterval(googleWatch);
					return;
				}
				try {
					const next = await api.settings();
					const google = next.google;
					// A finished sign-in leaves a fresh token or a different account.
					const changed =
						google?.connected === true &&
						(google.expires_at !== (before?.expires_at ?? null) || google.account !== (before?.account ?? null));
					if (!changed) return;
					settings = next;
					googleNote = google.account ? `Connected as ${google.account}.` : 'Connected.';
					clearInterval(googleWatch);
					popup.close();
				} catch {
					// The popup is midway through the redirect; try again.
				}
			}, 1500);
		} catch (e) {
			googleError = describe(e);
		} finally {
			googleBusy = false;
		}
	}

	async function disconnectGoogle() {
		googleBusy = true;
		googleError = null;
		googleNote = null;
		try {
			settings = await api.disconnectGoogle();
			googleNote = 'Disconnected. MaddyLab will forget the tokens; your Google account keeps its access until you remove it at myaccount.google.com/permissions.';
		} catch (e) {
			googleError = describe(e);
		} finally {
			googleBusy = false;
		}
	}

	async function edit(env: string) {
		editing = env;
		key = '';
		keyError = null;
		await tick();
		document.getElementById(`key-${env}`)?.focus();
	}

	async function saveKey(event: SubmitEvent, env: string) {
		event.preventDefault();
		forgetTest();
		try {
			settings = await api.saveSettings({ keys: { [env]: key.trim() } });
			editing = null;
			key = '';
		} catch (e) {
			keyError = describe(e);
		}
	}

	async function removeKey(env: string) {
		forgetTest();
		try {
			settings = await api.saveSettings({ keys: { [env]: '' } });
		} catch (e) {
			error = describe(e);
		}
	}
</script>

{#snippet keyRow(provider: Provider)}
	<li>
		<div class="row">
			<span class="name">{provider.name}</span>
			<span class="status" class:ready={provider.has_key}>{status(provider)}</span>
			{#if editing !== provider.key_env}
				<span class="row-actions">
					<button class="action" onclick={() => edit(provider.key_env)}>
						{provider.has_key ? 'Replace key' : 'Add key'}
					</button>
					{#if provider.saved}
						<button class="action quiet" onclick={() => removeKey(provider.key_env)}>Remove</button>
					{/if}
				</span>
			{/if}
		</div>
		{#if editing === provider.key_env}
			<form class="inline key" onsubmit={(e) => saveKey(e, provider.key_env)}>
				<label class="visually-hidden" for="key-{provider.key_env}">{provider.name} API key</label>
				<input
					id="key-{provider.key_env}"
					type="password"
					autocomplete="off"
					placeholder={provider.key_env}
					bind:value={key}
					required
					onkeydown={(e) => e.key === 'Escape' && (editing = null)}
				/>
				<button class="btn btn-primary btn-sm" disabled={!key.trim()}>Save key</button>
				<button type="button" class="action quiet" onclick={() => (editing = null)}>Cancel</button>
			</form>
			{#if keyError}<p class="problem" role="alert">{keyError}</p>{/if}
		{/if}
	</li>
{/snippet}

<svelte:head><title>Settings · MaddyLab</title></svelte:head>

<div class="page">
	<nav class="back"><a href="/">Notebooks</a></nav>
	<h1>Settings</h1>

	{#if error}
		<p class="problem" role="alert">{error}</p>
	{/if}
	{#if settings}
		<div class="layout">
			<nav class="index" aria-label="Settings sections">
				<ol>
					<li>
						<a href="#model" class:on={atModule === 'model'} aria-current={atModule === 'model' ? 'location' : undefined}>Model</a>
						<ol>
							<li><a href="#answers" class:on={atBlock === 'answers'} aria-current={atBlock === 'answers' ? 'location' : undefined}>Answers</a></li>
							<li><a href="#profiles" class:on={atBlock === 'profiles'} aria-current={atBlock === 'profiles' ? 'location' : undefined}>Saved profiles</a></li>
							<li><a href="#server" class:on={atBlock === 'server'} aria-current={atBlock === 'server' ? 'location' : undefined}>Your own server</a></li>
						</ol>
					</li>
					<li>
						<a href="#sources" class:on={atModule === 'sources'} aria-current={atModule === 'sources' ? 'location' : undefined}>Sources</a>
						<ol>
							<li><a href="#search" class:on={atBlock === 'search'} aria-current={atBlock === 'search' ? 'location' : undefined}>Web search</a></li>
							<li><a href="#ocr" class:on={atBlock === 'ocr'} aria-current={atBlock === 'ocr' ? 'location' : undefined}>Scanned PDFs</a></li>
							<li><a href="#google" class:on={atBlock === 'google'} aria-current={atBlock === 'google' ? 'location' : undefined}>Google Drive</a></li>
						</ol>
					</li>
					<li>
						<a href="#delivery" class:on={atModule === 'delivery'} aria-current={atModule === 'delivery' ? 'location' : undefined}>Delivery</a>
						<ol>
							<li><a href="#email" class:on={atBlock === 'email'} aria-current={atBlock === 'email' ? 'location' : undefined}>Email</a></li>
							<li><a href="#digest" class:on={atBlock === 'digest'} aria-current={atBlock === 'digest' ? 'location' : undefined}>Digest</a></li>
							<li><a href="#notifications" class:on={atBlock === 'notifications'} aria-current={atBlock === 'notifications' ? 'location' : undefined}>Notifications</a></li>
						</ol>
					</li>
					<li>
						<a href="#keys" class:on={atModule === 'keys'} aria-current={atModule === 'keys' ? 'location' : undefined}>API keys</a>
					</li>
				</ol>
			</nav>

			<div class="modules">
				<section class="module" id="model" aria-labelledby="model-heading">
					<h2 id="model-heading">Model</h2>

					<div class="block" id="answers">
						<h3>Answers</h3>
						<form class="model" onsubmit={saveModel}>
							<label for="chat-model">Model for answers</label>
							<div class="inline">
								<input
									id="chat-model"
									bind:value={model}
									placeholder={settings.default_model}
									aria-describedby="model-hint"
									autocapitalize="none"
									autocorrect="off"
									spellcheck="false"
									oninput={() => {
										modelSaved = false;
										forgetTest();
									}}
								/>
								<button type="button" class="action" onclick={() => openBrowser('chat')}>
									{browsingFor === 'chat' ? 'Close list' : 'Browse models'}
								</button>
								<button class="btn btn-primary" disabled={!modelChanged}>Save</button>
							</div>
							<p class="hint" id="model-hint">
								Use the name the provider gives the model. MaddyLab picks the provider from the name; to choose one
								yourself, put it in front, as in <code>groq::model-name</code>. Leave it empty for {settings.default_model}.
							</p>

							<div class="sub-field">
								<label for="helper-model">Helper model (optional)</label>
								<div class="inline">
									<input
										id="helper-model"
										bind:value={helperModel}
										placeholder="Same as model for answers"
										autocapitalize="none"
										autocorrect="off"
										spellcheck="false"
										oninput={() => {
											modelSaved = false;
											forgetTest();
										}}
									/>
									<button type="button" class="action" onclick={() => openBrowser('helper')}>
										{browsingFor === 'helper' ? 'Close list' : 'Browse'}
									</button>
								</div>
								<p class="hint">
									A fast, lightweight model for translating search queries, Deep search outlines, and web research queries.
								</p>
							</div>

							{#if browsingFor}
								<!-- Opening the list for the other field starts it afresh. -->
								{#key browsingFor}
									<ModelBrowser {providers} server={settings.model_server} bind:provider={browseProvider} onpick={pickModel} />
								{/key}
							{/if}

							<div class="thinking-choice">
								<Choice
									legend="Thinking"
									name="thinking"
									options={[
										{ value: 'default', label: 'Default' },
										{ value: 'off', label: 'Off' },
										{ value: 'low', label: 'Low' },
										{ value: 'medium', label: 'Medium' },
										{ value: 'high', label: 'High' }
									]}
									bind:value={thinking}
								/>
								<p class="hint">{THINKING_ABOUT[thinking]}</p>
							</div>
							{#if modelSaved && !modelChanged}<p class="hint" role="status">Saved. New questions use {settings.chat_model}.</p>{/if}
							{#if modelError}<p class="problem" role="alert">{modelError}</p>{/if}
							<p class="test">
								<button
									type="button"
									class="action"
									disabled={testing || modelChanged}
									onclick={testModel}
								>
									{testing ? 'Testing…' : 'Test model and key'}
								</button>
								<span class="hint">Sends one short message, which can cost a tiny amount.</span>
							</p>
							{#if tested && !modelChanged}<p class="hint" role="status">{tested}</p>{/if}
							{#if testError && !modelChanged}<p class="problem" role="alert">{testError}</p>{/if}
						</form>
					</div>

					<div class="block" id="profiles">
						<ModelProfiles {settings} {model} {thinking} onsaved={(next) => (settings = next)} onuse={useProfile} />
					</div>

					<div class="block" id="server">
						<h3>Your own server</h3>
						<form class="model" onsubmit={saveServer}>
							<label for="model-server">Server address</label>
							<div class="inline">
								<input
									id="model-server"
									bind:value={server}
									placeholder="http://192.168.1.20:11434"
									aria-describedby="server-hint"
									inputmode="url"
									autocapitalize="none"
									autocorrect="off"
									spellcheck="false"
									oninput={() => (serverSaved = false)}
								/>
								<button class="btn btn-primary" disabled={server.trim() === (settings.model_server ?? '')}>Save</button>
							</div>
							<p class="hint" id="server-hint">
								Ollama on another computer, LM Studio, llama.cpp, or any server with an OpenAI-compatible API. The models that
								would go to Ollama on this device go there instead: names no cloud provider uses, and any name with
								<code>ollama::</code> in front. Leave it empty to use Ollama here.
							</p>
							{#if serverSaved}<p class="hint" role="status">Saved.</p>{/if}
							{#if serverError}<p class="problem" role="alert">{serverError}</p>{/if}
						</form>
					</div>
				</section>

				<section class="module" id="sources" aria-labelledby="sources-heading">
					<h2 id="sources-heading">Sources</h2>

					<div class="block" id="search">
						<h3>Web search</h3>
						<p class="hint">Used by Find sources on the web, in Add sources.</p>
						<form class="model" onsubmit={saveSearch}>
							<Choice
								legend="Search with"
								name="search-backend"
								options={[
									{ value: 'duckduckgo', label: 'DuckDuckGo' },
									{ value: 'searxng', label: 'SearXNG' },
									{ value: 'brave', label: 'Brave' },
									{ value: 'tavily', label: 'Tavily' },
									{ value: 'exa', label: 'Exa' }
								]}
								bind:value={backend}
							/>
							<p class="hint">{SEARCH_ABOUT[backend]}</p>
							{#if backend === 'searxng'}
								<label for="searxng-url">SearXNG address</label>
								<input id="searxng-url" type="url" bind:value={searxng} placeholder="http://localhost:8888" />
							{/if}
							<p><button class="btn btn-primary">Save</button></p>
							{#if searchSaved}<p class="hint" role="status">Saved.</p>{/if}
							{#if searchError}<p class="problem" role="alert">{searchError}</p>{/if}
						</form>
						{#if searchKey}
							<ul class="providers">{@render keyRow(searchKey)}</ul>
						{/if}
					</div>

					<div class="block" id="ocr">
						<h3>Scanned PDFs (OCR)</h3>
						<OcrScriptForm
							{settings}
							onsaved={(next) => {
								settings = next;
								forgetTest();
							}}
						/>
					</div>

					<div class="block" id="google">
						<h3>Google Drive</h3>
						<p class="hint">
							Add Google Docs as sources: search your Drive, or paste a Docs link, in Add sources. MaddyLab reads Docs as
							Markdown and saves that with the source, so the notebook keeps working offline.
						</p>
						<ul class="providers">
							<li>
								<div class="row">
									<span class="name">Google account</span>
									<span class="status" class:ready={settings.google?.connected}>
										{#if settings.google?.connected}
											Connected{settings.google.account ? ` as ${settings.google.account}` : ''}
										{:else}
											Not connected
										{/if}
									</span>
									<span class="row-actions">
										{#if settings.google?.connected}
											<button class="action" disabled={googleBusy} onclick={connectGoogle}>Reconnect</button>
											<button class="action quiet" disabled={googleBusy} onclick={disconnectGoogle}>Disconnect</button>
										{:else}
											<button class="action" disabled={googleBusy} onclick={connectGoogle}>Connect</button>
										{/if}
									</span>
								</div>
							</li>
						</ul>
						<p class="hint">
							Connecting needs an OAuth client from your own Google Cloud project: put its client id and secret in
							<code>settings.toml</code>, then connect here. The tokens stay on this computer.
						</p>
						{#if googleNote}<p class="hint" role="status">{googleNote}</p>{/if}
						{#if googleError}<p class="problem" role="alert">{googleError}</p>{/if}
					</div>
				</section>

				<section class="module" id="delivery" aria-labelledby="delivery-heading">
					<h2 id="delivery-heading">Delivery</h2>

					<div class="block" id="email">
						<h3>Email</h3>
						<p class="hint">
							Send a saved chat or note to someone. MaddyLab talks to your own SMTP server; the password stays on this
							computer and is never sent back to this page.
						</p>
						<form class="model" onsubmit={saveEmail}>
							<div class="inline">
								<div class="field grow">
									<label for="email-host">SMTP server</label>
									<input
										id="email-host"
										bind:value={emailHost}
										placeholder="smtp.example.org"
										autocapitalize="none"
										autocorrect="off"
										spellcheck="false"
										oninput={() => (emailSaved = false)}
									/>
								</div>
								<div class="field port">
									<label for="email-port">Port</label>
									<input id="email-port" type="number" min="1" max="65535" bind:value={emailPort} />
								</div>
							</div>
							<div class="email-security">
								<Choice
									legend="Security"
									name="email-security"
									options={[
										{ value: 'starttls', label: 'STARTTLS' },
										{ value: 'implicit', label: 'TLS' },
										{ value: 'none', label: 'None' }
									]}
									bind:value={emailSecurity}
								/>
								<p class="hint">{EMAIL_ABOUT[emailSecurity]}</p>
							</div>
							<div class="field">
								<label for="email-username">Username (optional)</label>
								<input
									id="email-username"
									bind:value={emailUsername}
									autocomplete="username"
									autocapitalize="none"
									autocorrect="off"
									spellcheck="false"
								/>
							</div>
							<div class="field">
								<label for="email-password">Password</label>
								<input
									id="email-password"
									type="password"
									bind:value={emailPassword}
									autocomplete="new-password"
									placeholder={settings.email?.has_password ? 'Saved. Leave empty to keep it.' : 'App password'}
								/>
								<p class="hint">
									An app password from your mail provider, not your everyday password. Spaces around it are ignored.
								</p>
							</div>
							<div class="field">
								<label for="email-from">From address</label>
								<input
									id="email-from"
									bind:value={emailFrom}
									placeholder="MaddyLab &lt;maddylab@example.org&gt;"
									inputmode="email"
									autocapitalize="none"
									autocorrect="off"
									spellcheck="false"
								/>
							</div>
							<div class="field">
								<label for="email-reply-to">Reply-to (optional)</label>
								<input
									id="email-reply-to"
									bind:value={emailReplyTo}
									placeholder="reader@example.org"
									inputmode="email"
									autocapitalize="none"
									autocorrect="off"
									spellcheck="false"
								/>
							</div>
							<p class="test">
								<button class="btn btn-primary" disabled={!emailChanged}>Save</button>
								<button
									type="button"
									class="action"
									disabled={emailTesting || emailChanged || !settings.email}
									onclick={testEmail}
								>
									{emailTesting ? 'Sending…' : 'Send test email'}
								</button>
								{#if settings.email}
									<button type="button" class="action quiet" onclick={clearEmail}>Remove</button>
								{/if}
							</p>
							{#if emailSaved && !emailChanged}<p class="hint" role="status">Saved.</p>{/if}
							{#if emailTested && !emailChanged}<p class="hint" role="status">{emailTested}</p>{/if}
							{#if emailError}<p class="problem" role="alert">{emailError}</p>{/if}
						</form>
					</div>

					<div class="block" id="digest">
						<h3>Digest</h3>
						<p class="hint">
							A scheduled email listing the chats and notes added since the last one. MaddyLab sends it once a day or a
							week while it is running; turning it on starts from now, so the first digest won't repeat old work.
						</p>
						<form class="model" onsubmit={saveDigest}>
							<div class="field">
								<label for="digest-to">Send to</label>
								<input
									id="digest-to"
									bind:value={digestTo}
									placeholder="reader@example.org"
									inputmode="email"
									autocapitalize="none"
									autocorrect="off"
									spellcheck="false"
									disabled={!settings.email}
									oninput={() => (digestSaved = false)}
								/>
								<p class="hint">Separate several addresses with commas or semicolons, up to five.</p>
							</div>
							<div class="email-security">
								<Choice
									legend="How often"
									name="digest-cadence"
									options={[
										{ value: 'daily', label: 'Daily' },
										{ value: 'weekly', label: 'Weekly' }
									]}
									bind:value={digestCadence}
								/>
							</div>
							<p class="test">
								<button class="btn btn-primary" disabled={!digestChanged || !settings.email}>Save</button>
								{#if settings.digest}
									<button type="button" class="action quiet" onclick={clearDigest}>Turn off</button>
								{/if}
							</p>
							{#if !settings.email}
								<p class="hint">Configure email above before turning on a digest.</p>
							{/if}
							{#if digestSaved && !digestChanged}<p class="hint" role="status">Saved.</p>{/if}
							{#if digestError}<p class="problem" role="alert">{digestError}</p>{/if}
						</form>
					</div>

					<div class="block" id="notifications">
						<h3>Notifications</h3>
						<p class="hint">
							MaddyLab shows what finished in a corner of the window. On the web it can also send a notification
							while you are in another tab; the desktop app highlights its taskbar button instead.
						</p>
						{#if !notificationsOffered}
							<p class="hint">This browser doesn't offer notifications.</p>
						{:else if notificationsAllowed === 'granted'}
							<p class="hint" role="status">Browser notifications are on.</p>
						{:else if notificationsAllowed === 'denied'}
							<p class="hint">Browser notifications are blocked in this browser's site settings.</p>
						{:else}
							<button type="button" class="btn btn-quiet btn-sm" onclick={askNotifications}>
								Allow browser notifications
							</button>
						{/if}
					</div>
				</section>

				<section class="module" id="keys" aria-labelledby="keys-heading">
					<h2 id="keys-heading">API keys</h2>
					<p class="hint">
						Keys stay on this computer, in a settings file only your user account can read. A key set as an environment
						variable works too; a key saved here takes its place.
					</p>
					<ul class="providers">
						{#each providers as provider (provider.key_env)}{@render keyRow(provider)}{/each}
					</ul>
				</section>
			</div>
		</div>
	{:else if !error}
		<p class="hint">Loading settings…</p>
	{/if}
</div>

<style>
	.page {
		width: min(100% - 2.5rem, 66rem);
		margin: 0 auto;
		padding: 0 0 6rem;
	}
	.back {
		margin-bottom: 2.5rem;
		padding: 1.1rem 0 0.9rem;
		border-bottom: 1px solid var(--line);
		font-size: var(--t-xs);
		font-style: italic;
	}
	.back a {
		color: var(--ink-2);
		text-decoration: none;
		transition: color var(--dur) var(--ease);
	}
	.back a::before {
		content: '‹ ';
	}
	.back a:hover {
		color: var(--ink);
	}
	h1 {
		margin: 0 0 2rem;
		font-size: var(--t-display);
		font-weight: 500;
		font-variation-settings: 'opsz' 72;
		line-height: 1.08;
		letter-spacing: -0.02em;
		text-wrap: balance;
	}
	.layout {
		display: grid;
		grid-template-columns: 12rem minmax(0, 1fr);
		column-gap: 4rem;
		align-items: start;
	}
	.modules {
		max-width: 48rem;
	}
	.index {
		position: sticky;
		top: 1.5rem;
		font-size: var(--t-xs);
	}
	.index ol {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.index ol ol {
		margin: 0.3rem 0 0 0.85rem;
	}
	.index li + li {
		margin-top: 0.2rem;
	}
	.index > ol > li + li {
		margin-top: 1.2rem;
	}
	.index a {
		display: block;
		margin-left: -0.55rem;
		padding: 0.3rem 0.55rem;
		border-radius: var(--r-sm);
		color: var(--ink-2);
		text-decoration: none;
		transition:
			background-color var(--dur) var(--ease),
			color var(--dur) var(--ease);
	}
	.index a:hover,
	.index a:focus-visible {
		background: var(--hover);
		color: var(--ink);
	}
	.index a.on {
		background: var(--highlight);
		color: var(--ink);
		text-decoration: none;
	}
	.index > ol > li > a {
		color: var(--ink);
		font-weight: 600;
	}
	.index ol ol a {
		font-style: italic;
	}
	.module > h2 {
		margin: 0 0 1.5rem;
		font-size: var(--t-xxl);
		font-style: italic;
		font-weight: 400;
		font-variation-settings: 'opsz' 60;
		letter-spacing: -0.01em;
	}
	.module + .module {
		margin-top: 4rem;
		padding-top: 3rem;
		border-top: 1px solid var(--line);
	}
	.module,
	.block {
		scroll-margin-top: 1.5rem;
	}
	.block {
		padding: 1.5rem;
		border: 1px solid var(--line);
		border-radius: var(--r-md);
		background: var(--raised);
		box-shadow: var(--shadow-1);
	}
	.block + .block {
		margin-top: 0.85rem;
	}
	h3 {
		margin: 0 0 0.75rem;
		font-size: var(--t-m);
		font-style: italic;
		font-weight: 400;
	}
	label {
		display: block;
		margin-bottom: 0.4rem;
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
	.inline {
		display: flex;
		gap: 0.5rem;
		align-items: center;
	}
	input {
		flex: 1;
		min-width: 0;
		height: var(--control-h);
		padding: 0 0.75rem;
		border: 1px solid var(--edge);
		border-radius: var(--r-sm);
		background: var(--sunken);
		transition:
			border-color var(--dur) var(--ease),
			box-shadow var(--dur) var(--ease);
	}
	input:focus {
		outline: none;
		border-color: var(--rubric);
		box-shadow: 0 0 0 3px color-mix(in srgb, var(--rubric) 16%, transparent);
	}
	.hint {
		margin: 0.6rem 0 0;
		font-size: var(--t-xs);
		font-style: italic;
		line-height: 1.5;
		color: var(--ink-2);
	}
	.hint + form {
		margin-top: 1rem;
	}
	code {
		font-family: var(--mono);
		font-size: 0.9em;
	}
	.problem {
		margin: 0.6rem 0 0;
		color: var(--danger);
	}
	.providers {
		display: grid;
		gap: 0.4rem;
		margin: 1.25rem 0 0;
		padding: 0;
		list-style: none;
	}
	.providers li {
		padding: 0.65rem 0.85rem;
		border: 1px solid var(--line);
		border-radius: var(--r-sm);
		background: var(--sunken);
		transition: border-color var(--dur) var(--ease);
	}
	.providers li:hover {
		border-color: var(--line-strong);
	}
	.row {
		display: flex;
		gap: 1rem;
		align-items: center;
	}
	.name {
		font-weight: 600;
	}
	.status {
		font-size: var(--t-xs);
		font-style: italic;
		color: var(--ink-2);
	}
	.status.ready {
		color: var(--ink);
		font-style: normal;
	}
	.status.ready::before {
		content: '';
		display: inline-block;
		width: 0.45rem;
		height: 0.45rem;
		margin-right: 0.45rem;
		border-radius: 50%;
		background: var(--rubric);
		vertical-align: 0.08em;
	}
	.row-actions {
		display: flex;
		gap: 1.25rem;
		align-items: center;
		margin-left: auto;
	}
	.action {
		padding: 0;
		border: 0;
		background: none;
		color: var(--rubric);
		font-size: var(--t-xs);
		font-weight: 600;
		cursor: pointer;
		transition: color var(--dur) var(--ease);
	}
	.action:hover:not(:disabled) {
		color: color-mix(in srgb, var(--rubric) 80%, var(--ink));
		text-decoration: underline;
		text-underline-offset: 0.2em;
	}
	.action.quiet {
		color: var(--ink-2);
		font-weight: 400;
	}
	.action.quiet:hover:not(:disabled) {
		color: var(--ink);
	}
	.action:disabled {
		color: var(--ink-2);
		cursor: default;
	}
	.thinking-choice {
		margin-top: 1rem;
	}
	.test {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 0.75rem;
		align-items: center;
		margin: 0.75rem 0 0;
	}
	.test .hint {
		margin: 0;
	}
	.key {
		margin-top: 0.6rem;
	}
	.sub-field {
		margin-top: 1rem;
	}
	.field {
		margin-top: 1.1rem;
	}
	.inline .field {
		margin-top: 0;
	}
	.grow {
		flex: 1;
		min-width: 0;
	}
	.port {
		flex: 0 0 6rem;
	}
	.email-security {
		margin-top: 1.1rem;
	}
	@media (pointer: coarse) {
		.action {
			padding: 0.35rem 0;
		}
	}
	@media (max-width: 58rem) {
		.layout {
			grid-template-columns: minmax(0, 1fr);
		}
		.index {
			display: none;
		}
	}
	@media (max-width: 40rem) {
		.block {
			padding: 1.15rem;
		}
		.row {
			flex-wrap: wrap;
		}
		.row-actions {
			margin-left: 0;
		}
	}
</style>
