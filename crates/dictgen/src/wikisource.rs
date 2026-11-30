//! Reads Wikisource's OPDS catalog (the export tool's feed of finished texts)
//! into the book list the `catalog` builder reads, one JSON object per line.
//!
//! The feed lists each text with its title, author, year and an EPUB link.
//! Parts of a larger work (sub-pages such as one play of a collection) are
//! left out: they are short pieces, and their whole work is listed too.

use quick_xml::events::Event;
use quick_xml::Reader;
use serde::Serialize;

/// A book as the catalog builder's list has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListedBook {
    /// Stable across runs: made from the Wikisource page name.
    pub id: i64,
    pub title: String,
    pub author: String,
    pub subjects: Vec<String>,
    /// The EPUB download.
    pub url: String,
    pub popularity: u32,
    pub year: Option<i32>,
}

/// What reading the feed found, for the log.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FeedSummary {
    pub entries: usize,
    /// Parts of a larger work, left out.
    pub parts: usize,
    /// Entries without an EPUB link, left out.
    pub without_epub: usize,
}

/// The books in an OPDS feed, in feed order.
///
/// # Errors
/// Returns a message if the feed is not well-formed XML.
pub fn read_feed(xml: &str) -> Result<(Vec<ListedBook>, FeedSummary), String> {
    let mut reader = Reader::from_str(xml);
    let mut books = Vec::new();
    let mut summary = FeedSummary::default();
    let mut entry: Option<Entry> = None;
    // The element whose text is being read, by local name.
    let mut reading: Option<&'static str> = None;
    let mut in_author = false;
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(start) => {
                let name = local(start.name().as_ref());
                match name.as_str() {
                    "entry" => entry = Some(Entry::default()),
                    "author" => in_author = true,
                    "title" => reading = Some("title"),
                    "id" => reading = Some("id"),
                    "issued" => reading = Some("issued"),
                    "name" if in_author => reading = Some("author"),
                    _ => {}
                }
            }
            Event::Empty(empty) => {
                if let Some(entry) = entry.as_mut() {
                    if local(empty.name().as_ref()) == "link" {
                        let mut rel = String::new();
                        let mut kind = String::new();
                        let mut href = String::new();
                        for attribute in empty.attributes().flatten() {
                            let value = attribute
                                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                .map_err(|e| e.to_string())?
                                .into_owned();
                            match local(attribute.key.as_ref()).as_str() {
                                "rel" => rel = value,
                                "type" => kind = value,
                                "href" => href = value,
                                _ => {}
                            }
                        }
                        if rel == "http://opds-spec.org/acquisition"
                            && kind == "application/epub+zip"
                        {
                            entry.epub = href;
                        }
                    }
                }
            }
            Event::Text(text) => {
                if let (Some(entry), Some(field)) = (entry.as_mut(), reading) {
                    let raw: &str = text.as_ref();
                    let text = quick_xml::escape::unescape(raw).map_err(|e| e.to_string())?;
                    let value = match field {
                        "title" => &mut entry.title,
                        "id" => &mut entry.page,
                        "issued" => &mut entry.issued,
                        _ => &mut entry.author,
                    };
                    value.push_str(&text);
                }
            }
            Event::GeneralRef(reference) => {
                // An entity such as `&amp;` inside a text, outside `Text` events.
                if let (Some(entry), Some(field)) = (entry.as_mut(), reading) {
                    let entity = format!("&{};", reference.into_inner());
                    let text = quick_xml::escape::unescape(&entity).map_err(|e| e.to_string())?;
                    let value = match field {
                        "title" => &mut entry.title,
                        "id" => &mut entry.page,
                        "issued" => &mut entry.issued,
                        _ => &mut entry.author,
                    };
                    value.push_str(&text);
                }
            }
            Event::End(end) => {
                let name = local(end.name().as_ref());
                match name.as_str() {
                    "entry" => {
                        if let Some(done) = entry.take() {
                            summary.entries += 1;
                            match done.into_book() {
                                Ok(book) => books.push(book),
                                Err(Skip::Part) => summary.parts += 1,
                                Err(Skip::NoEpub) => summary.without_epub += 1,
                            }
                        }
                    }
                    "author" => in_author = false,
                    _ => {}
                }
                reading = None;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok((books, summary))
}

#[derive(Debug, Default)]
struct Entry {
    title: String,
    /// The Wikisource page's address.
    page: String,
    author: String,
    issued: String,
    epub: String,
}

enum Skip {
    Part,
    NoEpub,
}

impl Entry {
    fn into_book(self) -> Result<ListedBook, Skip> {
        let page = self.page.trim();
        // ".../wiki/Recueil%2F07": a part of a larger work.
        let name = page.rsplit("/wiki/").next().unwrap_or(page);
        if name.contains("%2F") || name.contains('/') {
            return Err(Skip::Part);
        }
        if self.epub.is_empty() {
            return Err(Skip::NoEpub);
        }
        let year = self
            .issued
            .trim()
            .get(..4)
            .and_then(|y| y.parse::<i32>().ok())
            // Only plausible publication years (the feed has a few typos like 5750).
            .filter(|y| (1000..=2100).contains(y));
        Ok(ListedBook {
            id: stable_id(name),
            title: normalize(&self.title),
            author: normalize(&self.author),
            subjects: Vec::new(),
            url: self.epub,
            popularity: 0,
            year,
        })
    }
}

/// A positive 53-bit number from a page name (FNV-1a), the same on every
/// run, so a book keeps its id when the list is built again.
fn stable_id(name: &str) -> i64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    i64::try_from(hash & ((1 << 53) - 1)).unwrap_or(0)
}

fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An element's name without its namespace prefix ("dcterms:issued" → "issued").
fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:dcterms="http://purl.org/dc/terms/">
<entry><title>Le Grand Meaulnes</title><id>https://fr.wikisource.org/wiki/Le_Grand_Meaulnes</id>
<author><name>Alain-Fournier</name></author><dcterms:issued>1913</dcterms:issued>
<link rel="alternate" type="text/html" href="https://fr.wikisource.org/wiki/Le_Grand_Meaulnes"/>
<link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="https://ws-export.wmcloud.org/?lang=fr&amp;format=epub&amp;page=Le_Grand_Meaulnes"/></entry>
<entry><title>Sottie &amp; farce</title><id>https://fr.wikisource.org/wiki/Recueil%2F07</id>
<link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="x"/></entry>
<entry><title>Sans lien</title><id>https://fr.wikisource.org/wiki/Sans_lien</id><dcterms:issued>5750</dcterms:issued></entry>
</feed>"#;

    #[test]
    fn books_come_with_their_epub_and_parts_are_left_out() {
        let (books, summary) = read_feed(FEED).unwrap();
        assert_eq!(
            summary,
            FeedSummary {
                entries: 3,
                parts: 1,
                without_epub: 1
            }
        );
        assert_eq!(books.len(), 1);
        let book = &books[0];
        assert_eq!(book.title, "Le Grand Meaulnes");
        assert_eq!(book.author, "Alain-Fournier");
        assert_eq!(book.year, Some(1913));
        assert_eq!(
            book.url,
            "https://ws-export.wmcloud.org/?lang=fr&format=epub&page=Le_Grand_Meaulnes"
        );
        // The same page always gets the same id.
        assert_eq!(book.id, stable_id("Le_Grand_Meaulnes"));
        assert!(book.id > 0);
    }
}
