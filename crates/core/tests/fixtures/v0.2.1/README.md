# A library written by MaddyLab 0.2.1

These are copies of the files 0.2.1 wrote, kept so [SB-061] can prove that later
releases still open, read and export them:

- `settings.toml` is the whole settings file 0.2.1 wrote, with a model profile,
  a saved provider key, a SearXNG search backend and a model server.
- `library/rust-ownership/` is a notebook folder with a web page, a Markdown
  source and a text source, plus a note, a conversation, two study sets and a
  guide.

No `.maddylab/` folder is included: the index and change log are derived and
are rebuilt on open. The sources' ids are the first 12 hex digits of the
SHA-256 of the files 0.2.1 saved; the file contents here are that text, not
the bytes that were hashed, which only matters for `notebook.toml`'s ids.

Tests: `cargo test -p maddylab-core fixture`.

[SB-061]: ../../../Tickets.md
