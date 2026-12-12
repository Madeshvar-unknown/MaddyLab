# MaddyLab HTTP API

The machine-readable document is served by a running server at:

- `GET /api/v1/openapi.json` — OpenAPI 3.1
- `GET /api/openapi.json` — the same document for clients still on the unversioned prefix

Both are public (no token) because the document describes no secret. Open it in
any OpenAPI 3.1 viewer, for example `npx @redocly/cli preview-docs` or an editor
with a Swagger/OpenAPI extension.

The routes listed in the document are the stable mobile API. Settings, source
ingestion, studio, Google sign-in, email and digest routes are internal and may
change.

## Authentication

Every API route except `POST /login`, `POST /settings/google/callback` and the
OpenAPI document needs one of:

- `Authorization: Bearer <token>` — the token the server prints at startup; or
- a `maddylab_session` cookie from `POST /login` with `{"password":"<token>"}`.

The cookie lasts 30 days, is `HttpOnly`, `SameSite=Strict`, scoped to
`Path=/api`, and is `Secure` when the request arrives with
`x-forwarded-proto: https`. A wrong password waits a second, so guesses are
rate-limited.

Errors use one shape:

```json
{ "error": "No such notebook." }
```

The routes that spend money or another service's time — Drive search and
document export, image search and download, sending a chat by email, and
quick ask — are rate limited per server (one server, one token). Going too
fast answers `429 Too Many Requests` with a `Retry-After` header in seconds:

```json
{ "error": "Too many requests. Try again in 3 s." }
```

Each group has its own allowance, so a burst of image searches doesn't stop
an email. Uploading sources is not limited.

## Answering a question

One request, one JSON body, 60-second limit, 64 KB request body:

```sh
curl -s -X POST "$BASE/api/v1/notebooks/history/quick-ask" \
  -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"question":"When was the peace signed?"}'
```

```json
{
  "chat_id": "c1",
  "question": "When was the peace signed?",
  "passages": { "chat": "c1", "count": 3, "sources": ["A"] },
  "answer": "The peace was signed in 1648.",
  "citations": [
    { "label": "A0", "letter": "A", "source_id": "...", "page": 1,
      "quote": "signed in 1648", "verified": true }
  ]
}
```

`POST …/ask` takes the same `Question` body and streams `text/event-stream`.
Each event has an `event:` name and a JSON `data:` line, followed by a blank
line. The names are `passages`, `text`, `cite`, `thinking`, `done`, and `error`.
`passages` and `done` have the same shapes as the one-shot response. `text`,
`cite` and `thinking` arrive while the answer is produced.

## Mobile sync and summaries

- `GET …/notebooks/{slug}/summary` — counts and last change time.
- `GET …/notebooks/{slug}/recent` — five newest conversations, three newest notes.
- `GET …/notebooks/{slug}/sync?since=<now>` — changes since the previous
  response, including deletions, at most 500 entries. Pass the returned `now`
  back as `since`; `0` reads all recorded history.

## Backup and restore

- `GET …/notebooks/{slug}/export` — a ZIP of the notebook's plain files,
  Markdown and BibTeX. The rebuildable index cache is not included.
- `POST …/notebooks/import` — multipart `file` with such a ZIP. Entries are
  checked before anything is written (no `..`, absolute paths, symlinks or more
  than 200 MB unpacked), `notebook.toml` is required, and the notebook is moved
  under the first free slug so nothing is overwritten.
