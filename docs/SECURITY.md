# Security checklist

Every surface that crosses a trust boundary, the code that enforces it, and the
test that proves it. Run the proofs with `cargo test --workspace`. Dependency
hygiene is `cargo deny check` (advisories, licences, bans, sources); CI runs it
in `.github/workflows/ci.yml` because this machine has no `cargo-deny` binary.

Last reviewed: 2026-12-10 (SB-060).

## Outbound fetches

Rule: a URL the reader supplies is fetched only through `web::fetch` /
`web::fetch_images` with `state.reach`. `host_allowed` is private and must not
be re-implemented. Raw `reqwest` calls are for fixed hosts only: Google OAuth
and Drive, YouTube, the configured search/image providers, and SMTP.

- Enforced in `crates/core/src/web.rs` (`fetch`, `fetch_within`, `client`,
  `host_allowed`) and used by `sources::add_url`, video sources and image
  sources (`crates/server/src/sources.rs`).
- Tests: `only_internet_addresses_count_as_public`,
  `links_off_the_internet_are_fetched_only_when_any_address_may_be`,
  `pictures_off_the_internet_come_only_from_a_local_page_s_own_host`,
  `a_picture_can_t_redirect_off_the_page_s_own_host_to_a_private_address`,
  `bodies_stop_at_their_limit`; server-side
  `links_reach_this_machine_only_when_private_links_are_allowed`.
- Known, accepted leak: image search returns third-party thumbnail URLs and the
  UI loads them directly, so the provider sees the reader's IP. Proxying them
  would add another fetch path; recorded as a risk in SB-033. This is a
  deliberate trade-off, not an oversight.

## Secrets

Rule: an OAuth refresh token, SMTP password or provider API key never appears in
`SettingsView`, an error string, a log line or the OpenAPI document.
`settings.toml` is written `0600` on Unix. The values live in the OS keychain
(`core::secrets`) where one exists; the file keeps only an empty marker naming
each stored key. A host without a keychain, or a keychain write that fails,
falls back to the `0600` file. A plaintext file from 0.2.1 migrates on first
load.

- Enforced by `settings_view` / `ProviderView` / `GoogleView` / `EmailView` in
  `crates/server/src/settings.rs`, `EmailConfig::scrubbed` in
  `crates/core/src/email.rs`, and `Settings::save_with` in
  `crates/core/src/settings.rs`.
- Tests: `settings_take_keys_but_never_send_them_back`,
  `google_client_details_are_saved_but_stay_out_of_responses`,
  `email_settings_stay_private_and_the_test_endpoint_sends_once`,
  `the_configured_password_is_scrubbed_from_errors`,
  `saved_settings_load_back_and_stay_private`,
  `a_keychain_keeps_every_secret_out_of_the_file_and_loads_it_back`,
  `a_plaintext_file_migrates_into_the_keychain_on_first_load`,
  `openapi_document_matches_handlers_and_has_no_secrets`.
- Note: the bearer token is a password for remote deployments. No route may
  echo it; `the_versioned_api_is_an_alias_of_the_original` and the cookie tests
  check that the token is not in a response cookie.

## OAuth

Rule: the consent URL asks for read access with PKCE; `state` is 256 random
bits, single-use, and expires after ten minutes. The callback is the only
unauthenticated GET besides the OpenAPI document, and it is guarded by `state`,
not a bearer header. Tokens never travel in the URL fragment or query.

- Enforced in `crates/server/src/google.rs` (`begin`/`take`, `Pendings`,
  `authorization_url`, `callback`).
- Tests: `a_started_sign_in_is_single_use_and_expires`,
  `the_consent_url_asks_only_for_read_access_and_uses_pkce`,
  `the_pkce_challenge_matches_the_rfc_7636_example`,
  `google_start_needs_a_token_and_a_callback_without_state_is_refused`,
  `only_the_documented_routes_open_without_a_token`.

## Email

Rule: CR or LF in a header is refused; recipients are split, validated against
`Mailbox` and capped; the body is capped at `BODY_MAX`; plain SMTP is allowed
only on loopback; HTML comes from the escaping exporter, never from raw
untrusted markup.

- Enforced in `crates/core/src/email.rs` (`valid_header`, `recipients`,
  `EmailConfig::validate`, `BODY_MAX`) and `export::chat_html`.
- Tests: `header_breaks_and_an_empty_host_are_refused`,
  `recipients_are_split_validated_and_capped`,
  `a_message_over_the_limit_is_refused_before_building`,
  `plain_smtp_is_only_for_loopback`,
  `the_configured_password_is_scrubbed_from_errors`,
  `chat_html_escapes_model_markup_and_links_images`,
  `a_saved_chat_is_emailed_through_the_configured_server`.

## Digests

Rule: a digest is opt-in and needs a configured SMTP server; its recipients go
through the same `Mailbox` validation and cap as a chat email, and its body
through the same `BODY_MAX`. The state file holds only mailboxes and per-
notebook watermarks in the settings folder, never credentials. The first tick
records a baseline and sends nothing; watermarks advance only after every send
succeeds, so a crash can repeat at most one digest. Errors from the SMTP server
are scrubbed like a chat email.

- Enforced in `crates/server/src/digest.rs` and the digest validation in
  `crates/server/src/settings.rs`.
- Tests: `a_digest_is_due_one_cadence_after_the_last_send`,
  `the_digest_names_only_new_chats_and_notes_with_relative_links`,
  `digest_settings_need_a_server_and_valid_recipients`,
  `a_digest_lists_new_chats_and_notes_once_a_cadence_has_passed`,
  `a_deleted_note_is_not_in_the_digest`.

## Import

Rule: an archive must contain `notebook.toml`; every entry is checked before
anything is written; names must stay inside the notebook (`..`, absolute paths,
backslashes, drive letters and empty names are refused); symlink entries are
refused; the declared and actual unpacked size are both limited. The server
unpacks into a hidden temporary folder, picks a free slug, renames into place,
and never overwrites an existing notebook.

- Enforced in `export::notebook_unzip` / `entry_name` and
  `notebooks::import_notebook` / `free_slug` / `TempImport`.
- Tests: `an_exported_notebook_unpacks_and_opens`,
  `an_archive_that_climbs_out_of_the_notebook_is_refused`,
  `an_archive_that_unpacks_to_too_much_is_refused`,
  `an_archive_without_a_notebook_file_is_refused`,
  `an_archive_holding_a_symbolic_link_is_refused`,
  `an_exported_notebook_is_imported_into_another_library` (import twice gets
  `history-2`; a non-ZIP leaves no folder behind).

## Routes

Rule: every route is registered before `require_token`, so anything added after
it is public. Only `POST /login`, `GET /settings/google/callback` and the
OpenAPI document are public by design.

- Enforced in `crates/server/src/lib.rs` (`router`, `require_token`).
- Tests: `every_protected_route_answers_401_without_the_token` sweeps every
  method on every route under both `/api` and `/api/v1` and checks the JSON
  error; `only_the_documented_routes_open_without_a_token` asserts the public
  three; `api_requires_the_token` covers a wrong token;
  `api_errors_are_json` covers the shared error shape.

## Rate limits

Rule: the routes that spend money or another service's time (Drive, image
search and download, email, quick ask) share one process-wide allowance per
class, so a leaked token cannot turn the server into an unlimited model or
search budget. Bulk source uploads are not limited.

- Enforced in `crates/server/src/throttle.rs`; each class has its own token
  bucket and a trip answers `429` with `Retry-After`.
- Tests: `costly_routes_are_throttled_per_class_and_say_when_to_retry`
  (email exhausts, image search still works, no token is 401 not 429), plus the
  bucket unit tests.

## Cookies

Rule: the sign-in cookie is `Path=/api; HttpOnly; SameSite=Strict`, with
`Secure` added when the request says `x-forwarded-proto: https` (a browser
drops a Secure cookie over plain HTTP, which would sign the reader out on every
request). A wrong password waits one second, serialized.

- Enforced in `sign_in`, `session_cookie` and `require_token` in
  `crates/server/src/lib.rs`.
- Tests: `a_sign_in_cookie_opens_the_api_without_the_token` (attributes, no
  token in the cookie, forged cookie refused, `Path` and no `Secure` on plain
  HTTP), `the_sign_in_cookie_is_secure_behind_a_proxy_that_terminates_https`,
  and the cross-mount cookie check in
  `the_versioned_api_is_an_alias_of_the_original`.

## Caching and offline

Rule: the service worker never caches a request that carries an `Authorization`
header, never caches a non-GET request, and only caches an explicit allowlist of
same-origin notebook reads. The token still arrives in the URL fragment
(`#token=…`); `api.ts` trades it for the `maddylab_session` cookie on the first
request, so cached reads carry a cookie rather than a header. Even so, no
request headers are stored as the cache key: reads are keyed by URL alone.

- Enforced in `ui/src/service-worker/index.ts`:
  - `request.headers.has('Authorization')` and `request.method !== 'GET'` bypass
    the worker before any cache decision.
  - A navigation request is fetched, and only its failure falls back to the
    precached `200.html` shell; the navigation response itself is not cached.
  - `READ` allows `/api/notebooks`, a notebook and its chats, notes, guide,
    studio sets, summary, recent, source outlines and passages only. Settings,
    search, exports, source files, images, streams and writes stay online.
  - The cache name is stamped from the built asset paths, and `activate` deletes
    older `maddylab-` caches. The browser profile can still read them, so treat
    the cache as private data; signing out of the server does not erase it.
- The token trade is in `api.ts` (`tradeForCookie`): a failed trade falls back to
  the bearer header, which the worker refuses to cache. After a successful
  sign-in the new token replaces the old one, so the next request does not trade
  a stale token.
- Tests: the offline Playwright flow loads a notebook, reloads with the
  connection dropped, and asserts the cached conversation and answer appear.
  It also walks the Cache API and fails if a cached request holds
  `Authorization`.

## Dependencies

`deny.toml` holds the licence/bans/sources policy. CI runs
`cargo deny check licenses bans sources` and `cargo deny check advisories` on
every push; the release is blocked if either fails.
