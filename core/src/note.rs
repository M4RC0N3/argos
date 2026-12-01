//! A note's text as the native document tab draws it: a list of typed blocks and spans, never
//! HTML. The page makes an element of its own for each one and never sets markup from the note, so
//! nothing in a note runs, styles the window or reaches the network: raw HTML is shown as the text
//! it is, a picture is a link to its file, and only a web address leaves the window. The links are
//! sorted here (to the web, to another note, to a wikilink's note, to a file, to a heading of the
//! same note); where each opens is the link rule's (`document::shown`, `link::target`), asked when
//! he clicks. The parser is pulldown-cmark, with no feature that writes HTML.

use std::collections::BTreeMap;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::canonical_combining_class;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};
use serde::Serialize;

use crate::document::is_markdown;
use crate::link::has_scheme;

/// The deepest a block sits inside quotes and lists; deeper ones are kept at this depth, so a
/// note of a thousand nested quotes never makes a tree the page (or the serializer) walks that deep.
pub const DEPTH_MAX: usize = 16;

/// The most marks (strong, emphasis, strike, link) one inside another in a line; deeper ones keep
/// their words and lose the mark, for the same reason as `DEPTH_MAX`.
pub const MARKS_MAX: usize = 16;

/// The most parts (blocks, items, cells and spans) of a note that cross to the page: past them,
/// the tree the window's WebKit would hold grows by tens of megabytes (2 MiB of `*a` made 44 MB of
/// JSON, review of #197). A long plan has a few thousand.
pub const NODES_MAX: usize = 50_000;

/// A note with more than `NODES_MAX` parts.
pub const TOO_MANY: &str = "O documento tem partes demais para a coluna.";

/// A note, ready to draw: its title, when it opens with a first-level heading, and its blocks.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub title: Option<String>,
    pub blocks: Vec<Block>,
    /// Where each wikilink of the note leads, by its name as written: the note's path on disk, or
    /// none when no note has that name (`wiki`). Filled by the shell, which reads the disk; a name
    /// left out is one the shell did not look for.
    pub wikis: BTreeMap<String, Option<String>>,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    /// `id` is the slug a link to `#…` in the same note finds.
    Heading {
        level: u8,
        id: String,
        spans: Vec<Span>,
    },
    Paragraph {
        spans: Vec<Span>,
    },
    /// `start` is the first number of an ordered list; none for a list of bullets.
    List {
        start: Option<u64>,
        items: Vec<Item>,
    },
    Code {
        lang: Option<String>,
        text: String,
    },
    Quote {
        blocks: Vec<Block>,
    },
    /// An Obsidian callout or a GitHub alert (`> [!note] Title`): the label it shows, the tone the
    /// page colors it by, and what is inside it.
    Callout {
        tone: Tone,
        label: String,
        blocks: Vec<Block>,
    },
    /// `align` is each column's, as the line under the head says.
    Table {
        align: Vec<Align>,
        head: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
    },
    Rule,
}

/// The alignment of a table's column.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

/// An item of a list: `task` is its box, checked or not, when it has one.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

/// The colors of the terminal's cards, by who the callout is for.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// Terracotta: something not to miss.
    Call,
    /// Gold: a question, a decision.
    Gold,
    /// Sea green: a note, a tip, a reminder.
    Sea,
    /// Any other label.
    Plain,
}

#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Span {
    Text { text: String },
    Code { text: String },
    Strong { spans: Vec<Span> },
    Emphasis { spans: Vec<Span> },
    Strike { spans: Vec<Span> },
    Link { to: LinkTo, spans: Vec<Span> },
    Break,
}

/// Where a link in a note points, as it is written in it: the place on disk is found when he
/// clicks, from the note's own folder.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LinkTo {
    /// An `http` or `https` address: the browser's.
    Web { url: String },
    /// Another `.md`, by its path as written (decoded), with the heading after `#` set apart.
    Note {
        path: String,
        anchor: Option<String>,
    },
    /// `[[name]]` or `[[name|shown]]`: the note of that name.
    Wiki { name: String },
    /// Any other file, a picture's included, by its path as written (decoded).
    File { path: String },
    /// A heading of the same note.
    Anchor { id: String },
}

/// The note's blocks; any text is a note, and nothing in it fails.
pub fn parse(text: &str) -> Note {
    build(text).0
}

/// The note and whether it had more than `NODES_MAX` parts, whose rest was not kept.
fn build(text: &str) -> (Note, bool) {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_WIKILINKS;
    let mut build = Build::default();
    for event in Parser::new_ext(text, options) {
        build.event(event);
    }
    let over = build.nodes > NODES_MAX;
    let blocks = build.finish();
    let title = match blocks.first() {
        Some(Block::Heading {
            level: 1, spans, ..
        }) => Some(plain(spans).trim().to_string()),
        _ => None,
    };
    (
        Note {
            title,
            blocks,
            wikis: BTreeMap::new(),
        },
        over,
    )
}

/// The note's blocks for the page, or the phrase that says it has too many parts to cross.
pub fn read(text: &str) -> Result<Note, String> {
    match build(text) {
        (_, true) => Err(TOO_MANY.into()),
        (note, false) => Ok(note),
    }
}

/// Where a wikilink leads: `[[#seção]]` is a heading of this same note, by its slug, as the
/// duck-os reads it; any other is the note of that name. None for an empty one.
fn wiki_to(dest: &str) -> Option<LinkTo> {
    let name = dest.trim();
    match name.strip_prefix('#') {
        Some(heading) => {
            let id = slug(heading);
            (!id.is_empty()).then_some(LinkTo::Anchor { id })
        }
        None => (!name.is_empty()).then(|| LinkTo::Wiki { name: name.into() }),
    }
}

/// What a link's destination is; none for a scheme that is not the web's (`mailto:`,
/// `javascript:`, `vscode:`, `file:`), whose words stay as text.
pub fn link_to(dest: &str) -> Option<LinkTo> {
    let dest = dest.trim();
    if let Some(id) = dest.strip_prefix('#') {
        return (!id.is_empty()).then(|| LinkTo::Anchor { id: unpercent(id) });
    }
    let lower = dest.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(LinkTo::Web { url: dest.into() });
    }
    // Decoded before the scheme is asked: `javascript%3A` and `%68ttps:` are schemes in disguise,
    // and `//host/…` is another machine's address, not a path here.
    let decoded = unpercent(dest);
    if dest.is_empty() || has_scheme(&decoded) || decoded.starts_with("//") {
        return None;
    }
    let (path, anchor) = match dest.split_once('#') {
        Some((path, anchor)) => (path, (!anchor.is_empty()).then(|| unpercent(anchor))),
        None => (dest, None),
    };
    let path = unpercent(path);
    Some(if is_markdown(&path) {
        LinkTo::Note { path, anchor }
    } else {
        LinkTo::File { path }
    })
}

/// A link's destination with its percent escapes decoded and nothing else: a `+` in a path is a
/// plus (`c++.md`), not a space as in a query.
fn unpercent(text: &str) -> String {
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let pair = (bytes[i] == b'%')
            .then(|| Some(hex(*bytes.get(i + 1)?)? << 4 | hex(*bytes.get(i + 2)?)?))
            .flatten();
        match pair {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The id a heading is found by, as the duck-os makes it (`app/wiki/slugs.py`), the form his wiki
/// writes its anchors in: the accents dropped (NFD, without the combining marks), lower case, only
/// letters, digits, `_`, `-` and spaces kept, the ends trimmed and each run of spaces one `-`. A
/// `-` written stays, so `a - b` is `a---b`. Letters and digits are Rust's (`is_alphanumeric`),
/// which for a few scripts' spacing marks says yes where Python's `\w` says no.
pub fn slug(text: &str) -> String {
    // Python's `str.isspace`, which `\s` and `strip` read: Rust's whitespace and the four separators.
    let space = |c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c);
    let kept: String = text
        .nfd()
        .filter(|c| canonical_combining_class(*c) == 0)
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || space(*c))
        .collect();
    let mut out = String::new();
    let mut gap = false;
    for c in kept.trim_matches(space).chars() {
        if space(c) {
            gap = true;
            continue;
        }
        if gap {
            out.push('-');
            gap = false;
        }
        out.push(c);
    }
    out
}

/// The words of spans, with their marks gone.
fn plain(spans: &[Span]) -> String {
    let mut out = String::new();
    for span in spans {
        match span {
            Span::Text { text } | Span::Code { text } => out.push_str(text),
            Span::Strong { spans }
            | Span::Emphasis { spans }
            | Span::Strike { spans }
            | Span::Link { spans, .. } => out.push_str(&plain(spans)),
            Span::Break => out.push(' '),
        }
    }
    out.replace('\n', " ")
}

/// The tone of a callout, by its kind's word (Obsidian's, GitHub's and his own words).
fn tone(kind: &str) -> Tone {
    match kind {
        "warning" | "caution" | "danger" | "error" | "bug" | "failure" | "fail" | "attention"
        | "atenção" | "atencao" | "cuidado" | "perigo" => Tone::Call,
        "question" | "help" | "faq" | "important" | "decisão" | "decisao" | "pergunta" => {
            Tone::Gold
        }
        "note" | "info" | "tip" | "hint" | "todo" | "success" | "check" | "done" | "abstract"
        | "summary" | "tldr" | "example" | "nota" | "dica" | "lembrete" => Tone::Sea,
        _ => Tone::Plain,
    }
}

/// A quote whose first line is `[!kind] label` is a callout; any other is a quote.
fn quote_or_callout(mut blocks: Vec<Block>) -> Block {
    let Some(Block::Paragraph { spans }) = blocks.first_mut() else {
        return Block::Quote { blocks };
    };
    let Some(Span::Text { text }) = spans.first() else {
        return Block::Quote { blocks };
    };
    let Some((kind, after)) = text
        .strip_prefix("[!")
        .and_then(|rest| rest.split_once(']'))
    else {
        return Block::Quote { blocks };
    };
    if kind.is_empty()
        || !kind
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    {
        return Block::Quote { blocks };
    }
    let kind = kind.to_lowercase();
    let (line, body) = match after.split_once('\n') {
        Some((line, body)) => (line.trim().to_string(), Some(body.to_string())),
        None => (after.trim().to_string(), None),
    };
    let label = if line.is_empty() {
        let mut chars = kind.chars();
        chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    } else {
        line
    };
    // What came after the first line stays in the first paragraph; with nothing, it goes.
    match body {
        Some(body) if !body.trim().is_empty() => spans[0] = Span::Text { text: body },
        _ => {
            spans.remove(0);
        }
    }
    if spans.is_empty() {
        blocks.remove(0);
    }
    Block::Callout {
        tone: tone(&kind),
        label,
        blocks,
    }
}

/// What holds blocks while the events come: the note, a quote, a list and its items, a table, a
/// code block, the front matter, and a container kept flat past `DEPTH_MAX`.
enum Holder {
    Root,
    Quote,
    List {
        start: Option<u64>,
        items: Vec<Item>,
    },
    Item {
        task: Option<bool>,
    },
    Table {
        align: Vec<Align>,
        head: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
        row: Vec<Vec<Span>>,
    },
    Code {
        lang: Option<String>,
        text: String,
    },
    Skip,
}

struct Frame {
    holder: Holder,
    blocks: Vec<Block>,
    /// Words with no paragraph around them (a tight list's item): a paragraph when a block starts.
    loose: Vec<Span>,
}

impl Frame {
    fn new(holder: Holder) -> Frame {
        Frame {
            holder,
            blocks: Vec::new(),
            loose: Vec::new(),
        }
    }

    /// The loose words become a paragraph, one part more in `nodes`: past `NODES_MAX`, dropped.
    fn settle(&mut self, nodes: &mut usize) {
        if !self.loose.is_empty() {
            let spans = std::mem::take(&mut self.loose);
            *nodes += 1;
            if *nodes <= NODES_MAX {
                self.blocks.push(Block::Paragraph { spans });
            }
        }
    }
}

/// What holds spans while the events come.
enum Mark {
    /// A paragraph, counted when it opens: `true` when it came under the cap and is kept.
    Paragraph(bool),
    /// A heading of this level, counted when it opens, as a paragraph.
    Heading(u8, bool),
    Cell,
    Strong,
    Emphasis,
    Strike,
    Link(Option<LinkTo>),
}

/// The note's blocks while the events come. Every count is kept as it changes, never by walking
/// the stacks, and nothing is pushed past a cap: a quote, a list, an item or a mark past it is only
/// counted, and its words go to the one holding it. Those are always the innermost open ones, so
/// the next end of their kind is theirs.
struct Build {
    frames: Vec<Frame>,
    marks: Vec<(Mark, Vec<Span>)>,
    /// Quotes and lists open in `frames`.
    depth: usize,
    /// Strong, emphasis, strike and link marks open in `marks`.
    inline: usize,
    /// Quotes and lists past `DEPTH_MAX`, items of a list past it, and marks past `MARKS_MAX`.
    flat_blocks: usize,
    flat_items: usize,
    flat_marks: usize,
    /// Parts kept so far; past `NODES_MAX`, nothing more is kept.
    nodes: usize,
}

impl Default for Build {
    fn default() -> Build {
        Build {
            frames: vec![Frame::new(Holder::Root)],
            marks: Vec::new(),
            depth: 0,
            inline: 0,
            flat_blocks: 0,
            flat_items: 0,
            flat_marks: 0,
            nodes: 0,
        }
    }
}

/// A span at the end of a list, with a text beside a text joined into one.
fn push(spans: &mut Vec<Span>, span: Span) {
    if let (Some(Span::Text { text }), Span::Text { text: more }) = (spans.last_mut(), &span) {
        text.push_str(more);
        return;
    }
    spans.push(span);
}

impl Build {
    /// The loose words of the top frame become a paragraph, counted.
    fn settle_top(&mut self) {
        let nodes = &mut self.nodes;
        if let Some(top) = self.frames.last_mut() {
            top.settle(nodes);
        }
    }

    fn top(&mut self) -> &mut Frame {
        self.frames
            .last_mut()
            .expect("the root frame is never taken")
    }

    /// One part more: false once past `NODES_MAX`, and the part is not kept.
    fn count(&mut self) -> bool {
        self.nodes += 1;
        self.nodes <= NODES_MAX
    }

    fn span(&mut self, span: Span) {
        if !self.count() {
            return;
        }
        if let Some((_, spans)) = self.marks.last_mut() {
            push(spans, span);
            return;
        }
        let top = self.top();
        match top.holder {
            Holder::Skip | Holder::Code { .. } | Holder::Table { .. } | Holder::List { .. } => {}
            _ => push(&mut top.loose, span),
        }
    }

    fn block(&mut self, block: Block) {
        // The loose words before it are a paragraph first, in their order and counted.
        self.settle_top();
        if !self.count() {
            return;
        }
        self.place(block);
    }

    /// A block already counted (a paragraph or a heading, when it opened) goes to its holder.
    fn place(&mut self, block: Block) {
        self.settle_top();
        let top = self.top();
        match top.holder {
            Holder::Root | Holder::Quote | Holder::Item { .. } => top.blocks.push(block),
            _ => {}
        }
    }

    /// A container starts: whatever words were loose before it are a paragraph.
    fn open(&mut self, holder: Holder) {
        self.settle_top();
        if matches!(holder, Holder::Quote | Holder::List { .. }) {
            self.depth += 1;
        }
        self.frames.push(Frame::new(holder));
    }

    fn close(&mut self) -> Frame {
        let mut frame = self.frames.pop().expect("an end always has its start");
        frame.settle(&mut self.nodes);
        if matches!(frame.holder, Holder::Quote | Holder::List { .. }) {
            self.depth -= 1;
        }
        frame
    }

    /// A container's blocks go to the one holding it (a note cut short).
    fn spill(&mut self, frame: Frame) {
        for block in frame.blocks {
            self.block(block);
        }
    }

    /// Before a paragraph or a heading is counted: the loose words before it are counted first.
    fn mark_opening(&mut self) {
        if self.marks.is_empty() {
            self.settle_top();
        }
    }

    /// A block mark (paragraph, heading, cell): the loose words before it are a paragraph.
    fn mark(&mut self, mark: Mark) {
        if self.marks.is_empty() {
            self.settle_top();
        }
        self.marks.push((mark, Vec::new()));
    }

    /// A mark in a line: inside a tight item it joins the loose words, so nothing settles; past
    /// `MARKS_MAX` it is only counted.
    fn inline_mark(&mut self, mark: Mark) {
        if self.inline >= MARKS_MAX {
            self.flat_marks += 1;
            return;
        }
        self.inline += 1;
        self.marks.push((mark, Vec::new()));
    }

    /// The end of a mark in a line: none for one past the cap, whose words already went up.
    fn inline_unmark(&mut self) -> Option<(Mark, Vec<Span>)> {
        if self.flat_marks > 0 {
            self.flat_marks -= 1;
            return None;
        }
        self.inline -= 1;
        Some(self.unmark())
    }

    fn unmark(&mut self) -> (Mark, Vec<Span>) {
        self.marks.pop().expect("an end always has its start")
    }

    /// A quote or a list starts: past `DEPTH_MAX`, only counted.
    fn open_deep(&mut self, holder: Holder) {
        if self.depth >= DEPTH_MAX {
            self.settle_top();
            self.flat_blocks += 1;
        } else {
            self.open(holder);
        }
    }

    /// The end of a quote or a list past the cap: its words stay where they went.
    fn closed_flat(&mut self) -> bool {
        if self.flat_blocks == 0 {
            return false;
        }
        self.flat_blocks -= 1;
        self.settle_top();
        true
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => {
                if let Holder::Code { text: code, .. } = &mut self.top().holder {
                    code.push_str(&text);
                } else {
                    self.span(Span::Text { text: text.into() });
                }
            }
            Event::Code(text) => self.span(Span::Code { text: text.into() }),
            Event::Html(text) | Event::InlineHtml(text) => {
                self.span(Span::Text { text: text.into() })
            }
            Event::SoftBreak => self.span(Span::Text { text: "\n".into() }),
            Event::HardBreak => self.span(Span::Break),
            Event::Rule => self.block(Block::Rule),
            Event::TaskListMarker(done) => {
                if let Holder::Item { task } = &mut self.top().holder {
                    *task = Some(done);
                }
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            // Counted when they open, so a paragraph opened under the cap is kept and only its
            // words past the cap are dropped: a tree past the cap never grows beyond it.
            Tag::Paragraph | Tag::HtmlBlock => {
                self.mark_opening();
                let kept = self.count();
                self.mark(Mark::Paragraph(kept));
            }
            Tag::Heading { level, .. } => {
                self.mark_opening();
                let kept = self.count();
                self.mark(Mark::Heading(level as u8, kept));
            }
            Tag::BlockQuote(_) => self.open_deep(Holder::Quote),
            Tag::List(start) => self.open_deep(Holder::List {
                start,
                items: Vec::new(),
            }),
            Tag::Item => {
                if matches!(self.top().holder, Holder::List { .. }) {
                    self.open(Holder::Item { task: None });
                } else {
                    // An item of a list past the cap: its words are a paragraph of the holder.
                    self.settle_top();
                    self.flat_items += 1;
                }
            }
            Tag::CodeBlock(kind) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split_whitespace().next().map(str::to_string)
                    }
                    CodeBlockKind::Indented => None,
                };
                self.open(Holder::Code {
                    lang,
                    text: String::new(),
                });
            }
            Tag::Table(columns) => self.open(Holder::Table {
                align: columns
                    .iter()
                    .map(|column| match column {
                        Alignment::None => Align::None,
                        Alignment::Left => Align::Left,
                        Alignment::Center => Align::Center,
                        Alignment::Right => Align::Right,
                    })
                    .collect(),
                head: Vec::new(),
                rows: Vec::new(),
                row: Vec::new(),
            }),
            Tag::TableHead | Tag::TableRow => {
                if let Holder::Table { row, .. } = &mut self.top().holder {
                    row.clear();
                }
            }
            Tag::TableCell => self.mark(Mark::Cell),
            Tag::Emphasis => self.inline_mark(Mark::Emphasis),
            Tag::Strong => self.inline_mark(Mark::Strong),
            Tag::Strikethrough => self.inline_mark(Mark::Strike),
            Tag::Link {
                link_type,
                dest_url,
                ..
            } => {
                let to = match link_type {
                    LinkType::WikiLink { .. } => wiki_to(&dest_url),
                    // An email address is its words: no scheme but the web's leaves the window.
                    LinkType::Email => None,
                    _ => link_to(&dest_url),
                };
                self.inline_mark(Mark::Link(to));
            }
            Tag::Image { dest_url, .. } => self.inline_mark(Mark::Link(link_to(&dest_url))),
            Tag::MetadataBlock(_) => self.open(Holder::Skip),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::HtmlBlock => {
                let (mark, mut spans) = self.unmark();
                if let Some(Span::Text { text }) = spans.last_mut() {
                    let kept = text.trim_end_matches('\n').len();
                    text.truncate(kept);
                }
                if matches!(mark, Mark::Paragraph(true)) && !spans.is_empty() {
                    self.place(Block::Paragraph { spans });
                }
            }
            TagEnd::Heading(_) => {
                if let (Mark::Heading(level, true), spans) = self.unmark() {
                    let id = slug(&plain(&spans));
                    self.place(Block::Heading { level, id, spans });
                }
            }
            TagEnd::BlockQuote(_) => {
                if self.closed_flat() {
                    return;
                }
                let frame = self.close();
                match frame.holder {
                    Holder::Quote => self.block(quote_or_callout(frame.blocks)),
                    _ => self.spill(frame),
                }
            }
            TagEnd::List(_) => {
                if self.closed_flat() {
                    return;
                }
                let frame = self.close();
                match frame.holder {
                    Holder::List { start, items } => self.block(Block::List { start, items }),
                    _ => self.spill(frame),
                }
            }
            TagEnd::Item => {
                if self.flat_items > 0 {
                    self.flat_items -= 1;
                    self.settle_top();
                    return;
                }
                let frame = self.close();
                match frame.holder {
                    Holder::Item { task } => {
                        if !self.count() {
                            return;
                        }
                        if let Holder::List { items, .. } = &mut self.top().holder {
                            items.push(Item {
                                task,
                                blocks: frame.blocks,
                            });
                        }
                    }
                    _ => self.spill(frame),
                }
            }
            TagEnd::CodeBlock => {
                if let Holder::Code { lang, text } = self.close().holder {
                    self.block(Block::Code { lang, text });
                }
            }
            TagEnd::TableHead => {
                if let Holder::Table { head, row, .. } = &mut self.top().holder {
                    *head = std::mem::take(row);
                }
            }
            TagEnd::TableRow => {
                if let Holder::Table { rows, row, .. } = &mut self.top().holder {
                    rows.push(std::mem::take(row));
                }
            }
            TagEnd::TableCell => {
                let (_, spans) = self.unmark();
                if let Holder::Table { row, .. } = &mut self.top().holder {
                    row.push(spans);
                }
            }
            TagEnd::Table => {
                if let Holder::Table {
                    align, head, rows, ..
                } = self.close().holder
                {
                    self.block(Block::Table { align, head, rows });
                }
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                let Some((mark, spans)) = self.inline_unmark() else {
                    return;
                };
                match mark {
                    Mark::Strong => self.span(Span::Strong { spans }),
                    Mark::Strike => self.span(Span::Strike { spans }),
                    Mark::Emphasis => self.span(Span::Emphasis { spans }),
                    _ => {
                        for span in spans {
                            self.span(span);
                        }
                    }
                }
            }
            TagEnd::Link | TagEnd::Image => match self.inline_unmark() {
                Some((Mark::Link(Some(to)), spans)) => self.span(Span::Link { to, spans }),
                Some((_, spans)) => {
                    for span in spans {
                        self.span(span);
                    }
                }
                None => {}
            },
            TagEnd::MetadataBlock(_) => {
                self.close();
            }
            _ => {}
        }
    }

    fn finish(mut self) -> Vec<Block> {
        // Marks left open by a note cut short are words of the last block.
        while let Some((_, spans)) = self.marks.pop() {
            for span in spans {
                self.span(span);
            }
        }
        while self.frames.len() > 1 {
            let frame = self.close();
            self.spill(frame);
        }
        self.close().blocks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::DOCUMENT_MAX;

    fn text(t: &str) -> Span {
        Span::Text { text: t.into() }
    }

    fn para(spans: Vec<Span>) -> Block {
        Block::Paragraph { spans }
    }

    #[test]
    fn a_note_becomes_typed_blocks_never_html() {
        let note = parse("# Estufa do quintal\n\nO sol bate **cedo** no `muro`.\n\n---\n");
        assert_eq!(note.title.as_deref(), Some("Estufa do quintal"));
        assert_eq!(
            note.blocks,
            [
                Block::Heading {
                    level: 1,
                    id: "estufa-do-quintal".into(),
                    spans: vec![text("Estufa do quintal")],
                },
                para(vec![
                    text("O sol bate "),
                    Span::Strong {
                        spans: vec![text("cedo")]
                    },
                    text(" no "),
                    Span::Code {
                        text: "muro".into()
                    },
                    text("."),
                ]),
                Block::Rule,
            ]
        );
    }

    #[test]
    fn raw_html_is_shown_as_the_text_it_is() {
        // Mutation: HTML passed through -> a note runs a script or loads from the network.
        let note = parse("<script>alert(1)</script>\n\nUm <img src=x onerror=y> no meio.\n");
        let json = serde_json::to_string(&note).unwrap();
        assert!(json.contains("<script>alert(1)</script>"), "{json}");
        assert!(json.contains("<img src=x onerror=y>"), "{json}");
        for block in &note.blocks {
            assert!(
                matches!(block, Block::Paragraph { .. }),
                "raw HTML is a paragraph of text: {block:?}"
            );
        }
    }

    #[test]
    fn the_title_is_the_first_heading_only_when_the_note_opens_with_it() {
        assert_eq!(parse("# Um\n\n# Dois\n").title.as_deref(), Some("Um"));
        assert_eq!(parse("Texto antes.\n\n# Depois\n").title, None);
        assert_eq!(parse("## Seção\n").title, None);
        // The front matter is not drawn, and does not count as what the note opens with.
        let note = parse("---\natualizado: 28/11\n---\n# Com cabeçalho\n");
        assert_eq!(note.title.as_deref(), Some("Com cabeçalho"));
        assert_eq!(note.blocks.len(), 1);
        // The title is the heading's words, with its marks gone.
        assert_eq!(
            parse("# Plano *de* `obra`\n").title.as_deref(),
            Some("Plano de obra")
        );
    }

    #[test]
    fn lists_keep_their_numbers_and_their_boxes() {
        let note = parse("3. três\n4. quatro\n\n- [x] feito\n- [ ] aberto\n- solto\n  - dentro\n");
        let [
            Block::List { start, items },
            Block::List {
                start: none,
                items: bullets,
            },
        ] = &note.blocks[..]
        else {
            panic!("{:?}", note.blocks)
        };
        assert_eq!(*start, Some(3));
        assert_eq!(items.len(), 2);
        assert_eq!(*none, None);
        let tasks: Vec<_> = bullets.iter().map(|i| i.task).collect();
        assert_eq!(tasks, [Some(true), Some(false), None]);
        // A list inside an item is a block of the item.
        assert!(matches!(
            bullets[2].blocks.last(),
            Some(Block::List { start: None, .. })
        ));
    }

    #[test]
    fn code_keeps_its_language_and_every_character() {
        let note = parse("```sh\nrega --zona norte\n  <b>&amp;\n```\n\n    recuado\n");
        assert_eq!(
            note.blocks,
            [
                Block::Code {
                    lang: Some("sh".into()),
                    text: "rega --zona norte\n  <b>&amp;\n".into(),
                },
                Block::Code {
                    lang: None,
                    text: "recuado\n".into(),
                },
            ]
        );
    }

    #[test]
    fn a_callout_has_its_label_and_its_tone() {
        let note = parse("> [!lembrete] Antes do vaso\n> Dois dias secando.\n");
        assert_eq!(
            note.blocks,
            [Block::Callout {
                tone: Tone::Sea,
                label: "Antes do vaso".into(),
                blocks: vec![para(vec![text("Dois dias secando.")])],
            }]
        );
        // With no title, the label is the kind's word, with a capital.
        let note = parse("> [!atenção]\n> Sem aterramento.\n");
        assert!(matches!(
            &note.blocks[..],
            [Block::Callout { tone: Tone::Call, label, .. }] if label == "Atenção"
        ));
        // The GitHub alerts are callouts too.
        let note = parse("> [!WARNING]\n> Cuidado.\n");
        assert!(matches!(
            &note.blocks[..],
            [Block::Callout { tone: Tone::Call, label, .. }] if label == "Warning"
        ));
        let note = parse("> [!question] Qual madeira?\n> Pinus ou eucalipto.\n");
        assert!(matches!(
            &note.blocks[..],
            [Block::Callout {
                tone: Tone::Gold,
                ..
            }]
        ));
        let note = parse("> [!receita] Bolo\n> Farinha.\n");
        assert!(matches!(
            &note.blocks[..],
            [Block::Callout {
                tone: Tone::Plain,
                ..
            }]
        ));
        // A quote that is not a callout stays a quote.
        let note = parse("> Estufa boa é a que você esquece aberta.\n");
        assert!(matches!(&note.blocks[..], [Block::Quote { .. }]));
    }

    #[test]
    fn a_table_has_its_head_and_its_rows() {
        let note = parse("| Planta | Sol |\n|---|---|\n| Alecrim | 6 h |\n| Tomate | 8 h |\n");
        assert_eq!(
            note.blocks,
            [Block::Table {
                align: vec![Align::None, Align::None],
                head: vec![vec![text("Planta")], vec![text("Sol")]],
                rows: vec![
                    vec![vec![text("Alecrim")], vec![text("6 h")]],
                    vec![vec![text("Tomate")], vec![text("8 h")]],
                ],
            }]
        );
    }

    #[test]
    fn links_are_sorted_by_where_they_point() {
        let note = parse(
            "[feira](https://exemplo.com/feira) [plano](prateleiras.md#medidas) \
             [[canteiro]] [[mudas-de-inverno|as mudas]] ![foto](fotos/muro.png) \
             [topo](#o-que-falta) [mail](mailto:a@b.c) [vs](vscode://file/a.md)\n",
        );
        let [Block::Paragraph { spans }] = &note.blocks[..] else {
            panic!("{:?}", note.blocks)
        };
        let links: Vec<_> = spans
            .iter()
            .filter_map(|span| match span {
                Span::Link { to, spans } => Some((to.clone(), spans.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            links,
            [
                (
                    LinkTo::Web {
                        url: "https://exemplo.com/feira".into()
                    },
                    vec![text("feira")]
                ),
                (
                    LinkTo::Note {
                        path: "prateleiras.md".into(),
                        anchor: Some("medidas".into())
                    },
                    vec![text("plano")]
                ),
                (
                    LinkTo::Wiki {
                        name: "canteiro".into()
                    },
                    vec![text("canteiro")]
                ),
                (
                    LinkTo::Wiki {
                        name: "mudas-de-inverno".into()
                    },
                    vec![text("as mudas")]
                ),
                // A picture is a link to its file, by its words: nothing is fetched to draw it.
                (
                    LinkTo::File {
                        path: "fotos/muro.png".into()
                    },
                    vec![text("foto")]
                ),
                (
                    LinkTo::Anchor {
                        id: "o-que-falta".into()
                    },
                    vec![text("topo")]
                ),
            ]
        );
        // Mutation: any scheme taken as a link -> `javascript:` gets a click.
        // The words of a link with no destination stay, as text, and the scheme is not drawn.
        assert!(plain(spans).ends_with("topo mail vs"), "{}", plain(spans));
        let words: String = serde_json::to_string(spans).unwrap();
        assert!(
            !words.contains("mailto:") && !words.contains("vscode:"),
            "{words}"
        );
    }

    #[test]
    fn a_destination_is_read_by_its_kind() {
        assert_eq!(
            link_to("http://localhost:3200/wiki/open?path=/a.md"),
            Some(LinkTo::Web {
                url: "http://localhost:3200/wiki/open?path=/a.md".into()
            })
        );
        assert_eq!(
            link_to("meu%20plano.MD"),
            Some(LinkTo::Note {
                path: "meu plano.MD".into(),
                anchor: None
            })
        );
        assert_eq!(
            link_to("/abs/notas/x.md#"),
            Some(LinkTo::Note {
                path: "/abs/notas/x.md".into(),
                anchor: None
            })
        );
        assert_eq!(
            link_to("../relatorio.pdf"),
            Some(LinkTo::File {
                path: "../relatorio.pdf".into()
            })
        );
        assert_eq!(link_to("javascript:alert(1)"), None);
        assert_eq!(link_to("JavaScript:alert(1)"), None);
        assert_eq!(link_to("file:///etc/passwd"), None);
        assert_eq!(link_to(""), None);
        assert_eq!(link_to("#"), None);
    }

    #[test]
    fn a_heading_is_found_by_its_slug() {
        // The duck-os's own (`app/wiki/slugs.py`), the form his wiki writes its anchors in: no
        // accents, `_` kept, each run of spaces one `-`, and a `-` written stays.
        // Mutation: the accents kept -> `registro.md#d42-…` written by the wiki lands nowhere.
        let cases = [
            ("O que falta", "o-que-falta"),
            ("  Rega, de manhã!  ", "rega-de-manha"),
            ("Fase 2: a obra", "fase-2-a-obra"),
            ("***", ""),
            ("—", ""),
            // The duck-os's own cases.
            (
                "D42: 08/10, V1 com data e critério de aceite",
                "d42-0810-v1-com-data-e-criterio-de-aceite",
            ),
            ("D01 — IA como acelerador", "d01-ia-como-acelerador"),
            // The forms of headings in a second brain, with invented words.
            ("Decisão: usar o `make` (v2)", "decisao-usar-o-make-v2"),
            // Mutation: a written `-` folded with the spaces around it -> `rega-manha-e-tarde`.
            ("Rega - manhã e tarde", "rega---manha-e-tarde"),
            ("Ação--rápida", "acao--rapida"),
            // Mutation: `_` read as a gap -> `snake-case-e-outros`.
            ("snake_case e outros", "snake_case-e-outros"),
            ("Ñandú_2026", "nandu_2026"),
            ("  Título   com   espaços  ", "titulo-com-espacos"),
            ("🚀 Lançamento da horta", "lancamento-da-horta"),
            ("Seção 3.2 — notas/ideias", "secao-32-notasideias"),
            ("Etapa 1 – medir", "etapa-1-medir"),
            ("Plano → feito", "plano-feito"),
            ("50% do canteiro & 2+2", "50-do-canteiro-22"),
            ("“Aspas” e 'apóstrofo'", "aspas-e-apostrofo"),
            ("Mudas: de 1 a 10 (fase #3)", "mudas-de-1-a-10-fase-3"),
            ("ÇÃO", "cao"),
            ("Ünïcode ß", "unicode-ß"),
            // Mutation: the combining marks kept -> a mark Rust counts as a letter (U+0345, after
            // NFD of `ᾳ`) stays in the id, where the duck-os drops it.
            ("Ode à ᾳ", "ode-a-α"),
            // Python's `isspace` also says yes to the four separators, which Rust's does not.
            // Mutation: Rust's whitespace alone -> `regamanha`, `\u{1f}horta\u{1d}`, `fase2`.
            ("Rega\u{1c}manhã", "rega-manha"),
            ("\u{1f}Horta\u{1d}", "horta"),
            ("Fase\u{1e}\u{1f}2", "fase-2"),
        ];
        for (heading, id) in cases {
            assert_eq!(slug(heading), id, "{heading}");
        }
    }

    #[test]
    fn a_wikilink_to_no_heading_is_its_words() {
        // `[[#]]` names no heading: no link, its words stay.
        // Mutation: the empty anchor kept -> a link that scrolls nowhere.
        for text in [
            "Veja [[#]] aqui\n",
            "Veja [[# ]] aqui\n",
            "Veja [[#—]] aqui\n",
        ] {
            let note = parse(text);
            let Block::Paragraph { spans } = &note.blocks[0] else {
                panic!("{:?}", note.blocks)
            };
            assert!(
                !spans.iter().any(|s| matches!(s, Span::Link { .. })),
                "{text}: {spans:?}"
            );
        }
    }

    #[test]
    fn a_deep_note_is_kept_shallow() {
        // Mutation: no cap on the depth -> a note of nested quotes overflows the stack that walks it.
        let deep = ">".repeat(5000) + " fundo\n";
        let note = parse(&deep);
        fn depth(blocks: &[Block]) -> usize {
            blocks
                .iter()
                .map(|block| match block {
                    Block::Quote { blocks } | Block::Callout { blocks, .. } => 1 + depth(blocks),
                    Block::List { items, .. } => {
                        1 + items.iter().map(|i| depth(&i.blocks)).max().unwrap_or(0)
                    }
                    _ => 0,
                })
                .max()
                .unwrap_or(0)
        }
        assert!(depth(&note.blocks) <= DEPTH_MAX, "{}", depth(&note.blocks));
        let json = serde_json::to_string(&note).unwrap();
        assert!(json.contains("fundo"));
        let list = "- a\n".to_string()
            + &(1..400)
                .map(|n| format!("{}- a\n", "  ".repeat(n)))
                .collect::<String>();
        let note = parse(&list);
        assert!(depth(&note.blocks) <= DEPTH_MAX);
        // Every item's words stay, past the cap too.
        // Mutation: an item past the cap dropped, or one kept as an item -> the count is off.
        assert_eq!(words(&note.blocks).matches('a').count(), 400);
        let quotes = (1..=40)
            .map(|n| format!("{} q{n}\n\n", ">".repeat(n)))
            .collect::<String>();
        let all = words(&parse(&quotes).blocks);
        assert!(
            (1..=40).all(|n| all.contains(&format!("q{n} ")) || all.ends_with(&format!("q{n}"))),
            "{all}"
        );
    }

    /// Every word of the blocks, in order, separated by spaces.
    fn words(blocks: &[Block]) -> String {
        let mut out = String::new();
        for block in blocks {
            match block {
                Block::Heading { spans, .. } | Block::Paragraph { spans } => {
                    out.push_str(&plain(spans));
                    out.push(' ');
                }
                Block::Quote { blocks } | Block::Callout { blocks, .. } => {
                    out.push_str(&words(blocks))
                }
                Block::List { items, .. } => {
                    for item in items {
                        out.push_str(&words(&item.blocks));
                    }
                }
                Block::Code { text, .. } => out.push_str(text),
                Block::Table { .. } | Block::Rule => {}
            }
        }
        out
    }

    #[test]
    fn a_mark_in_a_tight_item_keeps_the_item_one_paragraph() {
        // Mutation: the loose words settled when a mark opens -> the item splits at its mark.
        let note = parse("- a **b** c\n- Nunca nas folhas das [[mudas-de-inverno]].\n");
        let [Block::List { items, .. }] = &note.blocks[..] else {
            panic!("{:?}", note.blocks)
        };
        assert_eq!(
            items[0].blocks,
            [para(vec![
                text("a "),
                Span::Strong {
                    spans: vec![text("b")]
                },
                text(" c"),
            ])]
        );
        assert_eq!(items[1].blocks.len(), 1, "{:?}", items[1].blocks);
    }

    #[test]
    fn a_note_at_the_cap_parses_in_linear_time() {
        // Mutation: the depth counted by walking the stack, or frames pushed past the cap -> a
        // note of 2 MiB takes minutes.
        let size = DOCUMENT_MAX as usize;
        for deep in [
            ">".repeat(size),
            "*".repeat(size),
            "- ".repeat(size / 2),
            "![".repeat(size / 4) + &"](a)".repeat(size / 8),
        ] {
            let start = std::time::Instant::now();
            let note = parse(&deep);
            serde_json::to_string(&note).unwrap();
            assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
        }
    }

    #[test]
    fn a_disguised_scheme_or_another_host_is_no_link() {
        assert_eq!(link_to("javascript%3Aalert(1)"), None);
        assert_eq!(link_to("%68ttps://exemplo.com"), None);
        assert_eq!(link_to("//exemplo.com/a.md"), None);
        // Only percent is decoded: a plus is a plus.
        assert_eq!(
            link_to("notas/c++.md"),
            Some(LinkTo::Note {
                path: "notas/c++.md".into(),
                anchor: None
            })
        );
        // An email autolink is its words.
        let note = parse("Escreva para <alguem@exemplo.com> hoje.\n");
        assert_eq!(
            note.blocks,
            [para(vec![text("Escreva para alguem@exemplo.com hoje.")])]
        );
    }

    #[test]
    fn breaks_strike_and_emphasis_are_kept() {
        let note = parse("um  \ndois ~~velho~~ *novo*\n");
        assert_eq!(
            note.blocks,
            [para(vec![
                text("um"),
                Span::Break,
                text("dois "),
                Span::Strike {
                    spans: vec![text("velho")]
                },
                text(" "),
                Span::Emphasis {
                    spans: vec![text("novo")]
                },
            ])]
        );
    }

    #[test]
    fn any_text_is_a_note_and_nothing_in_it_fails() {
        for odd in [
            "",
            "\n\n\n",
            "- [ ] \n- [x]\n",
            "> - a\n>   > b\n>     - c\n",
            "- item\n\n  | a | b |\n  |---|---|\n  | `x` | [l](y.md) |\n",
            "<div>\n\n*dentro*\n\n</div>\n",
            "[[]] [[ ]] [](  ) ![]() [x]()",
            "**sem fim e _também",
            "```\nnunca fechado\n",
            "---\ntitulo: só cabeçalho\n",
            "# \n## ##\n",
            "> [!]\n> [!x y] z\n> [!ok\n",
            "\u{feff}# Com marca\n",
            "| só | cabeça |\n|---|---|\n",
        ] {
            let note = parse(odd);
            serde_json::to_string(&note).unwrap();
        }
        // The words of what could not be a link or a callout stay.
        let json = serde_json::to_string(&parse("> [!x y] z\n")).unwrap();
        assert!(json.contains("[!x y] z"), "{json}");
        let json = serde_json::to_string(&parse("**sem fim")).unwrap();
        assert!(json.contains("sem fim"), "{json}");
    }

    #[test]
    fn deep_marks_in_a_line_are_kept_shallow() {
        // Mutation: no cap on the marks in a line -> thousands of nested emphases or pictures
        // inside pictures overflow the stack that reads their words or writes them out.
        fn depth(spans: &[Span]) -> usize {
            spans
                .iter()
                .map(|span| match span {
                    Span::Strong { spans }
                    | Span::Emphasis { spans }
                    | Span::Strike { spans }
                    | Span::Link { spans, .. } => 1 + depth(spans),
                    _ => 0,
                })
                .max()
                .unwrap_or(0)
        }
        let stars = "*".repeat(6000);
        let tildes = "~~".repeat(2000);
        let pictures = "![".repeat(3000) + "fundo" + &"](a.png)".repeat(3000);
        for deep in [
            format!("{stars}fundo{stars}\n"),
            format!("{tildes}fundo{tildes}\n"),
            format!("{pictures}\n"),
            format!("# {stars}fundo{stars}\n"),
        ] {
            let note = parse(&deep);
            let spans: Vec<&Vec<Span>> = note
                .blocks
                .iter()
                .filter_map(|block| match block {
                    Block::Paragraph { spans } | Block::Heading { spans, .. } => Some(spans),
                    _ => None,
                })
                .collect();
            for spans in spans {
                assert!(depth(spans) <= MARKS_MAX, "{}", depth(spans));
            }
            let json = serde_json::to_string(&note).unwrap();
            assert!(json.contains("fundo"));
        }
    }

    #[test]
    fn a_note_with_too_many_parts_never_crosses_to_the_page() {
        // Measured in the review of #197: 2 MiB of `*a` made 44 MB of JSON for the window's WebKit.
        // Mutation: no cap on the parts -> the whole tree crosses.
        let many = "*a* ".repeat(60_000);
        assert_eq!(read(&many), Err(TOO_MANY.into()));
        let items = "- a\n".repeat(NODES_MAX);
        assert_eq!(read(&items), Err(TOO_MANY.into()));
        // What is built past the cap is not kept, so the shell never holds the whole tree either.
        // Mutation: the count always under the cap, or a part counted and kept -> more parts.
        assert!(parts(&parse(&many).blocks) <= NODES_MAX);
        assert!(parts(&parse(&items).blocks) <= NODES_MAX);
        // Mutation: a heading not counted when it opens, or kept past the cap -> more parts.
        assert!(parts(&parse(&"# a\n".repeat(NODES_MAX)).blocks) <= NODES_MAX);
        // A note of the size of a long plan reads whole.
        let plan = (0..300)
            .map(|n| format!("## Parte {n}\n\nTexto com **negrito**, `código` e [[nota-{n}]].\n\n- um\n- dois\n"))
            .collect::<String>();
        let read_plan = read(&plan).unwrap();
        assert_eq!(read_plan.blocks.len(), 900);
    }

    /// Every part of the blocks: each block, item and span.
    fn parts(blocks: &[Block]) -> usize {
        fn of_spans(spans: &[Span]) -> usize {
            spans
                .iter()
                .map(|span| {
                    1 + match span {
                        Span::Strong { spans }
                        | Span::Emphasis { spans }
                        | Span::Strike { spans }
                        | Span::Link { spans, .. } => of_spans(spans),
                        _ => 0,
                    }
                })
                .sum()
        }
        blocks
            .iter()
            .map(|block| {
                1 + match block {
                    Block::Heading { spans, .. } | Block::Paragraph { spans } => of_spans(spans),
                    Block::Quote { blocks } | Block::Callout { blocks, .. } => parts(blocks),
                    Block::List { items, .. } => items.iter().map(|i| 1 + parts(&i.blocks)).sum(),
                    Block::Table { head, rows, .. } => {
                        head.iter().map(|c| of_spans(c)).sum::<usize>()
                            + rows.iter().flatten().map(|c| of_spans(c)).sum::<usize>()
                    }
                    Block::Code { .. } | Block::Rule => 0,
                }
            })
            .sum()
    }

    #[test]
    fn a_note_of_exactly_the_cap_reads_and_one_part_more_does_not() {
        // Each paragraph of one word is two parts, a rule one: 2 × 24,999 + 2 = NODES_MAX.
        // Mutation: the cap off by one -> one of the two answers flips.
        let base = "a\n\n".repeat(NODES_MAX / 2 - 1);
        let exact = format!("{base}***\n\n***\n");
        let note = read(&exact).unwrap();
        assert_eq!(parts(&note.blocks), NODES_MAX);
        assert_eq!(read(&format!("{exact}\n***\n")), Err(TOO_MANY.into()));
        // An item is a part too: a list of loose words, each item a span, a paragraph and itself.
        let list = "- a\n".repeat(NODES_MAX / 3);
        assert_eq!(parts(&read(&list).unwrap().blocks), 3 * (NODES_MAX / 3) + 1);
        assert_eq!(
            read(&"- a\n".repeat(NODES_MAX / 3 + 1)),
            Err(TOO_MANY.into())
        );
    }

    #[test]
    fn the_phrase_of_too_many_parts_is_the_plans() {
        assert_eq!(TOO_MANY, "O documento tem partes demais para a coluna.");
    }

    #[test]
    fn a_table_keeps_the_alignment_of_its_columns() {
        let note = parse("| Planta | Água | Sol |\n|:---|:---:|---:|\n| Alecrim | pouca | 6 h |\n");
        let [Block::Table { align, .. }] = &note.blocks[..] else {
            panic!("{:?}", note.blocks)
        };
        assert_eq!(align, &[Align::Left, Align::Center, Align::Right]);
        let note = parse("| a | b |\n|---|---|\n| 1 | 2 |\n");
        let [Block::Table { align, .. }] = &note.blocks[..] else {
            panic!("{:?}", note.blocks)
        };
        assert_eq!(align, &[Align::None, Align::None]);
        assert!(
            serde_json::to_string(&note)
                .unwrap()
                .contains("\"align\":[\"none\",\"none\"]")
        );
    }

    #[test]
    fn a_wikilink_to_a_heading_of_the_same_note_scrolls_in_it() {
        let note = parse("# Minha Seção\n\nVeja [[#Minha Seção]] e [[ #Minha Seção |ali]].\n");
        let Block::Heading { id, .. } = &note.blocks[0] else {
            panic!("{:?}", note.blocks)
        };
        let Block::Paragraph { spans } = &note.blocks[1] else {
            panic!("{:?}", note.blocks)
        };
        let links: Vec<_> = spans
            .iter()
            .filter_map(|span| match span {
                Span::Link { to, .. } => Some(to.clone()),
                _ => None,
            })
            .collect();
        // As the duck-os does: the heading's slug, never a note named "" beside this one.
        // Mutation: still a wikilink -> the window opens `<folder>/.md`.
        let here = LinkTo::Anchor { id: id.clone() };
        assert_eq!(links, [here.clone(), here]);
    }
}
