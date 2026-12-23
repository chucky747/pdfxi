//! `pdfxi review comments`: print the comments of a PDF with their replies.
//!
//! The listing is plain text for a printer or a text file. It is read from the
//! annotations saved in the document; nothing is changed.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

use anyhow::Context;
use pdfxi_core::Document;
use pdfxi_edit::{AnnotationView, list_annotations};
use serde::Serialize;

/// One comment in reading order.
#[derive(Serialize)]
struct CommentRow {
    /// One-based page.
    page: usize,
    /// Zero for a comment, one for its reply, and so on.
    depth: usize,
    /// Annotation type, such as `Highlight`.
    kind: String,
    author: String,
    date: String,
    /// Review state, when one was set.
    state: Option<String>,
    text: String,
}

/// JSON shape of `pdfxi review comments`.
#[derive(Serialize)]
struct CommentListing {
    file: String,
    comments: Vec<CommentRow>,
}

/// `pdfxi review comments`.
pub(crate) fn run(file: &Path, out: Option<&Path>, json: bool) -> anyhow::Result<()> {
    let bytes = std::fs::read(file).with_context(|| format!("read {}", file.display()))?;
    let document =
        Document::from_bytes(bytes).with_context(|| format!("parse {}", file.display()))?;
    let mut comments = Vec::new();
    for page in 0..document.page_count()? {
        let views = list_annotations(&document, page)
            .with_context(|| format!("list annotations on page {}", page + 1))?;
        comments.extend(page_rows(page, &views));
    }
    let listing = CommentListing {
        file: file.display().to_string(),
        comments,
    };
    let text = if json {
        serde_json::to_string_pretty(&listing)? + "\n"
    } else {
        render(&listing)
    };
    match out {
        // Never replaces a file.
        Some(out) => {
            let mut target = std::fs::File::create_new(out)
                .with_context(|| format!("write {}", out.display()))?;
            if let Err(error) = target.write_all(text.as_bytes()) {
                drop(target);
                // Half a listing would also block the next attempt.
                let _ = std::fs::remove_file(out);
                return Err(error).with_context(|| format!("write {}", out.display()));
            }
        }
        None => print!("{text}"),
    }
    Ok(())
}

/// Every comment of one page, each followed by its replies.
fn page_rows(page: usize, views: &[AnnotationView]) -> Vec<CommentRow> {
    let ids: HashSet<&str> = views.iter().map(|view| view.id.as_str()).collect();
    let mut replies: HashMap<&str, Vec<&AnnotationView>> = HashMap::new();
    let mut roots = Vec::new();
    for view in views {
        match view.parent_id.as_deref() {
            Some(parent) if ids.contains(parent) => replies.entry(parent).or_default().push(view),
            _ => roots.push(view),
        }
    }
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    // Comments that reply to each other have no root; start at each in turn.
    for root in roots.into_iter().chain(views) {
        let mut stack = vec![(0, root)];
        while let Some((depth, view)) = stack.pop() {
            if !seen.insert(view.object) {
                continue;
            }
            // Links, form fields and other marks without a word are no comment.
            if !view.contents.trim().is_empty() || depth > 0 || view.state.is_some() {
                rows.push(CommentRow {
                    page: page + 1,
                    depth,
                    kind: view.subtype.as_pdf_name().to_owned(),
                    author: view.author.clone(),
                    date: view.date.clone().unwrap_or_default(),
                    state: view.state.clone(),
                    text: view.contents.clone(),
                });
            }
            if !view.id.is_empty()
                && let Some(children) = replies.get(view.id.as_str())
            {
                stack.extend(children.iter().rev().map(|child| (depth + 1, *child)));
            }
        }
    }
    rows
}

fn render(listing: &CommentListing) -> String {
    let mut text = format!("Comments in {}\n", listing.file);
    if listing.comments.is_empty() {
        text.push_str("\nNo comments.\n");
    }
    let mut page = 0;
    for row in &listing.comments {
        if row.page != page {
            page = row.page;
            text.push_str(&format!("\nPage {page}\n"));
        }
        let indent = "    ".repeat(row.depth.min(8));
        let author = if row.author.is_empty() {
            "Unknown author"
        } else {
            &row.author
        };
        let what = if row.depth > 0 { "Reply" } else { &row.kind };
        let (what, author) = (one_line(what), one_line(author));
        text.push_str(&format!("{indent}{what} by {author}"));
        for detail in [Some(&row.date), row.state.as_ref()].into_iter().flatten() {
            if !detail.is_empty() {
                text.push_str(&format!(", {}", one_line(detail)));
            }
        }
        text.push('\n');
        for line in row
            .text
            .split(['\r', '\n'])
            .filter(|line| !line.trim().is_empty())
        {
            text.push_str(&format!("{indent}  {}\n", one_line(line)));
        }
    }
    text
}

/// A document cannot send control codes to the terminal or printer, nor marks
/// that show the words in another order than they are written.
fn one_line(text: &str) -> String {
    let unsafe_mark = |c: char| {
        c.is_control()
            || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}')
    };
    text.chars()
        .map(|c| if unsafe_mark(c) { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every word that comes from the document, in a comment and in a reply.
    #[test]
    fn no_control_character_of_the_document_is_printed() {
        let hostile = "a\u{1b}[2J\u{7}\u{9b}31m\r\nb\u{202E}c";
        let row = |depth| CommentRow {
            page: 1,
            depth,
            kind: hostile.to_owned(),
            author: hostile.to_owned(),
            date: hostile.to_owned(),
            state: Some(hostile.to_owned()),
            text: hostile.to_owned(),
        };
        let printed = render(&CommentListing {
            file: "file.pdf".to_owned(),
            comments: vec![row(0), row(1)],
        });
        let bad = |c: char| (c.is_control() && c != '\n') || c == '\u{202E}';
        assert!(!printed.contains(bad), "{printed:?}");
        // One heading, the page, and for each comment its line and two of text.
        assert_eq!(printed.lines().filter(|line| !line.is_empty()).count(), 8);
    }
}
