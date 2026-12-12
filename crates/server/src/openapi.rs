//! The OpenAPI 3.1 document for the mobile API. It is written by hand so the
//! stable routes, their shapes and the SSE events stay in one readable place;
//! annotating every handler would touch every module and drift silently.

use axum::Json;
use serde_json::{Value, json};

/// `GET /api/v1/openapi.json`. The document holds no secret: keys, passwords
/// and tokens are never described, so it is served without the token.
pub(crate) async fn document() -> Json<Value> {
    Json(document_value())
}

fn document_value() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "MaddyLab API",
            "version": "1.0.0",
            "description": "Local-first notebooks, sources and answers. The routes listed here are the \
                stable mobile API: notebook reads, the one-shot and streamed answer endpoints, sync, \
                summary, recent activity, import and export. Other routes (settings, source ingestion, \
                studio, Google sign-in and email) are internal and may change between releases."
        },
        "servers": [{ "url": "/api/v1" }],
        "security": [
            { "bearerAuth": [] },
            { "sessionCookie": [] }
        ],
        "tags": [
            { "name": "auth", "description": "Sign in and session cookies." },
            { "name": "notebooks", "description": "Notebooks and their contents." },
            { "name": "answers", "description": "Questions, one-shot answers and streamed answers." },
            { "name": "sync", "description": "Change tracking for a mobile client." },
            { "name": "transfer", "description": "Notebook archive import and export." },
            { "name": "notifications", "description": "Work that finished in the background." }
        ],
        "paths": paths(),
        "components": components(),
        "x-internal-routes": [
            "/settings",
            "/settings/test",
            "/settings/email/test",
            "/settings/models",
            "/settings/google/start",
            "/settings/google/disconnect",
            "/settings/google/callback",
            "/search",
            "/notebooks/{slug}/search",
            "/notebooks/{slug}/sources",
            "/notebooks/{slug}/sources/file",
            "/notebooks/{slug}/sources/url",
            "/notebooks/{slug}/sources/gdoc",
            "/notebooks/{slug}/sources/text",
            "/notebooks/{slug}/images",
            "/notebooks/{slug}/images/search",
            "/notebooks/{slug}/chats",
            "/notebooks/{slug}/guide",
            "/notebooks/{slug}/notes",
            "/notebooks/{slug}/reports",
            "/notebooks/{slug}/research",
            "/notebooks/{slug}/studio"
        ]
    })
}

/// A route without the token: `/login` mints the cookie and the document
/// itself is public. Every other documented operation inherits the global
/// bearer/cookie requirement.
fn public(mut operation: Value) -> Value {
    if let Some(object) = operation.as_object_mut() {
        object.insert("security".into(), json!([]));
    }
    operation
}

fn error(description: &str) -> Value {
    json!({
        "description": description,
        "content": {
            "application/json": {
                "schema": { "$ref": "#/components/schemas/Error" }
            }
        }
    })
}

fn json_body(schema: &str) -> Value {
    json!({
        "required": true,
        "content": {
            "application/json": {
                "schema": { "$ref": format!("#/components/schemas/{schema}") }
            }
        }
    })
}

fn ok(schema: &str, description: &str) -> Value {
    json!({
        "description": description,
        "content": {
            "application/json": {
                "schema": { "$ref": format!("#/components/schemas/{schema}") }
            }
        }
    })
}

fn no_content(description: &str) -> Value {
    json!({ "description": description })
}

fn slug_param() -> Value {
    json!({
        "name": "slug",
        "in": "path",
        "required": true,
        "schema": { "type": "string" },
        "description": "The notebook folder name inside the library."
    })
}

fn paths() -> Value {
    let mut paths = json!({
        "/login": {
            "post": public(json!({
                "tags": ["auth"],
                "operationId": "signIn",
                "summary": "Trade the access token for a session cookie",
                "description": "Sets `maddylab_session`, valid for 30 days, `Path=/api`, \
                    `HttpOnly`, `SameSite=Strict`, and `Secure` when the request says \
                    `x-forwarded-proto: https`. The bearer token keeps working alongside it. \
                    Wrong passwords wait a second, so guessing is rate-limited.",
                "requestBody": json_body("Login"),
                "responses": {
                    "204": no_content("Signed in; the cookie is in `Set-Cookie`."),
                    "401": error("Wrong password."),
                    "429": error("Another sign-in is being checked; try again.")
                }
            }))
        },
        "/notifications": {
            "get": {
                "tags": ["notifications"],
                "operationId": "listNotifications",
                "summary": "What finished in the background",
                "description": "A bounded, in-memory feed for this server process: at most 32 \
                    notices, newest last. Pass the highest `id` already seen as `after`. Ids start \
                    again at one when the process restarts; `boot` changes with the process, so a \
                    client can tell the two apart.",
                "parameters": [
                    {
                        "name": "after",
                        "in": "query",
                        "required": false,
                        "schema": {
                            "type": "integer",
                            "format": "int64",
                            "minimum": 0,
                            "default": 0
                        }
                    }
                ],
                "responses": {
                    "200": ok("NotificationFeed", "The notices newer than `after`."),
                    "401": error("Missing or wrong access token.")
                }
            }
        },
        "/notebooks": {
            "get": {
                "tags": ["notebooks"],
                "operationId": "listNotebooks",
                "summary": "Every notebook in the library, newest first",
                "responses": {
                    "200": {
                        "description": "The library.",
                        "content": {
                            "application/json": {
                                "schema": {
                                    "type": "array",
                                    "items": { "$ref": "#/components/schemas/NotebookSummary" }
                                }
                            }
                        }
                    },
                    "401": error("Missing or wrong access token.")
                }
            },
            "post": {
                "tags": ["notebooks"],
                "operationId": "createNotebook",
                "summary": "Create an empty notebook",
                "requestBody": json_body("NewNotebook"),
                "responses": {
                    "200": ok("NotebookView", "The new notebook."),
                    "400": error("The title has no letter or digit."),
                    "401": error("Missing or wrong access token.")
                }
            }
        },
        "/notebooks/import": {
            "post": {
                "tags": ["transfer"],
                "operationId": "importNotebook",
                "summary": "Restore a notebook ZIP exported by this server",
                "description": "The archive is checked before anything is written: entries may \
                    not climb out of the notebook, be symbolic links or unpack to more than \
                    200 MB, and it must contain `notebook.toml`. The restored notebook is moved \
                    under the first free slug, so an existing notebook is never overwritten. \
                    The index is rebuilt on first open.",
                "requestBody": {
                    "required": true,
                    "content": {
                        "multipart/form-data": {
                            "schema": {
                                "type": "object",
                                "required": ["file"],
                                "properties": {
                                    "file": {
                                        "type": "string",
                                        "format": "binary",
                                        "description": "The notebook ZIP."
                                    }
                                }
                            }
                        }
                    }
                },
                "responses": {
                    "200": ok("NotebookView", "The restored notebook."),
                    "400": error("Not a readable notebook archive, or it was unsafe."),
                    "401": error("Missing or wrong access token."),
                    "413": error("The upload is larger than 200 MB.")
                }
            }
        }
    });
    merge(&mut paths, notebook_paths());
    merge(&mut paths, answer_paths());
    merge(&mut paths, sync_paths());
    merge(&mut paths, transfer_paths());
    paths
}

fn merge(target: &mut Value, extra: Value) {
    let (Some(target), Some(extra)) = (target.as_object_mut(), extra.as_object()) else {
        return;
    };
    target.extend(extra.iter().map(|(k, v)| (k.clone(), v.clone())));
}

fn answer_paths() -> Value {
    json!({
        "/notebooks/{slug}/ask": {
            "parameters": [slug_param()],
            "post": {
                "tags": ["answers"],
                "operationId": "askQuestionStream",
                "summary": "Ask and stream the answer as server-sent events",
                "description": "The response is `text/event-stream`. Each event is a line \
                    `event: <name>` followed by `data: <JSON>`, then a blank line. Events are \
                    `passages`, `text`, `cite`, `thinking`, and finally `done`; on failure an \
                    `error` event carries `{error}` instead of `done`. `passages` and `done` \
                    use the same shapes as the one-shot endpoint.",
                "requestBody": json_body("Question"),
                "responses": {
                    "200": {
                        "description": "The answer as it is produced.",
                        "content": {
                            "text/event-stream": {
                                "schema": { "type": "string" }
                            }
                        },
                        "x-sse-events": [
                            { "name": "passages", "data": { "$ref": "#/components/schemas/Passages" } },
                            { "name": "text", "data": { "type": "string" } },
                            { "name": "cite", "data": { "$ref": "#/components/schemas/Citation" } },
                            { "name": "thinking", "data": { "type": "string" } },
                            { "name": "done", "data": { "$ref": "#/components/schemas/TurnView" } },
                            { "name": "error", "data": { "$ref": "#/components/schemas/Error" } }
                        ]
                    },
                    "400": error("The question is empty."),
                    "401": error("Missing or wrong access token."),
                    "404": error("No such notebook, chat or readable text."),
                    "502": error("The model provider failed.")
                }
            }
        },
        "/notebooks/{slug}/quick-ask": {
            "parameters": [slug_param()],
            "post": {
                "tags": ["answers"],
                "operationId": "askQuestion",
                "summary": "Ask and receive the whole answer as one JSON body",
                "description": "Runs the same answer path as the streamed endpoint and returns \
                    its result once. The request body is capped at 64 KB and the answer must \
                    finish within 60 seconds; a timeout answers 504 and saves no turn.",
                "requestBody": json_body("Question"),
                "responses": {
                    "200": ok("QuickAnswer", "The answer and its citations."),
                    "400": error("The question is empty."),
                    "401": error("Missing or wrong access token."),
                    "404": error("No such notebook, chat or readable text."),
                    "502": error("The model provider failed."),
                    "504": error("The answer took longer than a minute; no turn was saved.")
                }
            }
        }
    })
}

fn sync_paths() -> Value {
    json!({
        "/notebooks/{slug}/sync": {
            "parameters": [
                slug_param(),
                {
                    "name": "since",
                    "in": "query",
                    "required": false,
                    "schema": { "type": "integer", "format": "int64", "minimum": 0, "default": 0 },
                    "description": "The `now` of the previous response; 0 reads all recorded history."
                }
            ],
            "get": {
                "tags": ["sync"],
                "operationId": "syncNotebook",
                "summary": "What changed since a watermark, including deletions",
                "description": "Reads the append-only change log, so it does not need the index. \
                    At most 500 changes are returned; when the page is full, `now` is later \
                    than every change returned and the rest is left for the next request.",
                "responses": {
                    "200": ok("SyncView", "Changes and the next watermark."),
                    "401": error("Missing or wrong access token."),
                    "404": error("No such notebook.")
                }
            }
        }
    })
}

fn transfer_paths() -> Value {
    json!({
        "/notebooks/{slug}/export": {
            "parameters": [slug_param()],
            "get": {
                "tags": ["transfer"],
                "operationId": "exportNotebook",
                "summary": "Download a portable notebook ZIP",
                "description": "Plain files plus Markdown and BibTeX exports; the derived index \
                    cache is left out. The archive can be restored with `POST /notebooks/import`.",
                "responses": {
                    "200": {
                        "description": "The notebook archive.",
                        "content": {
                            "application/zip": {
                                "schema": { "type": "string", "format": "binary" }
                            }
                        }
                    },
                    "401": error("Missing or wrong access token."),
                    "404": error("No such notebook.")
                }
            }
        }
    })
}

fn notebook_paths() -> Value {
    json!({
        "/notebooks/{slug}": {
            "parameters": [slug_param()],
            "get": {
                "tags": ["notebooks"],
                "operationId": "getNotebook",
                "summary": "One notebook and its sources",
                "responses": {
                    "200": ok("NotebookView", "The notebook."),
                    "401": error("Missing or wrong access token."),
                    "404": error("No such notebook.")
                }
            },
            "patch": {
                "tags": ["notebooks"],
                "operationId": "updateNotebook",
                "summary": "Rename a notebook or change how answers are written",
                "requestBody": json_body("NotebookUpdate"),
                "responses": {
                    "200": ok("NotebookView", "The updated notebook."),
                    "400": error("An empty title or an overlong custom style."),
                    "401": error("Missing or wrong access token."),
                    "404": error("No such notebook.")
                }
            },
            "delete": {
                "tags": ["notebooks"],
                "operationId": "deleteNotebook",
                "summary": "Move a notebook to the library's trash folder",
                "responses": {
                    "204": no_content("Deleted."),
                    "401": error("Missing or wrong access token."),
                    "404": error("No such notebook.")
                }
            }
        },
        "/notebooks/{slug}/summary": {
            "parameters": [slug_param()],
            "get": {
                "tags": ["notebooks"],
                "operationId": "notebookSummary",
                "summary": "Counts and the last change time, without the sources",
                "responses": {
                    "200": ok("NotebookFacts", "The counts."),
                    "401": error("Missing or wrong access token."),
                    "404": error("No such notebook.")
                }
            }
        },
        "/notebooks/{slug}/recent": {
            "parameters": [slug_param()],
            "get": {
                "tags": ["notebooks"],
                "operationId": "recentActivity",
                "summary": "The five newest conversations and three newest notes",
                "responses": {
                    "200": ok("RecentView", "Recent items, without turns or bodies."),
                    "401": error("Missing or wrong access token."),
                    "404": error("No such notebook.")
                }
            }
        }
    })
}

fn components() -> Value {
    json!({
        "securitySchemes": {
            "bearerAuth": {
                "type": "http",
                "scheme": "bearer",
                "description": "The access token printed when the server starts."
            },
            "sessionCookie": {
                "type": "apiKey",
                "in": "cookie",
                "name": "maddylab_session",
                "description": "Set by `POST /login`; 30 days, `Path=/api`, `HttpOnly`, \
                    `SameSite=Strict`, `Secure` behind an HTTPS proxy."
            }
        },
        "schemas": schemas()
    })
}

fn schemas() -> Value {
    let mut schemas = json!({
        "Error": {
            "type": "object",
            "required": ["error"],
            "properties": { "error": { "type": "string" } }
        },
        "Login": {
            "type": "object",
            "required": ["password"],
            "properties": {
                "password": { "type": "string", "description": "The access token." }
            }
        },
        "NewNotebook": {
            "type": "object",
            "required": ["title"],
            "properties": { "title": { "type": "string", "minLength": 1 } }
        },
        "NotebookUpdate": {
            "type": "object",
            "properties": {
                "title": { "type": "string", "minLength": 1 },
                "chat": { "$ref": "#/components/schemas/ChatStyle" }
            }
        },
        "ChatStyle": {
            "type": "object",
            "properties": {
                "goal": { "type": "string", "enum": ["default", "tutor", "custom"] },
                "custom": { "type": "string", "maxLength": 10000 },
                "length": { "type": "string", "enum": ["shorter", "default", "longer"] },
                "model": { "type": "string" },
                "thinking": { "type": "string" }
            }
        },
        "Spine": {
            "type": "object",
            "required": ["letter", "color"],
            "properties": {
                "letter": { "type": "string" },
                "color": { "type": "integer", "minimum": 0, "maximum": 255 }
            }
        },
        "NotebookSummary": {
            "type": "object",
            "required": ["slug", "title", "sources", "updated"],
            "properties": {
                "slug": { "type": "string" },
                "title": { "type": "string" },
                "sources": {
                    "type": "array",
                    "items": { "$ref": "#/components/schemas/Spine" }
                },
                "updated": { "type": "integer", "format": "int64", "description": "Unix seconds." }
            }
        },
        "SourceView": {
            "type": "object",
            "required": ["id", "title", "kind", "letter", "color", "chunks", "excluded"],
            "properties": {
                "id": { "type": "string", "description": "First 12 hex digits of the file's SHA-256." },
                "title": { "type": "string" },
                "kind": {
                    "type": "string",
                    "enum": ["pdf", "markdown", "text", "web", "docx", "epub", "youtube", "audio"]
                },
                "letter": { "type": "string" },
                "color": { "type": "integer", "minimum": 0, "maximum": 255 },
                "url": { "type": ["string", "null"] },
                "pages": { "type": ["integer", "null"], "minimum": 0 },
                "chunks": { "type": "integer", "minimum": 0 },
                "excluded": { "type": "boolean" },
                "error": { "type": ["string", "null"] },
                "transcribing": { "type": ["object", "null"] },
                "reading": { "type": ["object", "null"] },
                "scanned": { "type": "boolean" }
            }
        },
        "NotebookView": {
            "type": "object",
            "required": ["slug", "title", "chat", "sources"],
            "properties": {
                "slug": { "type": "string" },
                "title": { "type": "string" },
                "chat": { "$ref": "#/components/schemas/ChatStyle" },
                "sources": {
                    "type": "array",
                    "items": { "$ref": "#/components/schemas/SourceView" }
                },
                "already": { "type": "array", "items": { "type": "string" } },
                "skipped": { "type": "array", "items": { "type": "string" } },
                "embedding": { "type": ["object", "null"] }
            }
        },
        "NotebookFacts": {
            "type": "object",
            "required": ["slug", "title", "source_count", "chat_count", "note_count", "updated_at"],
            "properties": {
                "slug": { "type": "string" },
                "title": { "type": "string" },
                "source_count": { "type": "integer", "minimum": 0 },
                "chat_count": { "type": "integer", "minimum": 0 },
                "note_count": { "type": "integer", "minimum": 0 },
                "updated_at": { "type": "integer", "format": "int64", "description": "Unix seconds." }
            }
        },
        "Notification": {
            "type": "object",
            "required": ["id", "title", "body", "at"],
            "properties": {
                "id": { "type": "integer", "format": "int64", "minimum": 1 },
                "title": { "type": "string" },
                "body": { "type": "string" },
                "at": { "type": "integer", "format": "int64", "description": "Unix seconds." }
            }
        },
        "NotificationFeed": {
            "type": "object",
            "required": ["boot", "latest", "notifications"],
            "properties": {
                "boot": {
                    "type": "integer",
                    "format": "int64",
                    "description": "Changes when the server process restarts."
                },
                "latest": {
                    "type": "integer",
                    "format": "int64",
                    "description": "The newest id, even when `after` filtered it out."
                },
                "notifications": {
                    "type": "array",
                    "maxItems": 32,
                    "items": { "$ref": "#/components/schemas/Notification" }
                }
            }
        }
    });
    merge(&mut schemas, read_schemas());
    merge(&mut schemas, answer_schemas());
    schemas
}

fn read_schemas() -> Value {
    json!({
        "ChatSummary": {
            "type": "object",
            "required": ["id", "title", "turns", "updated"],
            "properties": {
                "id": { "type": "string" },
                "title": { "type": "string", "description": "The conversation's first question." },
                "turns": { "type": "integer", "minimum": 0 },
                "updated": { "type": "integer", "format": "int64", "description": "Unix seconds." }
            }
        },
        "NoteSummary": {
            "type": "object",
            "required": ["id", "title", "updated"],
            "properties": {
                "id": { "type": "string" },
                "title": { "type": "string" },
                "updated": { "type": "integer", "format": "int64", "description": "Unix seconds." }
            }
        },
        "RecentView": {
            "type": "object",
            "required": ["chats", "notes"],
            "properties": {
                "chats": {
                    "type": "array",
                    "maxItems": 5,
                    "items": { "$ref": "#/components/schemas/ChatSummary" }
                },
                "notes": {
                    "type": "array",
                    "maxItems": 3,
                    "items": { "$ref": "#/components/schemas/NoteSummary" }
                }
            }
        },
        "SyncItem": {
            "type": "object",
            "required": ["id", "updated"],
            "properties": {
                "id": { "type": "string" },
                "updated": { "type": "integer", "format": "int64", "description": "Unix seconds." }
            }
        },
        "SyncChanged": {
            "type": "object",
            "required": ["sources", "chats", "notes", "studio"],
            "properties": {
                "sources": {
                    "type": "array",
                    "items": { "$ref": "#/components/schemas/SyncItem" }
                },
                "chats": {
                    "type": "array",
                    "items": { "$ref": "#/components/schemas/SyncItem" }
                },
                "notes": {
                    "type": "array",
                    "items": { "$ref": "#/components/schemas/SyncItem" }
                },
                "studio": {
                    "type": "array",
                    "items": { "$ref": "#/components/schemas/SyncItem" }
                }
            }
        },
        "SyncDeleted": {
            "type": "object",
            "required": ["kind", "id"],
            "properties": {
                "kind": { "type": "string", "enum": ["source", "chat", "note", "studio"] },
                "id": { "type": "string" }
            }
        },
        "SyncView": {
            "type": "object",
            "required": ["since", "now", "changed", "deleted"],
            "properties": {
                "since": { "type": "integer", "format": "int64", "minimum": 0 },
                "now": { "type": "integer", "format": "int64", "minimum": 0 },
                "changed": { "$ref": "#/components/schemas/SyncChanged" },
                "deleted": {
                    "type": "array",
                    "items": { "$ref": "#/components/schemas/SyncDeleted" }
                }
            }
        }
    })
}

fn answer_schemas() -> Value {
    json!({
        "Question": {
            "type": "object",
            "required": ["question"],
            "properties": {
                "question": { "type": "string", "minLength": 1 },
                "deep": { "type": "boolean", "default": false },
                "model": { "type": "string", "description": "Overrides the notebook's model." },
                "chat": { "type": "string", "description": "Conversation to continue." }
            }
        },
        "Passages": {
            "type": "object",
            "required": ["chat", "count", "sources"],
            "properties": {
                "chat": { "type": "string" },
                "count": { "type": "integer", "minimum": 0 },
                "sources": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Letters of the sources the answer draws on."
                }
            }
        },
        "Citation": {
            "type": "object",
            "required": ["label", "letter", "quote", "verified"],
            "properties": {
                "label": { "type": "string" },
                "letter": { "type": "string" },
                "source_id": { "type": ["string", "null"] },
                "page": { "type": ["integer", "null"], "minimum": 1 },
                "quote": { "type": "string" },
                "verified": { "type": "boolean" }
            }
        },
        "Timings": {
            "type": "object",
            "required": ["request_ms", "first_token_ms", "total_ms"],
            "properties": {
                "request_ms": { "type": "number" },
                "first_token_ms": { "type": ["number", "null"] },
                "total_ms": { "type": "number" }
            }
        },
        "PieceView": {
            "oneOf": [
                {
                    "type": "object",
                    "required": ["text"],
                    "properties": { "text": { "type": "string" } }
                },
                {
                    "type": "object",
                    "required": ["cite"],
                    "properties": {
                        "cite": {
                            "type": "integer",
                            "minimum": 0,
                            "description": "Index into `citations`."
                        }
                    }
                }
            ]
        },
        "TurnView": {
            "type": "object",
            "required": [
                "ts", "question", "model", "pieces", "citations", "timings", "deep", "figures"
            ],
            "properties": {
                "ts": { "type": "integer", "format": "int64", "description": "Unix seconds." },
                "question": { "type": "string" },
                "model": { "type": "string" },
                "pieces": {
                    "type": "array",
                    "items": { "$ref": "#/components/schemas/PieceView" }
                },
                "citations": {
                    "type": "array",
                    "items": { "$ref": "#/components/schemas/Citation" }
                },
                "timings": { "$ref": "#/components/schemas/Timings" },
                "deep": { "type": "boolean" },
                "figures": {
                    "type": "array",
                    "items": { "type": "object", "additionalProperties": true }
                }
            }
        },
        "QuickAnswer": {
            "type": "object",
            "required": ["chat_id", "question", "passages", "answer", "citations"],
            "properties": {
                "chat_id": { "type": "string" },
                "question": { "type": "string" },
                "passages": { "$ref": "#/components/schemas/Passages" },
                "answer": {
                    "type": "string",
                    "description": "The answer text as the `text` events stream it, citations removed."
                },
                "citations": {
                    "type": "array",
                    "items": { "$ref": "#/components/schemas/Citation" }
                }
            }
        }
    })
}
