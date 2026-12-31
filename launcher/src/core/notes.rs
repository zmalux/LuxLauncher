//! What changed in each version of the game, as Mojang writes it for its own launcher.

use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::job::Result;
use super::{http, lock, paths, versions};

const SITE: &str = "https://launchercontent.mojang.com";

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub title: String,
    pub version: String,
    pub release: bool,
    pub picture: Option<String>,
    pub date: String,
    pub path: String,
}

/// One paragraph of the notes. `level` is how deep a list item is.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading { level: u8, text: String },
    /// Text in Markdown, with only bold, italics, code and links.
    Text(String),
    Item { level: u8, text: String },
    Picture(String),
}

/// Every version with notes, the newest first.
pub fn list() -> Result<Arc<Vec<Note>>> {
    static LOADED: Mutex<Option<Arc<Vec<Note>>>> = Mutex::new(None);
    let mut loaded = lock(&LOADED);
    if let Some(notes) = &*loaded {
        return Ok(notes.clone());
    }
    let notes = parse_list(&serde_json::from_slice(&versions::fetch(&format!("{SITE}/v2/javaPatchNotes.json"), "notes.json")?)?);
    if notes.is_empty() {
        return Err("A Mojang não respondeu com as notas das versões.".into());
    }
    Ok(loaded.insert(Arc::new(notes)).clone())
}

fn parse_list(answer: &Value) -> Vec<Note> {
    let mut notes: Vec<(String, Note)> = answer["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let when = x["date"].as_str().unwrap_or_default().to_string();
            Some((
                when.clone(),
                Note {
                    title: x["title"].as_str()?.into(),
                    version: x["version"].as_str()?.into(),
                    release: x["type"] == "release",
                    picture: x["image"]["url"].as_str().map(address),
                    date: versions::date_of(&when),
                    path: x["contentPath"].as_str()?.into(),
                },
            ))
        })
        .collect();
    notes.sort_by(|a, b| b.0.cmp(&a.0));
    notes.into_iter().map(|x| x.1).collect()
}

fn address(path: &str) -> String {
    if path.starts_with("https://") { path.into() } else { format!("{SITE}/{}", path.trim_start_matches('/')) }
}

/// The text of one version. What was read once opens without internet.
pub fn read(note: &Note) -> Result<Vec<Block>> {
    let cache = paths::cache().join("notes").join(format!("{}.json", note.version.replace(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-', "_")));
    // The list says where the text is from its own folder.
    let from = if note.path.starts_with("v2/") || note.path.starts_with('/') { address(&note.path) } else { address(&format!("v2/{}", note.path)) };
    let data = match http::bytes(&from) {
        Ok(data) => {
            let _ = paths::write_atomically(&cache, &data);
            data
        }
        Err(error) => std::fs::read(&cache).map_err(|_| error)?,
    };
    let answer: Value = serde_json::from_slice(&data)?;
    Ok(blocks(answer["body"].as_str().unwrap_or_default()))
}

/// The page where Mojang shows the same notes.
pub fn page(note: &Note) -> String {
    let name: String = note.title.to_lowercase().chars().map(|x| if x.is_ascii_alphanumeric() { x } else { '-' }).collect();
    let name = name.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-");
    format!("https://www.minecraft.net/pt-br/article/{name}")
}

/// Turns the notes' HTML into paragraphs. It only knows what such notes use; the rest becomes plain text.
pub fn blocks(html: &str) -> Vec<Block> {
    let mut reader = Reader::default();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        reader.text(&rest[..start]);
        rest = &rest[start..];
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.split_once("-->").map_or("", |x| x.1);
            continue;
        }
        let Some(end) = rest.find('>') else { break };
        reader.tag(&rest[1..end]);
        rest = &rest[end + 1..];
    }
    if !rest.starts_with('<') {
        reader.text(rest);
    }
    reader.finish();
    reader.blocks
}

#[derive(Default)]
struct Reader {
    blocks: Vec<Block>,
    line: String,
    heading: u8,
    lists: u8,
    in_item: bool,
    links: Vec<String>,
    /// Inside <script> or <style>.
    skip: u8,
    /// Length of the marks that end the line and still wait for their first letter.
    opened: usize,
}

impl Reader {
    fn text(&mut self, raw: &str) {
        if self.skip > 0 || raw.is_empty() {
            return;
        }
        for letter in decode(raw).chars() {
            if letter.is_whitespace() {
                let end = self.line.len() - self.opened;
                if end > 0 && !self.line[..end].ends_with(' ') {
                    self.line.insert(end, ' ');
                }
                continue;
            }
            self.opened = 0;
            // Markdown would read these as marks.
            if matches!(letter, '*' | '_' | '`' | '[' | ']' | '\\' | '<' | '#' | '~' | '|') {
                self.line.push('\\');
            }
            self.line.push(letter);
        }
    }

    fn tag(&mut self, tag: &str) {
        let closing = tag.starts_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(|x| x.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
        match name.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.finish();
                self.heading = if closing { 0 } else { name.as_bytes()[1] - b'0' };
            }
            "ul" | "ol" => {
                self.finish();
                self.lists = if closing { self.lists.saturating_sub(1) } else { self.lists + 1 };
                self.in_item = false;
            }
            "li" => {
                self.finish();
                self.in_item = !closing;
            }
            "p" | "div" | "tr" | "table" | "section" | "blockquote" | "pre" => self.finish(),
            "td" | "th" if closing => self.line.push(' '),
            "br" => self.finish_line(),
            "script" | "style" => self.skip = if closing { self.skip.saturating_sub(1) } else { self.skip + 1 },
            "strong" | "b" => self.mark("**", closing),
            "em" | "i" => self.mark("*", closing),
            "a" if closing => {
                if let Some(target) = self.links.pop().filter(|x| !x.is_empty()) {
                    self.line.push_str(&format!("]({target})"));
                }
            }
            "a" => {
                let target = attribute(tag, "href").filter(|x| x.starts_with("https://")).unwrap_or_default();
                if !target.is_empty() {
                    self.line.push('[');
                }
                self.links.push(target.replace(' ', "%20").replace('(', "%28").replace(')', "%29"));
            }
            "img" => {
                self.finish();
                if let Some(source) = attribute(tag, "src").filter(|x| x.starts_with("https://") || x.starts_with('/')) {
                    self.blocks.push(Block::Picture(address(&source)));
                }
            }
            _ => {}
        }
    }

    /// Marks have to touch the word: "** a**" is not bold in Markdown.
    fn mark(&mut self, mark: &str, closing: bool) {
        if closing {
            let spaces = self.line.len() - self.line.trim_end().len();
            self.line.truncate(self.line.len() - spaces);
            if self.opened >= mark.len() {
                self.line.truncate(self.line.len() - mark.len());
                self.opened -= mark.len();
            } else {
                self.line.push_str(mark);
            }
            if spaces > 0 {
                self.line.push(' ');
            }
        } else {
            self.line.push_str(mark);
            self.opened += mark.len();
        }
    }

    fn finish_line(&mut self) {
        let item = self.in_item;
        self.finish();
        self.in_item = item;
    }

    fn finish(&mut self) {
        self.opened = 0;
        let text = std::mem::take(&mut self.line).trim().to_string();
        if text.is_empty() {
            return;
        }
        self.blocks.push(if self.heading > 0 {
            Block::Heading { level: self.heading, text }
        } else if self.in_item || self.lists > 0 {
            Block::Item { level: self.lists.max(1), text }
        } else {
            Block::Text(text)
        });
    }
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!("{name}="))? + name.len() + 1;
    let quote = tag[start..].chars().next().filter(|x| matches!(x, '"' | '\''))?;
    let value = &tag[start + 1..];
    Some(decode(&value[..value.find(quote)?]))
}

/// Replaces &amp; and its relatives.
pub fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.char_indices().take(12).find(|x| x.1 == ';').map(|x| x.0);
        let found = end.and_then(|end| {
            let name = &rest[1..end];
            Some(match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                "ndash" => '–',
                "mdash" => '—',
                "hellip" => '…',
                "rsquo" => '’',
                "lsquo" => '‘',
                "ldquo" => '“',
                "rdquo" => '”',
                _ => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            })
        });
        match (found, end) {
            (Some(letter), Some(end)) => {
                out.push(letter);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_become_paragraphs() {
        let html = "<h1>New &amp; old</h1>\n<p>Read <a href=\"https://a.net/x\">this <strong>now</strong></a>, a_b.</p><ul>\n<li>One</li>\n<li>Two <strong> bold </strong>x\n<ul><li><code>/give</code></li></ul>\n</li><li>Three</li></ul><img src=\"/images/a.png\"><p></p><script>no</script>end";
        assert_eq!(
            blocks(html),
            [
                Block::Heading { level: 1, text: "New & old".into() },
                Block::Text("Read [this **now**](https://a.net/x), a\\_b.".into()),
                Block::Item { level: 1, text: "One".into() },
                Block::Item { level: 1, text: "Two **bold** x".into() },
                Block::Item { level: 2, text: "/give".into() },
                Block::Item { level: 1, text: "Three".into() },
                Block::Picture("https://launchercontent.mojang.com/images/a.png".into()),
                Block::Text("end".into()),
            ]
        );
        assert_eq!(blocks("<p>a<strong> </strong>b</p>"), [Block::Text("a b".into())]);
        assert_eq!(decode("&#39;&#x41;&bogus;&"), "'A&bogus;&");
    }

    #[test]
    fn lists_every_version_newest_first() {
        let answer = serde_json::json!({"entries": [
            {"title": "Minecraft: Java Edition 1.21", "version": "1.21", "type": "release", "image": {"url": "/images/b.jpg"}, "contentPath": "v2/javaPatchNotes/b.json", "date": "2024-06-13T08:24:03Z"},
            {"title": "Minecraft: Java Edition 26.4.1", "version": "26.4.1", "type": "release", "image": {"url": "/images/a.jpg"}, "contentPath": "v2/javaPatchNotes/a.json", "date": "2026-12-17T14:36:40Z"},
            {"title": "broken"}
        ]});
        let notes = parse_list(&answer);
        assert_eq!(notes.iter().map(|x| x.version.as_str()).collect::<Vec<_>>(), ["26.4.1", "1.21"]);
        assert_eq!(notes[0].picture.as_deref(), Some("https://launchercontent.mojang.com/images/a.jpg"));
        assert_eq!(page(&notes[0]), "https://www.minecraft.net/pt-br/article/minecraft-java-edition-26-4-1");
    }
}
