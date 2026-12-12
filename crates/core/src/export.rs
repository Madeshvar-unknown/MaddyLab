//! Exporting conversations and notebooks as portable plain files:
//! Markdown transcripts with verified citation footnotes, BibTeX source
//! bibliographies, and whole-notebook ZIP archives.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read, Seek, Write};
use std::path::Path;

use zip::CompressionMethod;
use zip::ZipArchive;
use zip::write::{SimpleFileOptions, ZipWriter};

use crate::ask::Answer;
use crate::cite::{self, Piece};
use crate::notebook::{self, Notebook, Source, SourceKind};
use crate::{Error, Result};

/// A conversation exported as GitHub-flavored Markdown with numbered citation
/// footnotes and a source bibliography at the bottom.
pub fn chat_markdown(nb: &Notebook, turns: &[Answer]) -> String {
    let chat = lay_out(nb, turns);
    let mut out = format!("# {}\n", chat.title);
    if !chat.turns.is_empty() {
        out.push_str(&format!(
            "\n*Exported conversation ({} {})*\n",
            chat.turns.len(),
            if chat.turns.len() == 1 {
                "turn"
            } else {
                "turns"
            }
        ));
    }

    for (i, turn) in chat.turns.iter().enumerate() {
        out.push_str(&format!("\n## {}. {}\n\n", i + 1, turn.question));
        let mut body = String::new();
        for segment in &turn.segments {
            match segment {
                Segment::Text(text) => body.push_str(text),
                Segment::Cite(number) => body.push_str(&format!("[^{number}]")),
            }
        }
        out.push_str(body.trim());
        out.push('\n');
        out.push_str(&format!("\n*{}*\n", meta(turn)));
    }

    if !chat.references.is_empty() {
        out.push_str("\n---\n\n## References\n\n");
        for (i, reference) in chat.references.iter().enumerate() {
            out.push_str(&format!(
                "[^{}]: {}\n",
                i + 1,
                markdown_reference(reference)
            ));
        }
    }

    out
}

/// The same conversation as plain text: citation markers become `[1]`, and the
/// reference list loses its Markdown. The model's own text is left as written.
pub fn chat_plain(nb: &Notebook, turns: &[Answer]) -> String {
    let chat = lay_out(nb, turns);
    let mut out = format!("{}\n", chat.title);
    if !chat.turns.is_empty() {
        out.push_str(&format!(
            "\nExported conversation ({} {})\n",
            chat.turns.len(),
            if chat.turns.len() == 1 {
                "turn"
            } else {
                "turns"
            }
        ));
    }

    for (i, turn) in chat.turns.iter().enumerate() {
        out.push_str(&format!("\n{}. {}\n\n", i + 1, turn.question));
        let body: String = turn
            .segments
            .iter()
            .map(|segment| match segment {
                Segment::Text(text) => text.clone(),
                Segment::Cite(number) => format!("[{number}]"),
            })
            .collect();
        out.push_str(body.trim());
        out.push('\n');
        out.push_str(&format!("\n({})\n", meta(turn)));
    }

    if !chat.references.is_empty() {
        out.push_str("\nReferences\n\n");
        for (i, reference) in chat.references.iter().enumerate() {
            out.push_str(&format!("[{}] {}\n", i + 1, plain_reference(reference)));
        }
    }

    out
}

/// The same conversation as an HTML fragment for an email body. Model text is
/// rendered as Markdown with raw HTML escaped, and citations become linked
/// superscripts into the reference list.
pub fn chat_html(nb: &Notebook, turns: &[Answer]) -> String {
    let chat = lay_out(nb, turns);
    let mut out = format!("<h1>{}</h1>\n", escape_html(&chat.title));
    if !chat.turns.is_empty() {
        out.push_str(&format!(
            "<p><em>Exported conversation ({} {})</em></p>\n",
            chat.turns.len(),
            if chat.turns.len() == 1 {
                "turn"
            } else {
                "turns"
            }
        ));
    }

    for (i, turn) in chat.turns.iter().enumerate() {
        out.push_str(&format!(
            "<h2>{}. {}</h2>\n",
            i + 1,
            escape_html(&turn.question)
        ));
        // One Markdown pass per turn, with stand-in tokens where the citations
        // are, so a paragraph split by a citation stays one paragraph.
        let raw: String = turn
            .segments
            .iter()
            .map(|segment| match segment {
                Segment::Text(text) => text.clone(),
                Segment::Cite(number) => format!("MADDYLABCITE{number}END"),
            })
            .collect();
        out.push_str(&images_to_links(&markdown_to_html(raw.trim())));
        out.push('\n');
        out.push_str(&format!("<p><em>{}</em></p>\n", escape_html(&meta(turn))));
    }

    if !chat.references.is_empty() {
        out.push_str("<hr>\n<h2>References</h2>\n<ol>\n");
        for (i, reference) in chat.references.iter().enumerate() {
            out.push_str(&format!(
                "<li id=\"ref-{}\">{}</li>\n",
                i + 1,
                html_reference(reference)
            ));
        }
        out.push_str("</ol>\n");
    }

    out
}

/// A turn reduced to text and citation numbers, with its footnotes collected
/// once for all three formats.
struct Chat {
    title: String,
    turns: Vec<RenderedTurn>,
    references: Vec<Reference>,
}

struct RenderedTurn {
    question: String,
    segments: Vec<Segment>,
    model: String,
    deep: bool,
    verified: usize,
    citations: usize,
}

enum Segment {
    Text(String),
    Cite(usize),
}

struct Reference {
    letter: String,
    title: String,
    page: Option<u32>,
    url: Option<String>,
    image: Option<(String, Option<String>)>,
    quote: String,
    unverified: bool,
}

/// Walks the model's citation markup once, numbering repeated (label, quote)
/// pairs together, so Markdown, plain text and HTML can't drift apart.
fn lay_out(nb: &Notebook, turns: &[Answer]) -> Chat {
    let mut references: Vec<Reference> = Vec::new();
    let mut seen: HashMap<(String, String), usize> = HashMap::new();
    let mut rendered = Vec::with_capacity(turns.len());

    for turn in turns {
        let mut parser = cite::Parser::default();
        let mut pieces = parser.feed(&turn.text);
        pieces.extend(parser.finish());
        let mut cites = turn.citations.iter();
        let mut segments = Vec::new();

        for piece in pieces {
            match piece {
                Piece::Text(text) => segments.push(Segment::Text(text)),
                Piece::Cite { label, quote } => {
                    let resolved = cites.next();
                    let effective_label = resolved
                        .map(|c| c.label.clone())
                        .unwrap_or_else(|| label.clone());
                    let key = (effective_label.clone(), quote.clone());
                    let number = *seen.entry(key).or_insert_with(|| {
                        let source = resolved
                            .and_then(|c| c.source_id.as_deref())
                            .and_then(|id| nb.source(id))
                            .or_else(|| {
                                cite::split_label(&effective_label)
                                    .and_then(|(letter, _)| nb.source_by_letter(letter))
                            });
                        let letter = resolved
                            .map(|c| c.letter.as_str())
                            .filter(|l| !l.is_empty())
                            .or_else(|| source.map(|s| s.letter.as_str()))
                            .unwrap_or("?");
                        references.push(Reference {
                            letter: letter.to_string(),
                            title: source
                                .map_or("Unknown source", |s| s.title.as_str())
                                .to_string(),
                            page: resolved.and_then(|c| c.page),
                            url: source.and_then(|s| s.url.clone()),
                            image: source.and_then(|source| image_attribution(nb, source)),
                            quote: one_line(&quote),
                            unverified: resolved.is_some_and(|c| !c.verified),
                        });
                        references.len()
                    });
                    segments.push(Segment::Cite(number));
                }
            }
        }

        rendered.push(RenderedTurn {
            question: one_line(&turn.question),
            segments,
            model: turn.model.clone(),
            deep: turn.deep,
            verified: turn.citations.iter().filter(|c| c.verified).count(),
            citations: turn.citations.len(),
        });
    }

    Chat {
        title: nb.title.clone(),
        turns: rendered,
        references,
    }
}

fn meta(turn: &RenderedTurn) -> String {
    let mut parts = vec![turn.model.clone()];
    if turn.deep {
        parts.push("Deep search".into());
    }
    if turn.citations > 0 {
        parts.push(format!(
            "{}/{} citations verified",
            turn.verified, turn.citations
        ));
    }
    parts.join(" · ")
}

fn markdown_reference(reference: &Reference) -> String {
    let mut out = format!("**[{}] {}**", reference.letter, reference.title);
    if let Some(page) = reference.page {
        out.push_str(&format!(", p. {page}"));
    }
    if let Some(url) = &reference.url {
        out.push_str(&format!(" (<{url}>)"));
    }
    if let Some((page, license)) = &reference.image {
        out.push_str(&format!("; image source: <{page}>"));
        if let Some(license) = license {
            out.push_str(&format!("; license: {license}"));
        }
    }
    out.push_str(&format!(" — \"{}\"", reference.quote));
    if reference.unverified {
        out.push_str(" *(quote not verified in source)*");
    }
    out
}

fn plain_reference(reference: &Reference) -> String {
    let mut out = format!("[{}] {}", reference.letter, reference.title);
    if let Some(page) = reference.page {
        out.push_str(&format!(", p. {page}"));
    }
    let mut notes = Vec::new();
    if let Some(url) = &reference.url {
        notes.push(url.clone());
    }
    if let Some((page, license)) = &reference.image {
        notes.push(format!("image source: {page}"));
        if let Some(license) = license {
            notes.push(format!("license: {license}"));
        }
    }
    if !notes.is_empty() {
        out.push_str(&format!(" ({})", notes.join("; ")));
    }
    out.push_str(&format!(" — \"{}\"", reference.quote));
    if reference.unverified {
        out.push_str(" (quote not verified in source)");
    }
    out
}

fn html_reference(reference: &Reference) -> String {
    let mut out = format!(
        "<strong>[{}] {}</strong>",
        escape_html(&reference.letter),
        escape_html(&reference.title)
    );
    if let Some(page) = reference.page {
        out.push_str(&format!(", p. {page}"));
    }
    let mut notes = Vec::new();
    if let Some(url) = &reference.url {
        notes.push(format!(
            "<a href=\"{}\">{}</a>",
            escape_html(url),
            escape_html(url)
        ));
    }
    if let Some((page, license)) = &reference.image {
        notes.push(format!(
            "image source: <a href=\"{0}\">{0}</a>",
            escape_html(page)
        ));
        if let Some(license) = license {
            notes.push(format!("license: {}", escape_html(license)));
        }
    }
    if !notes.is_empty() {
        out.push_str(&format!(" ({})", notes.join("; ")));
    }
    out.push_str(&format!(" — &quot;{}&quot;", escape_html(&reference.quote)));
    if reference.unverified {
        out.push_str(" <em>(quote not verified in source)</em>");
    }
    out
}

fn markdown_to_html(markdown: &str) -> String {
    let mut options = comrak::Options::default();
    // Raw HTML in a model answer must not reach the recipient as markup.
    options.render.r#unsafe = false;
    let mut html = comrak::markdown_to_html(markdown, &options);
    for n in 1..=256 {
        let marker = format!("MADDYLABCITE{n}END");
        if !html.contains(&marker) {
            continue;
        }
        html = html.replace(
            &marker,
            &format!("<sup><a href=\"#ref-{n}\">[{n}]</a></sup>"),
        );
    }
    html
}

/// Email clients block remote images, so a Markdown image becomes a link to the
/// same URL instead of an `<img>` that shows an empty box. Local images can't be
/// attached either, since a chat export has no file to carry them.
fn images_to_links(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<img ") {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let tag = &rest[start..=start + end];
        let src = attribute(tag, "src=\"").unwrap_or_default();
        let alt = attribute(tag, "alt=\"").unwrap_or_default();
        let label = if alt.is_empty() { &src } else { &alt };
        out.push_str(&format!("<a href=\"{src}\">{label}</a>"));
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

/// The value of `prefix` in a tag comrak generated, still HTML-escaped.
fn attribute<'a>(tag: &'a str, prefix: &str) -> Option<&'a str> {
    let start = tag.find(prefix)? + prefix.len();
    let end = tag[start..].find('"')?;
    Some(&tag[start..start + end])
}

/// A plain text or Markdown export as a minimal HTML body, so its line breaks
/// survive a client that shows the HTML version of the message.
pub fn preformatted_html(text: &str) -> String {
    format!(
        "<pre style=\"white-space: pre-wrap\">{}</pre>",
        escape_html(text)
    )
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Attribution for image sources is recorded in their Markdown body, avoiding
/// a notebook schema change. Only treat the source as an image when it has the
/// image-first body shape created by the image ingest endpoint.
fn image_attribution(nb: &Notebook, source: &Source) -> Option<(String, Option<String>)> {
    if source.kind != SourceKind::Markdown {
        return None;
    }
    let body = std::fs::read_to_string(nb.source_path(source)).ok()?;
    if !body.trim_start().starts_with("![") {
        return None;
    }
    let page = body
        .lines()
        .find_map(|line| line.strip_prefix("Source: "))?
        .trim()
        .to_string();
    let license = body
        .lines()
        .find_map(|line| line.strip_prefix("License: "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    Some((page, license))
}

/// Text on a single line, as a heading or a footnote needs it: a line break
/// inside either would end it early.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// BibTeX bibliography of every source in the notebook.
pub fn bibtex(nb: &Notebook) -> String {
    let mut out = String::new();
    for source in &nb.sources {
        let entry_type = match source.kind {
            SourceKind::Epub => "book",
            _ => "misc",
        };
        let key = bibtex_key(source);
        let kind_label = match source.kind {
            SourceKind::Pdf => "PDF",
            SourceKind::Markdown => "Markdown",
            SourceKind::Text => "Text",
            SourceKind::Web => "Web page",
            SourceKind::Docx => "Word document",
            SourceKind::Epub => "EPUB",
            SourceKind::Youtube => "YouTube video",
            SourceKind::Audio => "Audio recording",
        };
        out.push_str(&format!("@{entry_type}{{{key},\n"));
        out.push_str(&format!(
            "  title = {{{}}},\n",
            escape_bibtex(&source.title)
        ));
        if let Some(url) = &source.url {
            let url = bibtex_url(url);
            out.push_str(&format!("  url = {{{url}}},\n"));
            out.push_str(&format!("  howpublished = {{\\url{{{url}}}}},\n"));
        }
        let attribution = image_attribution(nb, source);
        let note = match attribution {
            Some((page, license)) => {
                let license = license
                    .map(|license| format!("; license = {}", escape_bibtex(&license)))
                    .unwrap_or_default();
                format!(
                    "MaddyLab source {} ({kind_label}); image = {}; source = {}{}",
                    source.letter,
                    source.url.as_deref().unwrap_or_default(),
                    page,
                    license
                )
            }
            None => format!("MaddyLab source {} ({kind_label})", source.letter),
        };
        out.push_str(&format!("  note = {{{}}}\n", escape_bibtex(&note)));
        out.push_str("}\n\n");
    }
    out
}

fn bibtex_key(source: &Source) -> String {
    let title_part: String = notebook::slug(&source.title)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(28)
        .collect();
    let title_part = title_part.trim_matches('-');
    let letter = source.letter.to_ascii_lowercase();
    if title_part.is_empty() {
        format!("source_{letter}_{}", &source.id[..6.min(source.id.len())])
    } else {
        format!("{letter}_{}", title_part.replace('-', "_"))
    }
}

/// A URL for a `url` field or `\url{}`, which reference managers and LaTeX
/// read as written: a backslash escape would become part of the link. Only
/// braces change, since they would end the field early.
fn bibtex_url(url: &str) -> String {
    url.replace('{', "%7B").replace('}', "%7D")
}

fn escape_bibtex(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '%' => out.push_str("\\%"),
            '&' => out.push_str("\\&"),
            '#' => out.push_str("\\#"),
            '_' => out.push_str("\\_"),
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Packs the notebook's plain files (`notebook.toml`, `sources/`, `notes/`,
/// `chats/`, `studio/`, `guide.json`) into `out`, along with a generated
/// `references.bib` and Markdown conversation exports under `exports/chats/`.
/// Skips derived caches (`.maddylab/`), temporary files, and symlinks. Files
/// are copied through one at a time, so a notebook of long recordings needs
/// no more memory than a small one.
pub fn notebook_zip(nb: &Notebook, out: impl Write + Seek) -> Result<()> {
    let mut zip = ZipWriter::new(out);

    for name in ["notebook.toml", "guide.json"] {
        let path = nb.dir.join(name);
        if path.is_file() && !is_symlink(&path)? {
            add_file_to_zip(&mut zip, name, &path)?;
        }
    }

    for folder in ["sources", "notes", "chats", "studio"] {
        let dir = nb.dir.join(folder);
        if dir.is_dir() && !is_symlink(&dir)? {
            add_dir_to_zip(&mut zip, &nb.dir, &dir)?;
        }
    }

    let bib = bibtex(nb);
    if !bib.is_empty() {
        zip.start_file("references.bib", deflated())
            .map_err(zip_err)?;
        zip.write_all(bib.as_bytes())?;
    }

    for item in nb.items("chats", "jsonl")? {
        let path = nb.item_path("chats", &item.id, "jsonl")?;
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let turns: Vec<Answer> = raw
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect();
        if turns.is_empty() {
            continue;
        }
        let md = chat_markdown(nb, &turns);
        zip.start_file(format!("exports/chats/{}.md", item.id), deflated())
            .map_err(zip_err)?;
        zip.write_all(md.as_bytes())?;
    }

    zip.finish().map_err(zip_err)?;
    Ok(())
}

fn add_dir_to_zip<W: Write + Seek>(zip: &mut ZipWriter<W>, root: &Path, dir: &Path) -> Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<std::io::Result<_>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.ends_with(".tmp") || name_str.starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            add_dir_to_zip(zip, root, &path)?;
        } else if kind.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|e| Error::Invalid(e.to_string()))?;
            let zip_name = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            add_file_to_zip(zip, &zip_name, &path)?;
        }
    }
    Ok(())
}

fn add_file_to_zip<W: Write + Seek>(zip: &mut ZipWriter<W>, name: &str, path: &Path) -> Result<()> {
    let mut file = File::open(path)?;
    let options = if already_compressed(path) {
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
    } else {
        deflated()
    };
    // An entry of 4 GiB or more needs the larger header.
    let large = file.metadata()?.len() > u64::from(u32::MAX);
    zip.start_file(name, options.large_file(large))
        .map_err(zip_err)?;
    std::io::copy(&mut file, zip)?;
    Ok(())
}

fn deflated() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
}

/// Recordings, pictures and packaged documents are compressed as they are;
/// deflating them again takes time and saves nothing.
fn already_compressed(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|ext| {
            notebook::AUDIO_EXTENSIONS.contains(&ext.as_str())
                || matches!(
                    ext.as_str(),
                    "pdf" | "docx" | "epub" | "png" | "jpg" | "jpeg" | "gif" | "webp"
                )
        })
}

fn is_symlink(path: &Path) -> Result<bool> {
    Ok(std::fs::symlink_metadata(path)?.file_type().is_symlink())
}

/// Restores an archive made by `notebook_zip` into `dest` and opens the
/// notebook it holds. Every entry must stay inside the notebook and must not
/// be a symbolic link, and the archive may not unpack to more than
/// `most_bytes`, so a crafted ZIP can neither write outside `dest` nor fill
/// the disk. All entries are checked before any file is written.
pub fn notebook_unzip(zip: &[u8], dest: &Path, most_bytes: u64) -> Result<Notebook> {
    let mut archive = ZipArchive::new(Cursor::new(zip)).map_err(archive_err)?;
    let mut claimed = 0u64;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(archive_err)?;
        let name = entry_name(&entry.name().map_err(archive_err)?)?;
        if entry.is_symlink() {
            return Err(Error::Invalid(format!(
                "The archive holds a symbolic link: {name}"
            )));
        }
        claimed = claimed
            .checked_add(entry.size())
            .filter(|total| *total <= most_bytes)
            .ok_or_else(|| {
                Error::Invalid("That archive unpacks to more than MaddyLab takes at once.".into())
            })?;
    }

    let mut written = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(archive_err)?;
        let name = entry_name(&entry.name().map_err(archive_err)?)?;
        let path = dest.join(&name);
        if entry.is_dir() {
            std::fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = File::create(&path)?;
        // The header can claim a small file and then unpack to a huge one, so
        // the copy stops one byte past what is still allowed.
        let room = most_bytes - written;
        let copied = std::io::copy(&mut (&mut entry).take(room + 1), &mut file)?;
        if copied > room {
            return Err(Error::Invalid(
                "That archive unpacks to more than MaddyLab takes at once.".into(),
            ));
        }
        written += copied;
    }

    if !dest.join("notebook.toml").is_file() {
        return Err(Error::Invalid(
            "That archive isn't a notebook export: it has no notebook.toml.".into(),
        ));
    }
    Notebook::open(dest)
}

/// An entry's path inside the notebook. `..`, an absolute path, a Windows
/// drive or separator, or an empty name would let it leave `dest`.
fn entry_name(name: &str) -> Result<String> {
    let trimmed = name.strip_suffix('/').unwrap_or(name);
    let plain = !trimmed.is_empty()
        && !trimmed.contains(['\\', ':'])
        && trimmed.split('/').all(notebook::plain_file_name);
    if plain {
        Ok(trimmed.to_string())
    } else {
        Err(Error::Invalid(format!(
            "The archive names a file outside the notebook: {name}"
        )))
    }
}

fn archive_err(e: zip::result::ZipError) -> Error {
    Error::Invalid(format!("That file isn't a readable ZIP archive: {e}"))
}

fn zip_err(e: zip::result::ZipError) -> Error {
    Error::Invalid(format!("Couldn't build the zip archive: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ask::{Citation, Timings};
    use crate::index::Index;
    use crate::pdf;
    use std::io::Cursor;
    use zip::ZipArchive;

    fn sample_notebook(name: &str) -> Notebook {
        let dir =
            std::env::temp_dir().join(format!("maddylab-export-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut nb = Notebook::open_or_create(&dir, "Thirty Years' War").unwrap();
        nb.add_text(
            "Peace of Westphalia",
            "Signed in 1648 at Münster and Osnabrück.",
        )
        .unwrap();
        nb.write_note("n1", "Key dates", "Ended in 1648.").unwrap();
        Index::open_synced(&nb).unwrap();
        nb
    }

    fn sample_turn(source_id: &str) -> Answer {
        Answer {
            ts: 100,
            question: "When was the peace signed?".into(),
            model: "deepseek-flash".into(),
            text: "The treaty was signed in 1648 [[A0|Signed in 1648]] and ended the war [[A0|ended the war]].".into(),
            citations: vec![
                Citation {
                    label: "A0".into(),
                    letter: "A".into(),
                    source_id: Some(source_id.into()),
                    page: Some(3),
                    quote: "Signed in 1648".into(),
                    verified: true,
                },
                Citation {
                    label: "A0".into(),
                    letter: "A".into(),
                    source_id: Some(source_id.into()),
                    page: None,
                    quote: "ended the war".into(),
                    verified: false,
                },
            ],
            timings: Timings::default(),
            deep: false,
        }
    }

    #[test]
    fn chat_markdown_formats_footnotes_and_marks_unverified_quotes() {
        let nb = sample_notebook("md");
        let turn = sample_turn(&nb.sources[0].id);
        let md = chat_markdown(&nb, &[turn]);
        assert!(md.contains("# Thirty Years' War"), "{md}");
        assert!(md.contains("The treaty was signed in 1648 [^1]"), "{md}");
        assert!(
            md.contains("[^1]: **[A] Peace of Westphalia**, p. 3 — \"Signed in 1648\""),
            "{md}"
        );
        assert!(md.contains("[^2]: **[A] Peace of Westphalia** — \"ended the war\" *(quote not verified in source)*"), "{md}");

        // A question typed over two lines stays one heading.
        let mut asked_in_two_lines = sample_turn(&nb.sources[0].id);
        asked_in_two_lines.question = "When was the peace signed?\nAnd where?".into();
        let md = chat_markdown(&nb, &[asked_in_two_lines]);
        assert!(
            md.contains("\n## 1. When was the peace signed? And where?\n"),
            "{md}"
        );
    }

    #[test]
    fn image_attribution_is_in_chat_markdown_and_bibtex() {
        let mut nb = sample_notebook("image-attribution");
        let source = nb
            .add_markdown(
                "https://images.example/bird.jpg",
                "Regent riflebird",
                "![A regent riflebird](https://images.example/bird.jpg)\n\nSource: https://museum.example/page\nLicense: CC BY 4.0\nRetrieved: 2026-12-09\n",
            )
            .unwrap();
        let chat = chat_markdown(&nb, &[sample_turn(&source.id)]);
        assert!(
            chat.contains("image source: <https://museum.example/page>"),
            "{chat}"
        );
        assert!(chat.contains("license: CC BY 4.0"), "{chat}");
        let bib = bibtex(&nb);
        assert!(bib.contains("https://images.example/bird.jpg"), "{bib}");
        assert!(bib.contains("https://museum.example/page"), "{bib}");
        assert!(bib.contains("CC BY 4.0"), "{bib}");
    }

    #[test]
    fn chat_formats_carry_the_same_citations_and_image_attribution() {
        let mut nb = sample_notebook("formats");
        let image = nb
            .add_markdown(
                "https://images.example/bird.jpg",
                "Regent riflebird",
                "![A regent riflebird](https://images.example/bird.jpg)\n\nSource: https://museum.example/page\nLicense: CC BY 4.0\n",
            )
            .unwrap();
        let md = chat_markdown(&nb, &[sample_turn(&image.id)]);
        let html = chat_html(&nb, &[sample_turn(&image.id)]);
        let plain = chat_plain(&nb, &[sample_turn(&image.id)]);

        // Question, model prose, both quotes and the image attribution survive
        // every format.
        for out in [&md, &html, &plain] {
            assert!(out.contains("When was the peace signed?"), "{out}");
            assert!(out.contains("The treaty was signed in 1648"), "{out}");
            assert!(out.contains("ended the war"), "{out}");
            assert!(out.contains("Regent riflebird"), "{out}");
            assert!(out.contains("image source"), "{out}");
            assert!(out.contains("https://museum.example/page"), "{out}");
            assert!(out.contains("CC BY 4.0"), "{out}");
        }

        // The same two numbered references, linked in HTML.
        assert!(md.contains(" [^1]") && md.contains(" [^2]"), "{md}");
        assert!(plain.contains(" [1]") && plain.contains(" [2]"), "{plain}");
        assert!(html.contains("href=\"#ref-1\""), "{html}");
        assert!(html.contains("id=\"ref-1\""), "{html}");
        assert!(html.contains("href=\"#ref-2\""), "{html}");
        assert!(html.contains("id=\"ref-2\""), "{html}");

        // Plain text is the Markdown transcript with the markup removed.
        assert!(plain.starts_with("Thirty Years' War\n"), "{plain}");
        assert!(
            plain.contains(
                "[1] [A] Regent riflebird, p. 3 (https://images.example/bird.jpg; image source: \
                 https://museum.example/page; license: CC BY 4.0) — \"Signed in 1648\""
            ),
            "{plain}"
        );
    }

    #[test]
    fn chat_html_escapes_model_markup_and_links_images() {
        let nb = sample_notebook("html-escape");
        let mut turn = sample_turn(&nb.sources[0].id);
        turn.text =
            "Raw <script>alert(1)</script> and ![a bird](https://images.example/bird.jpg)".into();
        turn.question = "What <b>now</b>?".into();
        turn.citations.clear();
        let html = chat_html(&nb, &[turn]);

        assert!(html.contains("Thirty Years&#39; War"), "{html}");
        assert!(html.contains("What &lt;b&gt;now&lt;/b&gt;?"), "{html}");
        // Comrak with raw HTML off omits tags rather than rendering them; the
        // text between them is still escaped HTML, never live markup.
        assert!(html.contains("alert(1)"), "{html}");
        assert!(!html.contains("<script>"), "{html}");
        assert!(
            html.contains("<a href=\"https://images.example/bird.jpg\">a bird</a>"),
            "{html}"
        );
        assert!(!html.contains("<img"), "{html}");
    }

    #[test]
    fn bibtex_escapes_special_characters_and_includes_urls() {
        let mut nb = sample_notebook("bib");
        nb.sources[0].title = "100% Peace & Treaties #1".into();
        nb.sources[0].url = Some("https://example.org/peace_1648?a=1&b=50%25".into());
        let bib = bibtex(&nb);
        assert!(bib.contains("@misc{a_100_peace_treaties_1,"), "{bib}");
        assert!(
            bib.contains(r"title = {100\% Peace \& Treaties \#1}"),
            "{bib}"
        );
        assert!(
            bib.contains("url = {https://example.org/peace_1648?a=1&b=50%25}"),
            "{bib}"
        );
        assert!(
            bib.contains(r"howpublished = {\url{https://example.org/peace_1648?a=1&b=50%25}}"),
            "{bib}"
        );
    }

    #[test]
    fn notebook_zip_packs_plain_files_and_exports_without_cache() {
        let mut nb = sample_notebook("zip");
        nb.append_chat("c1", &sample_turn(&nb.sources[0].id))
            .unwrap();
        // A PDF stands in for any file that is already compressed.
        let chart = pdf::fixture::build(
            &[pdf::fixture::Page {
                lines: vec![(12.0, 700.0, "Peace of Westphalia")],
            }],
            &[],
        );
        let paper = nb.add_named("chart.pdf", &chart).unwrap();
        let mut packed = Cursor::new(Vec::new());
        notebook_zip(&nb, &mut packed).unwrap();
        let mut archive = ZipArchive::new(packed).unwrap();
        let stored = |archive: &mut ZipArchive<Cursor<Vec<u8>>>, name: &str| {
            archive.by_name(name).unwrap().compression() == CompressionMethod::Stored
        };
        assert!(stored(&mut archive, &format!("sources/{}.pdf", paper.id)));
        assert!(!stored(&mut archive, "notes/n1.md"));
        let names: Vec<String> = (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().unwrap().to_string())
            .collect();
        assert!(names.contains(&"notebook.toml".to_string()), "{names:?}");
        assert!(names.contains(&"notes/n1.md".to_string()), "{names:?}");
        assert!(names.contains(&"chats/c1.jsonl".to_string()), "{names:?}");
        assert!(names.contains(&"references.bib".to_string()), "{names:?}");
        assert!(
            names.contains(&"exports/chats/c1.md".to_string()),
            "{names:?}"
        );
        assert!(
            !names.iter().any(|n| n.starts_with(".maddylab")),
            "derived cache must stay out: {names:?}"
        );
    }

    fn unzip_dir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("maddylab-unzip-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// A ZIP made of `(name, body)` pairs, as a crafted archive would be.
    fn zip_of(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, body) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn an_exported_notebook_unpacks_and_opens() {
        let nb = sample_notebook("unzip");
        nb.append_chat("c1", &sample_turn(&nb.sources[0].id))
            .unwrap();
        let mut packed = Cursor::new(Vec::new());
        notebook_zip(&nb, &mut packed).unwrap();
        let dest = unzip_dir("good");
        let opened = notebook_unzip(&packed.into_inner(), &dest, 64 * 1024 * 1024).unwrap();
        assert_eq!(opened.title, "Thirty Years' War");
        assert_eq!(opened.sources.len(), 1);
        assert_eq!(opened.sources[0].title, "Peace of Westphalia");
        assert!(dest.join("notes/n1.md").is_file());
        assert!(dest.join("chats/c1.jsonl").is_file());
        // The rebuilt index belongs to the reader, not the archive.
        assert!(!dest.join(".maddylab").exists());
    }

    #[test]
    fn an_archive_that_climbs_out_of_the_notebook_is_refused() {
        let dest = unzip_dir("slip");
        let bytes = zip_of(&[
            ("notebook.toml", "title = \"Birds\"\n"),
            ("../escaped.txt", "outside"),
        ]);
        let err = notebook_unzip(&bytes, &dest, 64 * 1024 * 1024)
            .err()
            .expect("refused");
        assert!(err.to_string().contains("outside the notebook"), "{err}");
        let escaped = dest.join("../escaped.txt");
        assert!(!escaped.exists(), "wrote {}", escaped.display());
        assert!(!dest.exists(), "nothing should have been unpacked");
    }

    #[test]
    fn an_archive_that_unpacks_to_too_much_is_refused() {
        let dest = unzip_dir("bomb");
        let bytes = zip_of(&[
            ("notebook.toml", "title = \"Birds\"\n"),
            ("sources/big.txt", &"x".repeat(10_000)),
        ]);
        let err = notebook_unzip(&bytes, &dest, 1024).err().expect("refused");
        assert!(err.to_string().contains("more than MaddyLab"), "{err}");
        assert!(!dest.exists(), "nothing should have been unpacked");
    }

    #[test]
    fn an_archive_without_a_notebook_file_is_refused() {
        let dest = unzip_dir("no-toml");
        let bytes = zip_of(&[("sources/a.txt", "not a notebook")]);
        let err = notebook_unzip(&bytes, &dest, 64 * 1024 * 1024)
            .err()
            .expect("refused");
        assert!(err.to_string().contains("has no notebook.toml"), "{err}");
    }

    #[test]
    fn an_archive_holding_a_symbolic_link_is_refused() {
        let dest = unzip_dir("symlink");
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("notebook.toml", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"title = \"Birds\"\n").unwrap();
        zip.add_symlink("sources/link", "/etc/passwd", SimpleFileOptions::default())
            .unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let err = notebook_unzip(&bytes, &dest, 64 * 1024 * 1024)
            .err()
            .expect("refused");
        assert!(err.to_string().contains("symbolic link"), "{err}");
        assert!(!dest.exists(), "nothing should have been unpacked");
    }
}
