//! Editor de texto rico (modelo de blocos) do HashiMemo.
//! O .md continua canônico no disco; aqui o texto exibido é o texto editado,
//! sem marcadores escondidos. Índice: 1. modelo  2. parse  3. serialize
//! 4. edição  5. desenho/teclado/mouse.
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, Vec2};
use eframe::egui::text::{CCursor, LayoutJob, TextFormat};

use crate::platform;
use crate::theme::*;

// ---------------------------------------------------------------- modelo

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub underline: bool,
    pub code: bool,
}

impl Marks {
    fn apply(&mut self, mark: Mark) {
        match mark {
            Mark::Bold => self.bold = !self.bold,
            Mark::Italic => self.italic = !self.italic,
            Mark::Strike => self.strike = !self.strike,
            Mark::Underline => self.underline = !self.underline,
            Mark::Code => self.code = !self.code,
        }
    }
    fn has(&self, mark: Mark) -> bool {
        match mark {
            Mark::Bold => self.bold,
            Mark::Italic => self.italic,
            Mark::Strike => self.strike,
            Mark::Underline => self.underline,
            Mark::Code => self.code,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Strike,
    Underline,
    Code,
}

#[derive(Clone)]
pub struct Run {
    pub text: String,
    pub marks: Marks,
    pub link: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Para,
    H1,
    H2,
    H3,
    Bullet,
    Ordered,
    Task(bool),
    Quote,
    Code,
}

#[derive(Clone)]
pub struct Block {
    pub kind: Kind,
    pub runs: Vec<Run>,
    pub level: usize,
    pub lang: String,
    pub image: Option<Image>,
}

#[derive(Clone)]
pub struct Image {
    pub src: String,
    pub alt: String,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Caret {
    pub block: usize,
    pub offset: usize,
}

#[derive(Clone)]
pub struct Doc {
    pub blocks: Vec<Block>,
}

impl Doc {
    pub fn empty() -> Self {
        Self {
            blocks: vec![Block::para()],
        }
    }

    pub fn image_list(&self) -> Vec<String> {
        self.blocks
            .iter()
            .filter_map(|block| block.image.as_ref().map(|image| image.src.clone()))
            .collect()
    }

    pub fn char_len(&self, block: usize) -> usize {
        self.blocks
            .get(block)
            .map(|block| block.text().chars().count())
            .unwrap_or(0)
    }

    pub fn text(&self, block: usize) -> String {
        self.blocks
            .get(block)
            .map(|block| block.text().to_string())
            .unwrap_or_default()
    }
}

impl Block {
    pub fn para() -> Self {
        Self {
            kind: Kind::Para,
            runs: Vec::new(),
            level: 0,
            lang: String::new(),
            image: None,
        }
    }
    pub fn text(&self) -> String {
        let mut out = String::new();
        for run in &self.runs {
            out.push_str(&run.text);
        }
        out
    }
    pub fn plain(&self) -> bool {
        !matches!(self.kind, Kind::Code) && self.image.is_none()
    }
    pub fn list(&self) -> bool {
        matches!(self.kind, Kind::Bullet | Kind::Ordered | Kind::Task(_))
    }
}

fn merge_runs(runs: Vec<Run>) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        if let Some(last) = out.last_mut() {
            if last.marks == run.marks
                && last.link == run.link
                && !last.text.contains('\n')
                && !run.text.contains('\n')
            {
                last.text.push_str(&run.text);
                continue;
            }
        }
        out.push(run);
    }
    out
}

// ---------------------------------------------------------------- parse

pub fn parse(body: &str) -> Doc {
    let mut blocks: Vec<Block> = Vec::new();
    let normalized = body.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut index = 0usize;
    let mut paragraph: Vec<Run> = Vec::new();
    let mut fence = false;
    let mut code: Vec<String> = Vec::new();
    let mut lang = String::new();

    let flush = |paragraph: &mut Vec<Run>, blocks: &mut Vec<Block>| {
        if paragraph.is_empty() {
            return;
        }
        let runs = merge_runs(std::mem::take(paragraph));
        if runs.iter().any(|run| !run.text.is_empty()) {
            blocks.push(Block {
                runs,
                ..Block::para()
            });
        }
    };

    while index < lines.len() {
        let raw = lines[index];
        let trimmed = raw.trim_start();
        if fence {
            if trimmed.starts_with("```") {
                let mut block = Block {
                    kind: Kind::Code,
                    runs: Vec::new(),
                    level: 0,
                    lang: std::mem::take(&mut lang),
                    image: None,
                };
                block.runs.push(Run {
                    text: code.join("\n"),
                    marks: Marks {
                        code: true,
                        ..Default::default()
                    },
                    link: None,
                });
                blocks.push(block);
                code.clear();
                fence = false;
            } else {
                code.push(raw.to_string());
            }
            index += 1;
            continue;
        }
        if trimmed.starts_with("```") {
            flush(&mut paragraph, &mut blocks);
            fence = true;
            lang = trimmed.trim_start_matches('`').trim().to_string();
            index += 1;
            continue;
        }
        if trimmed.is_empty() {
            flush(&mut paragraph, &mut blocks);
            index += 1;
            continue;
        }
        if let Some(image) = parse_image(trimmed) {
            flush(&mut paragraph, &mut blocks);
            if blocks.last().map(|block| block.image.is_some()).unwrap_or(false) {
                blocks.push(Block::para());
            }
            blocks.push(Block {
                kind: Kind::Para,
                runs: Vec::new(),
                level: 0,
                lang: String::new(),
                image: Some(image),
            });
            index += 1;
            continue;
        }
        let indent = (raw.chars().take_while(|ch| *ch == ' ').count() / 2).min(4);
        if let Some(rest) = trimmed.strip_prefix("### ") {
            flush(&mut paragraph, &mut blocks);
            blocks.push(heading(3, rest));
            index += 1;
            continue;
        }
        if trimmed.starts_with('#') {
            let hashes = trimmed.chars().take_while(|ch| *ch == '#').count();
            let after = &trimmed[hashes..];
            if let Some(rest) = after.strip_prefix(' ') {
                flush(&mut paragraph, &mut blocks);
                blocks.push(heading(hashes.min(4) as u8, rest));
                index += 1;
                continue;
            }
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            flush(&mut paragraph, &mut blocks);
            blocks.push(heading(2, rest));
            index += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            flush(&mut paragraph, &mut blocks);
            blocks.push(heading(1, rest));
            index += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("> ") {
            flush(&mut paragraph, &mut blocks);
            blocks.push(Block {
                kind: Kind::Quote,
                runs: parse_inline(rest),
                level: 0,
                lang: String::new(),
                image: None,
            });
            index += 1;
            continue;
        }
        if trimmed.starts_with("- [ ] ") || trimmed.starts_with("- [x] ") || trimmed.starts_with("- [X] ") {
            flush(&mut paragraph, &mut blocks);
            let done = !trimmed.starts_with("- [ ] ");
            let rest = &trimmed[6..];
            blocks.push(Block {
                kind: Kind::Task(done),
                runs: parse_inline(rest),
                level: indent,
                lang: String::new(),
                image: None,
            });
            index += 1;
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            flush(&mut paragraph, &mut blocks);
            blocks.push(Block {
                kind: Kind::Bullet,
                runs: parse_inline(rest),
                level: indent,
                lang: String::new(),
                image: None,
            });
            index += 1;
            continue;
        }
        let mut ordered = false;
        let mut rest = "";
        {
            let digits: String = trimmed.chars().take_while(|ch| ch.is_ascii_digit()).collect();
            if !digits.is_empty() {
                let after = &trimmed[digits.len()..];
                if let Some(value) = after.strip_prefix(". ") {
                    ordered = true;
                    rest = value;
                }
            }
        }
        if ordered {
            flush(&mut paragraph, &mut blocks);
            blocks.push(Block {
                kind: Kind::Ordered,
                runs: parse_inline(rest),
                level: indent,
                lang: String::new(),
                image: None,
            });
            index += 1;
            continue;
        }
        if trimmed == "---" || trimmed == "***" {
            flush(&mut paragraph, &mut blocks);
            index += 1;
            continue;
        }
        let mut line = raw.trim_end();
        if line.ends_with("<br>") {
            line = line[..line.len() - 4].trim_end();
        }
        if line.ends_with('\\') {
            line = &line[..line.len() - 1];
        }
        if !paragraph.is_empty() {
            paragraph.push(Run {
                text: "\n".into(),
                marks: Marks::default(),
                link: None,
            });
        }
        paragraph.extend(parse_inline(line));
        index += 1;
    }
    flush(&mut paragraph, &mut blocks);
    if fence && !code.is_empty() {
        let mut block = Block {
            kind: Kind::Code,
            runs: Vec::new(),
            level: 0,
            lang,
            image: None,
        };
        block.runs.push(Run {
            text: code.join("\n"),
            marks: Marks {
                code: true,
                ..Default::default()
            },
            link: None,
        });
        blocks.push(block);
    }
    let mut doc = Doc { blocks };
    if doc.blocks.is_empty() {
        doc.blocks.push(Block::para());
    }
    doc
}

fn heading(level: u8, text: &str) -> Block {
    Block {
        kind: match level {
            1 => Kind::H1,
            2 => Kind::H2,
            _ => Kind::H3,
        },
        runs: parse_inline(text),
        level: level as usize,
        lang: String::new(),
        image: None,
    }
}

fn parse_image(line: &str) -> Option<Image> {
    let rest = line.strip_prefix("![")?;
    let close = rest.find(']')?;
    let alt = rest[..close].to_string();
    let after = rest[close + 1..].strip_prefix('(')?;
    let end = after.rfind(')')?;
    Some(Image {
        src: after[..end].to_string(),
        alt,
    })
}

fn closing(chars: &[char], from: usize, marker: &[char]) -> bool {
    if marker.is_empty() || from + marker.len() > chars.len() {
        return false;
    }
    let mut index = from;
    while index + marker.len() <= chars.len() {
        if chars[index..index + marker.len()] == *marker {
            return true;
        }
        index += 1;
    }
    false
}

pub fn parse_inline(text: &str) -> Vec<Run> {
    let chars: Vec<char> = text.chars().collect();
    let mut runs: Vec<Run> = Vec::new();
    let mut marks = Marks::default();
    let mut buffer = String::new();
    let mut index = 0usize;
    let mut push = |buffer: &mut String, marks: Marks, link: Option<String>, runs: &mut Vec<Run>| {
        if !buffer.is_empty() {
            runs.push(Run {
                text: std::mem::take(buffer),
                marks,
                link,
            });
        }
    };
    while index < chars.len() {
        let ch = chars[index];
        let two: Vec<char> = chars[index..(index + 2).min(chars.len())].to_vec();
        if ch == '\\' && index + 1 < chars.len() && chars[index + 1] == '\n' {
            push(&mut buffer, marks, None, &mut runs);
            marks = Marks::default();
            index += 2;
            continue;
        }
        if ch == '\n' {
            push(&mut buffer, marks, None, &mut runs);
            marks = Marks::default();
            runs.push(Run {
                text: "\n".into(),
                marks: Marks::default(),
                link: None,
            });
            index += 1;
            continue;
        }
        if two == ['*', '*'] {
            push(&mut buffer, marks, None, &mut runs);
            if marks.bold {
                marks.bold = false;
            } else if closing(&chars, index + 2, &['*', '*']) {
                marks.bold = true;
            } else {
                buffer.push('*');
                buffer.push('*');
            }
            index += 2;
            continue;
        }
        if two == ['~', '~'] {
            push(&mut buffer, marks, None, &mut runs);
            if marks.strike {
                marks.strike = false;
            } else if closing(&chars, index + 2, &['~', '~']) {
                marks.strike = true;
            } else {
                buffer.push_str("~~");
            }
            index += 2;
            continue;
        }
        if ch == '<' && chars.get(index + 2) == Some(&'>') && chars.get(index + 1) == Some(&'u') {
            push(&mut buffer, marks, None, &mut runs);
            marks.underline = true;
            index += 3;
            continue;
        }
        if ch == '<' && chars.get(index + 3) == Some(&'>') && chars[index + 1..index + 3].iter().collect::<String>() == "/u" {
            push(&mut buffer, marks, None, &mut runs);
            marks.underline = false;
            index += 4;
            continue;
        }
        if ch == '`' {
            push(&mut buffer, marks, None, &mut runs);
            if let Some(close) = chars[index + 1..].iter().position(|value| *value == '`') {
                let content: String = chars[index + 1..index + 1 + close].iter().collect();
                runs.push(Run {
                    text: content,
                    marks: Marks {
                        code: true,
                        ..marks
                    },
                    link: None,
                });
                index += close + 2;
            } else {
                buffer.push('`');
                index += 1;
            }
            continue;
        }
        if ch == '*' {
            push(&mut buffer, marks, None, &mut runs);
            if marks.italic {
                marks.italic = false;
            } else if closing(&chars, index + 1, &['*']) {
                marks.italic = true;
            } else {
                buffer.push('*');
            }
            index += 1;
            continue;
        }
        if ch == '[' {
            if let Some(close) = chars[index + 1..].iter().position(|value| *value == ']') {
                let close_at = index + 1 + close;
                if chars.get(close_at + 1) == Some(&'(') {
                    if let Some(end) = chars[close_at + 2..].iter().position(|value| *value == ')') {
                        let label: String = chars[index + 1..close_at].iter().collect();
                        let url: String = chars[close_at + 2..close_at + 2 + end].iter().collect();
                        push(&mut buffer, marks, None, &mut runs);
                        runs.push(Run {
                            text: label,
                            marks,
                            link: Some(url),
                        });
                        index = close_at + 2 + end + 1;
                        continue;
                    }
                }
            }
        }
        buffer.push(ch);
        index += 1;
    }
    push(&mut buffer, marks, None, &mut runs);
    merge_runs(runs)
}

// ---------------------------------------------------------------- serialize

pub fn markdown(doc: &Doc) -> String {
    let mut out: Vec<(String, Kind)> = Vec::new();
    let mut ordered = 0usize;
    for (index, block) in doc.blocks.iter().enumerate() {
        if block.image.is_some() {
            ordered = 0;
            if let Some(image) = &block.image {
                out.push((format!("![{}]({})", image.alt, image.src), Kind::Para));
            }
            continue;
        }
        let mut line = String::new();
        let indent = "  ".repeat(block.level.min(6));
        match block.kind {
            Kind::Para => {}
            Kind::H1 => line.push_str(&"#".repeat(block.level.max(1))),
            Kind::H2 => line.push_str(&"#".repeat(block.level.max(2))),
            Kind::H3 => line.push_str(&"#".repeat(block.level.max(3))),
            Kind::Quote => line.push_str("> "),
            Kind::Bullet => {
                line.push_str(&indent);
                line.push_str("- ");
                ordered = 0;
            }
            Kind::Ordered => {
                if index == 0 || !matches!(doc.blocks[index - 1].kind, Kind::Ordered) {
                    ordered = 0;
                }
                ordered += 1;
                line.push_str(&indent);
                line.push_str(&format!("{ordered}. "));
            }
            Kind::Task(done) => {
                line.push_str(&indent);
                line.push_str(if done { "- [x] " } else { "- [ ] " });
                ordered = 0;
            }
            Kind::Code => {
                let body = block.text();
                out.push((
                    format!("```{}\n{}\n```", block.lang, body.trim_end_matches('\n')),
                    Kind::Code,
                ));
                ordered = 0;
                continue;
            }
        }
        if matches!(block.kind, Kind::H1 | Kind::H2 | Kind::H3) {
            line.push(' ');
        }
        line.push_str(&serialize_runs(&block.runs));
        out.push((line, block.kind));
        if !matches!(block.kind, Kind::Ordered) {
            ordered = 0;
        }
    }
    let mut text = String::new();
    for (index, (line, kind)) in out.iter().enumerate() {
        if index > 0 {
            let previous = out[index - 1].1;
            let list = |value: Kind| matches!(value, Kind::Bullet | Kind::Ordered | Kind::Task(_));
            let tight = (list(previous) && list(*kind))
                || (previous == Kind::Quote && *kind == Kind::Quote);
            text.push_str(if tight { "\n" } else { "\n\n" });
        }
        text.push_str(line);
    }
    text.trim_end().to_string()
}

fn serialize_runs(runs: &[Run]) -> String {
    let mut out = String::new();
    for run in runs {
        if run.text == "\n" {
            out.push_str("\\\n");
            continue;
        }
        let mut text = run.text.clone();
        if run.marks.code {
            out.push('`');
            out.push_str(&text);
            out.push('`');
            continue;
        }
        if let Some(url) = &run.link {
            text = format!("[{text}]({url})");
        }
        if run.marks.bold {
            text = format!("**{text}**");
        }
        if run.marks.italic {
            text = format!("*{text}*");
        }
        if run.marks.strike {
            text = format!("~~{text}~~");
        }
        if run.marks.underline {
            text = format!("<u>{text}</u>");
        }
        out.push_str(&text);
    }
    out
}

// ---------------------------------------------------------------- edição

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
}

pub struct Editor {
    pub doc: Doc,
    pub caret: Caret,
    pub anchor: Option<Caret>,
    pub stored: Marks,
    undo: Vec<(Doc, Caret)>,
    redo: Vec<(Doc, Caret)>,
    last_undo: Option<Instant>,
    pub scroll_to_caret: bool,
    pub focus: bool,
    pub keys_blocked: bool,
    preedit: String,
    pub hover_block: Option<usize>,
    drag_image: Option<usize>,
    caption_open: std::collections::HashSet<usize>,
    block_rects: Vec<Rect>,
    galleys: Vec<(Arc<egui::Galley>, Pos2, f32)>,
    desired_x: Option<f32>,
    pub last_action: Option<Action>,
}

#[derive(Clone)]
pub enum Action {
    Image(String),
    OpenImage(String),
    DeleteImage(String),
    RequestFocus,
    Text(String),
}

impl Editor {
    pub fn new(body: &str) -> Self {
        let doc = parse(body);
        Self {
            doc,
            caret: Caret { block: 0, offset: 0 },
            anchor: None,
            stored: Marks::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            last_undo: None,
            scroll_to_caret: false,
            focus: false,
            keys_blocked: false,
            preedit: String::new(),
            hover_block: None,
            drag_image: None,
            caption_open: std::collections::HashSet::new(),
            block_rects: Vec::new(),
            galleys: Vec::new(),
            desired_x: None,
            last_action: None,
        }
    }

    pub fn caret(&self) -> (usize, usize) {
        (self.caret.block, self.caret.offset)
    }

    pub fn set_caret(&mut self, block: usize, offset: usize) {
        let block = block.min(self.doc.blocks.len().saturating_sub(1));
        let offset = offset.min(self.doc.char_len(block));
        self.caret = Caret { block, offset };
        self.anchor = None;
    }

    pub fn reset(&mut self, body: &str) {
        self.preedit.clear();
        self.doc = parse(body);
        self.caret = Caret { block: 0, offset: 0 };
        self.anchor = None;
        self.undo.clear();
        self.redo.clear();
    }

    pub fn markdown(&self) -> String {
        markdown(&self.doc)
    }

    pub fn selection(&self) -> (Caret, Caret) {
        let anchor = self.anchor.unwrap_or(self.caret);
        if anchor <= self.caret {
            (anchor, self.caret)
        } else {
            (self.caret, anchor)
        }
    }

    fn clamp(&self) -> Caret {
        let block = self.caret.block.min(self.doc.blocks.len().saturating_sub(1));
        let offset = self.caret.offset.min(self.doc.char_len(block));
        Caret { block, offset }
    }

    fn push_undo(&mut self) {
        let now = Instant::now();
        let coalesce = self
            .last_undo
            .map(|when| now.duration_since(when) < std::time::Duration::from_millis(450))
            .unwrap_or(false);
        if !coalesce {
            self.undo.push((self.doc.clone(), self.clamp()));
            if self.undo.len() > 120 {
                self.undo.remove(0);
            }
        }
        self.last_undo = Some(now);
        self.redo.clear();
    }

    pub fn undo(&mut self) {
        if let Some((doc, caret)) = self.undo.pop() {
            self.redo.push((self.doc.clone(), self.caret));
            self.doc = doc;
            self.caret = caret;
            self.anchor = None;
            self.scroll_to_caret = true;
        }
    }

    pub fn redo(&mut self) {
        if let Some((doc, caret)) = self.redo.pop() {
            self.undo.push((self.doc.clone(), self.caret));
            self.doc = doc;
            self.caret = caret;
            self.anchor = None;
            self.scroll_to_caret = true;
        }
    }

    pub fn delete_selection(&mut self) -> bool {
        let (a, b) = self.selection();
        if a == b {
            return false;
        }
        self.push_undo();
        self.doc.delete(a, b);
        self.caret = a;
        self.anchor = None;
        self.scroll_to_caret = true;
        true
    }

    pub fn insert(&mut self, text: &str) {
        self.push_undo();
        self.delete_selection();
        let caret = self.clamp();
        let block = &mut self.doc.blocks[caret.block];
        insert_runs(block, caret.offset, text, self.stored);
        self.caret.offset += text.chars().count();
        self.anchor = None;
        self.scroll_to_caret = true;
    }

    pub fn insert_image(&mut self, src: &str, alt: &str) {
        self.last_undo = None;
        self.push_undo();
        let caret = self.clamp();
        let block = &mut self.doc.blocks[caret.block];
        if block.image.is_none() && !block.text().trim().is_empty() {
            let offset = caret.offset.min(block_text_len(block));
            let right = split_runs(&block.runs, offset).1;
            block.runs = split_runs(&block.runs, offset).0;
            let image = Block {
                kind: Kind::Para,
                runs: Vec::new(),
                level: 0,
                lang: String::new(),
                image: Some(Image {
                    src: src.to_string(),
                    alt: alt.to_string(),
                }),
            };
            let after = Block {
                kind: Kind::Para,
                runs: right,
                level: 0,
                lang: String::new(),
                image: None,
            };
            self.doc.blocks.insert(caret.block + 1, image);
            self.doc.blocks.insert(caret.block + 2, after);
            self.caret = Caret {
                block: caret.block + 2,
                offset: 0,
            };
        } else {
            if block.image.is_none() && !block.text().is_empty() {
                self.doc.blocks.insert(caret.block + 1, Block::para());
            }
            let at = caret.block + 1;
            self.doc.blocks.insert(
                at,
                Block {
                    kind: Kind::Para,
                    runs: Vec::new(),
                    level: 0,
                    lang: String::new(),
                    image: Some(Image {
                        src: src.to_string(),
                        alt: alt.to_string(),
                    }),
                },
            );
            if self
                .doc
                .blocks
                .get(at + 1)
                .map(|block| block.image.is_some())
                .unwrap_or(false)
            {
                self.doc.blocks.insert(at + 1, Block::para());
            }
            if self.doc.blocks.get(at + 1).is_none() {
                self.doc.blocks.push(Block::para());
            }
            self.caret = Caret { block: at + 1, offset: 0 };
        }
        self.anchor = None;
        self.scroll_to_caret = true;
    }

    pub fn remove_image(&mut self, src: &str) {
        if let Some(index) = self
            .doc
            .blocks
            .iter()
            .position(|block| block.image.as_ref().map(|image| image.src.as_str()) == Some(src))
        {
            self.push_undo();
            self.doc.blocks.remove(index);
            if self.doc.blocks.is_empty() {
                self.doc.blocks.push(Block::para());
            }
            if index < self.caret.block {
                self.caret.block -= 1;
            }
            self.caret.offset = 0;
            self.anchor = None;
        }
    }

    pub fn toggle_mark(&mut self, mark: Mark) {
        let (a, b) = self.selection();
        if a == b {
            self.stored.apply(mark);
            return;
        }
        self.push_undo();
        for block_index in a.block..=b.block.min(self.doc.blocks.len().saturating_sub(1)) {
            let start = if block_index == a.block { a.offset } else { 0 };
            let end = if block_index == b.block {
                b.offset
            } else {
                self.doc.char_len(block_index)
            };
            if end <= start {
                continue;
            }
            let block = &mut self.doc.blocks[block_index];
            block.runs = toggle_runs(&block.runs, start, end, mark);
        }
        self.stored = self.marks_at(self.caret);
        self.scroll_to_caret = true;
    }

    pub fn mark_active(&self, mark: Mark) -> bool {
        let (a, b) = self.selection();
        if a == b {
            let block = self.doc.blocks.get(a.block);
            if let Some(block) = block {
                let mut at = 0usize;
                for run in &block.runs {
                    let len = run.text.chars().count();
                    if a.offset >= at && a.offset <= at + len {
                        return run.marks.has(mark);
                    }
                    at += len;
                }
            }
            return self.stored.has(mark);
        }
        for block_index in a.block..=b.block {
            let block = &self.doc.blocks[block_index];
            let start = if block_index == a.block { a.offset } else { 0 };
            let end = if block_index == b.block {
                b.offset
            } else {
                block_text_len(block)
            };
            let mut at = 0usize;
            for run in &block.runs {
                let len = run.text.chars().count();
                if at < end && at + len > start && !run.marks.has(mark) {
                    return false;
                }
                at += len;
            }
        }
        true
    }

    pub fn block_kind(&self) -> Kind {
        self.doc
            .blocks
            .get(self.selection().1.block)
            .map(|block| block.kind)
            .unwrap_or(Kind::Para)
    }

    pub fn set_kind(&mut self, kind: Kind) {
        let (a, b) = self.selection();
        self.push_undo();
        for index in a.block..=b.block.min(self.doc.blocks.len().saturating_sub(1)) {
            let block = &mut self.doc.blocks[index];
            if block.image.is_some() {
                continue;
            }
            if block.kind == kind {
                block.kind = Kind::Para;
                block.level = 0;
            } else {
                block.kind = kind;
                if kind == Kind::Code {
                    let text = block.text();
                    block.runs = vec![Run {
                        text,
                        marks: Marks {
                            code: true,
                            ..Default::default()
                        },
                        link: None,
                    }];
                }
            }
        }
        self.scroll_to_caret = true;
    }

    pub fn has_selection(&self) -> bool {
        let (a, b) = self.selection();
        a != b
    }

    pub fn selected_text(&self) -> String {
        let (a, b) = self.selection();
        if a == b {
            return self.doc.text(a.block);
        }
        let mut out = String::new();
        for index in a.block..=b.block {
            let block = &self.doc.blocks[index];
            if block.image.is_some() {
                if let Some(image) = &block.image {
                    out.push_str(&format!("![{}]({})\n", image.alt, image.src));
                }
                continue;
            }
            let text = block.text();
            let chars: Vec<char> = text.chars().collect();
            let start = if index == a.block { a.offset } else { 0 };
            let end = if index == b.block {
                b.offset
            } else {
                chars.len()
            };
            out.extend(&chars[start.min(chars.len())..end.min(chars.len())]);
            out.push('\n');
        }
        out.trim_end_matches('\n').to_string()
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(Caret { block: 0, offset: 0 });
        let last = self.doc.blocks.len() - 1;
        self.caret = Caret {
            block: last,
            offset: self.doc.char_len(last),
        };
        self.scroll_to_caret = true;
    }

    // ------------------------------------------------------------ teclado

    pub fn keyboard(&mut self, ui: &egui::Ui) {
        let ctx = ui.ctx();
        let input = ctx.input(|input| input.clone());
        let mods = input.modifiers;

        if mods.command && input.key_pressed(egui::Key::A) {
            self.select_all();
            return;
        }
        if mods.command && input.key_pressed(egui::Key::Z) {
            if mods.shift {
                self.redo();
            } else {
                self.undo();
            }
            return;
        }
        if mods.command && input.key_pressed(egui::Key::Y) {
            self.redo();
            return;
        }
        if mods.command {
            let mark = if input.key_pressed(egui::Key::B) {
                Some(Mark::Bold)
            } else if input.key_pressed(egui::Key::I) {
                Some(Mark::Italic)
            } else if input.key_pressed(egui::Key::U) {
                Some(Mark::Underline)
            } else if input.key_pressed(egui::Key::E) {
                Some(Mark::Code)
            } else if mods.shift && input.key_pressed(egui::Key::X) {
                Some(Mark::Strike)
            } else {
                None
            };
            if let Some(mark) = mark {
                self.toggle_mark(mark);
                return;
            }
            if mods.shift && input.key_pressed(egui::Key::Num8) {
                self.set_kind(Kind::Bullet);
                return;
            }
            if mods.shift && input.key_pressed(egui::Key::Num7) {
                self.set_kind(Kind::Ordered);
                return;
            }
            if mods.shift && input.key_pressed(egui::Key::Num9) {
                self.set_kind(Kind::Task(false));
                return;
            }
            if input.key_pressed(egui::Key::X) {
                let text = self.selected_text();
                ctx.copy_text(text);
                self.delete_selection();
                return;
            }
            if input.key_pressed(egui::Key::C) {
                let text = self.selected_text();
                ctx.copy_text(text);
                return;
            }
        }
        if mods.command && input.key_pressed(egui::Key::V) {
            // texto colado chega como Event::Paste
        }

        for event in &input.events {
            match event {
                egui::Event::Text(text) => {
                    if !text.is_empty() {
                        for ch in text.chars() {
                            if ch == '\r' {
                                continue;
                            }
                            if ch == '\n' {
                                self.enter();
                            } else {
                                self.insert_char(ch);
                            }
                        }
                    }
                }
                egui::Event::Paste(text) => {
                    self.insert(text);
                }
                egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                    for ch in text.chars() {
                        if ch == '\r' {
                            continue;
                        }
                        if ch == '\n' {
                            self.enter();
                        } else {
                            self.insert_char(ch);
                        }
                    }
                    self.preedit.clear();
                }
                egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                    self.preedit = text.clone();
                }
                egui::Event::Ime(egui::ImeEvent::DeleteSurrounding {
                    before_chars,
                    after_chars,
                }) => {
                    for _ in 0..*before_chars {
                        self.backspace();
                    }
                    for _ in 0..*after_chars {
                        self.delete();
                    }
                }
                _ => {}
            }
        }

        let shift = mods.shift;
        if input.key_pressed(egui::Key::Enter) {
            self.enter();
            return;
        }
        if input.key_pressed(egui::Key::Backspace) {
            self.backspace();
            return;
        }
        if input.key_pressed(egui::Key::Delete) {
            self.delete();
            return;
        }
        if input.key_pressed(egui::Key::Tab) {
            self.tab(shift);
            return;
        }
        if input.key_pressed(egui::Key::ArrowLeft) {
            self.move_horizontal(Direction::Left, shift, mods.command, false);
            return;
        }
        if input.key_pressed(egui::Key::ArrowRight) {
            self.move_horizontal(Direction::Right, shift, mods.command, false);
            return;
        }
        if input.key_pressed(egui::Key::ArrowUp) {
            self.move_vertical(true, shift);
            return;
        }
        if input.key_pressed(egui::Key::ArrowDown) {
            self.move_vertical(false, shift);
            return;
        }
        if input.key_pressed(egui::Key::Home) {
            self.home_end(true, shift);
            return;
        }
        if input.key_pressed(egui::Key::End) {
            self.home_end(false, shift);
            return;
        }
    }

    fn insert_char(&mut self, ch: char) {
        self.push_undo();
        self.delete_selection();
        let caret = self.clamp();
        let block = &mut self.doc.blocks[caret.block];
        let mut text = String::new();
        text.push(ch);
        insert_runs(block, caret.offset, &text, self.stored);
        self.caret.offset += 1;
        self.anchor = None;
        self.scroll_to_caret = true;
        self.desired_x = None;
        if ch == ' ' {
            self.input_rule();
        }
    }

    fn input_rule(&mut self) {
        let caret = self.clamp();
        let Some(block) = self.doc.blocks.get(caret.block) else {
            return;
        };
        if block.kind != Kind::Para || block.image.is_some() {
            return;
        }
        let text = block.text();
        let rules: [( &str, Kind); 8] = [
            ("- [ ] ", Kind::Task(false)),
            ("- [x] ", Kind::Task(true)),
            ("[] ", Kind::Task(false)),
            ("- ", Kind::Bullet),
            ("1. ", Kind::Ordered),
            ("> ", Kind::Quote),
            ("# ", Kind::H1),
            ("## ", Kind::H2),
        ];
        let mut chosen = None;
        for (prefix, kind) in rules {
            if text == prefix {
                chosen = Some(kind);
                break;
            }
        }
        if text == "### " {
            chosen = Some(Kind::H3);
        }
        if let Some(kind) = chosen {
            let block = &mut self.doc.blocks[caret.block];
            block.kind = kind;
            block.runs.clear();
            self.caret.offset = 0;
            self.stored = Marks::default();
        }
    }

    fn enter(&mut self) {
        self.push_undo();
        if self.delete_selection() {
            // selection already removed
        }
        let caret = self.clamp();
        let block = &mut self.doc.blocks[caret.block];
        if block.image.is_some() {
            let after = caret.block + 1;
            self.doc.blocks.insert(after, Block::para());
            self.caret = Caret { block: after, offset: 0 };
            return;
        }
        if block.kind == Kind::Code {
            insert_runs(block, caret.offset, "\n", Marks::default());
            self.caret.offset += 1;
            return;
        }
        let text = block.text();
        if block.kind == Kind::Para && text.trim() == "```" {
            block.runs.clear();
            block.kind = Kind::Code;
            self.caret.offset = 0;
            return;
        }
        if matches!(block.kind, Kind::H1 | Kind::H2 | Kind::H3) {
            if caret.offset >= block_text_len(block) {
                let after = caret.block + 1;
                let mut para = Block::para();
                para.kind = Kind::Para;
                self.doc.blocks.insert(after, para);
                self.caret = Caret { block: after, offset: 0 };
            } else {
                let (left, right) = split_runs(&block.runs, caret.offset);
                block.runs = left;
                let mut next = Block::para();
                next.runs = right;
                self.doc.blocks.insert(caret.block + 1, next);
                self.caret = Caret {
                    block: caret.block + 1,
                    offset: 0,
                };
            }
            return;
        }
        if block.list() {
            if text.trim().is_empty() {
                if block.level > 0 {
                    block.level -= 1;
                } else {
                    let kind = block.kind;
                    block.kind = Kind::Para;
                    block.runs.clear();
                    block.level = 0;
                    let _ = kind;
                }
                self.caret.offset = 0;
                return;
            }
            let (left, right) = split_runs(&block.runs, caret.offset);
            block.runs = left;
            let mut next = Block {
                kind: block.kind,
                runs: right,
                level: block.level,
                lang: String::new(),
                image: None,
            };
            next.runs = merge_runs(std::mem::take(&mut next.runs));
            self.doc.blocks.insert(caret.block + 1, next);
            self.caret = Caret {
                block: caret.block + 1,
                offset: 0,
            };
            return;
        }
        if block.kind == Kind::Quote {
            if text.trim().is_empty() {
                block.kind = Kind::Para;
                block.runs.clear();
                self.caret.offset = 0;
                return;
            }
            let (left, right) = split_runs(&block.runs, caret.offset);
            block.runs = left;
            let next = Block {
                kind: Kind::Quote,
                runs: right,
                level: 0,
                lang: String::new(),
                image: None,
            };
            self.doc.blocks.insert(caret.block + 1, next);
            self.caret = Caret {
                block: caret.block + 1,
                offset: 0,
            };
            return;
        }
        // parágrafo
        if text.trim().is_empty() && caret.block > 0 {
            insert_runs(block, caret.offset, "\n", Marks::default());
            self.caret.offset += 1;
            return;
        }
        let (left, right) = split_runs(&block.runs, caret.offset);
        block.runs = left;
        let next = Block {
            kind: Kind::Para,
            runs: right,
            level: 0,
            lang: String::new(),
            image: None,
        };
        self.doc.blocks.insert(caret.block + 1, next);
        self.caret = Caret {
            block: caret.block + 1,
            offset: 0,
        };
    }


    fn remove_block(&mut self, index: usize) {
        if index >= self.doc.blocks.len() {
            return;
        }
        self.last_undo = None;
        self.push_undo();
        self.doc.blocks.remove(index);
        if self.doc.blocks.is_empty() {
            self.doc.blocks.push(Block::para());
        }
        let target = index.min(self.doc.blocks.len() - 1);
        self.caret = Caret {
            block: target,
            offset: 0,
        };
        self.anchor = None;
        self.scroll_to_caret = true;
    }

    pub fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        let caret = self.clamp();
        if self
            .doc
            .blocks
            .get(caret.block)
            .map(|block| block.image.is_some())
            .unwrap_or(false)
        {
            self.remove_block(caret.block);
            return;
        }
        if caret.offset > 0 {
            self.push_undo();
            let block = &mut self.doc.blocks[caret.block];
            delete_range_runs(block, caret.offset - 1, caret.offset);
            self.caret.offset -= 1;
            self.scroll_to_caret = true;
            return;
        }
        if caret.block == 0 {
            return;
        }
        self.push_undo();
        let block = &self.doc.blocks[caret.block];
        if block.list() && block.text().trim().is_empty() {
            let level = block.level;
            let kind = block.kind;
            let block = &mut self.doc.blocks[caret.block];
            if level > 0 {
                block.level = level - 1;
            } else {
                block.kind = Kind::Para;
                block.runs.clear();
                let _ = kind;
            }
            self.caret.offset = 0;
            return;
        }
        let previous = caret.block - 1;
        if self.doc.blocks[previous].image.is_some() {
            self.remove_block(previous);
            return;
        }
        let prev_len = self.doc.char_len(previous);
        self.doc.merge(previous, caret.block);
        self.caret = Caret {
            block: previous,
            offset: prev_len,
        };
        self.scroll_to_caret = true;
    }

    pub fn delete(&mut self) {
        if self.delete_selection() {
            return;
        }
        let caret = self.clamp();
        if self
            .doc
            .blocks
            .get(caret.block)
            .map(|block| block.image.is_some())
            .unwrap_or(false)
        {
            self.remove_block(caret.block);
            return;
        }
        let len = self.doc.char_len(caret.block);
        if caret.offset < len {
            self.push_undo();
            let block = &mut self.doc.blocks[caret.block];
            delete_range_runs(block, caret.offset, caret.offset + 1);
            return;
        }
        if caret.block + 1 < self.doc.blocks.len() {
            if self.doc.blocks[caret.block + 1].image.is_some() {
                self.remove_block(caret.block + 1);
                return;
            }
            self.push_undo();
            self.doc.merge(caret.block, caret.block + 1);
        }
    }

    fn tab(&mut self, shift: bool) {
        let caret = self.clamp();
        if self
            .doc
            .blocks
            .get(caret.block)
            .map(|block| block.kind == Kind::Code)
            .unwrap_or(false)
        {
            self.push_undo();
            let block = &mut self.doc.blocks[caret.block];
            if shift {
                let text = block.text();
                let chars: Vec<char> = text.chars().collect();
                let start = caret.offset.saturating_sub(2);
                let remove = chars[start..caret.offset].iter().filter(|ch| **ch == ' ').count();
                for _ in 0..remove {
                    delete_range_runs(block, caret.offset - 1, caret.offset);
                    self.caret.offset -= 1;
                }
            } else {
                insert_runs(block, caret.offset, "  ", Marks::default());
                self.caret.offset += 2;
            }
            return;
        }
        if self
            .doc
            .blocks
            .get(caret.block)
            .map(|block| block.list())
            .unwrap_or(false)
        {
            self.push_undo();
            let block = &mut self.doc.blocks[caret.block];
            if shift {
                block.level = block.level.saturating_sub(1);
            } else {
                block.level = (block.level + 1).min(6);
            }
            self.scroll_to_caret = true;
        }
    }

    fn move_horizontal(&mut self, direction: Direction, shift: bool, word: bool, _block: bool) {
        let caret = self.clamp();
        if !shift && self.anchor.is_some() {
            let (a, b) = self.selection();
            let next = match direction {
                Direction::Left => a,
                Direction::Right => b,
            };
            self.caret = next;
            self.anchor = None;
            self.stored = self.marks_at(next);
            return;
        }
        let mut next = caret;
        if word {
            let text = self.doc.text(caret.block);
            let chars: Vec<char> = text.chars().collect();
            let mut at = caret.offset;
            match direction {
                Direction::Left => {
                    while at > 0 && chars[at - 1].is_whitespace() {
                        at -= 1;
                    }
                    while at > 0 && !chars[at - 1].is_whitespace() {
                        at -= 1;
                    }
                }
                Direction::Right => {
                    while at < chars.len() && !chars[at].is_whitespace() {
                        at += 1;
                    }
                    while at < chars.len() && chars[at].is_whitespace() {
                        at += 1;
                    }
                }
            }
            next.offset = at;
        } else {
            match direction {
                Direction::Left => {
                    if caret.offset > 0 {
                        next.offset -= 1;
                    } else if caret.block > 0 {
                        next.block -= 1;
                        next.offset = self.doc.char_len(next.block);
                    }
                }
                Direction::Right => {
                    if caret.offset < self.doc.char_len(caret.block) {
                        next.offset += 1;
                    } else if caret.block + 1 < self.doc.blocks.len() {
                        next.block += 1;
                        next.offset = 0;
                    }
                }
            }
        }
        if shift {
            if self.anchor.is_none() {
                self.anchor = Some(caret);
            }
        } else {
            self.anchor = None;
        }
        self.caret = next;
        self.stored = self.marks_at(next);
        self.scroll_to_caret = true;
        self.desired_x = None;
    }

    fn move_vertical(&mut self, up: bool, shift: bool) {
        let caret = self.clamp();
        let mut next = caret;
        if let Some((galley, origin, _)) = self.galleys.get(caret.block) {
            let cursor = CCursor::new(caret.offset.min(self.doc.char_len(caret.block)));
            let h = self.desired_x.or_else(|| {
                Some(galley.pos_from_cursor(cursor).center().x)
            });
            let (moved, keep) = if up {
                galley.cursor_up_one_row(&cursor, h)
            } else {
                galley.cursor_down_one_row(&cursor, h)
            };
            let changed = moved.index.0 != caret.offset
                || (up && caret.offset > 0 && moved.index.0 < caret.offset)
                || (!up && moved.index.0 > caret.offset);
            if changed {
                next.offset = moved.index.0.min(self.doc.char_len(caret.block));
                self.desired_x = keep.or(h);
            } else if up && caret.block > 0 {
                next.block = caret.block - 1;
                next.offset = self.doc.char_len(next.block);
                self.desired_x = None;
            } else if !up && caret.block + 1 < self.doc.blocks.len() {
                next.block = caret.block + 1;
                next.offset = 0;
                self.desired_x = None;
            }
        } else if up && caret.block > 0 {
            next.block = caret.block - 1;
            next.offset = self.doc.char_len(next.block);
        } else if !up && caret.block + 1 < self.doc.blocks.len() {
            next.block = caret.block + 1;
            next.offset = 0;
        }
        if shift {
            if self.anchor.is_none() {
                self.anchor = Some(caret);
            }
        } else {
            self.anchor = None;
        }
        self.caret = next;
        self.stored = self.marks_at(next);
        self.scroll_to_caret = true;
    }

    fn home_end(&mut self, home: bool, shift: bool) {
        let caret = self.clamp();
        let mut next = caret;
        if let Some((galley, _, _)) = self.galleys.get(caret.block) {
            let cursor = CCursor::new(caret.offset);
            let moved = if home {
                galley.cursor_begin_of_row(&cursor)
            } else {
                galley.cursor_end_of_row(&cursor)
            };
            next.offset = moved.index.0.min(self.doc.char_len(caret.block));
        } else {
            next.offset = if home { 0 } else { self.doc.char_len(caret.block) };
        }
        if shift {
            if self.anchor.is_none() {
                self.anchor = Some(caret);
            }
            self.caret = next;
        } else {
            self.anchor = None;
            self.caret = next;
        }
        self.stored = self.marks_at(next);
        self.scroll_to_caret = true;
        self.desired_x = None;
    }

    fn marks_at(&self, caret: Caret) -> Marks {
        let Some(block) = self.doc.blocks.get(caret.block) else {
            return self.stored;
        };
        let mut at = 0usize;
        let mut found = None;
        for run in &block.runs {
            let len = run.text.chars().count();
            if caret.offset >= at && caret.offset <= at + len {
                found = Some(run.marks);
                break;
            }
            at += len;
        }
        found.unwrap_or(self.stored)
    }

    // ------------------------------------------------------------ desenho

    pub fn view(&mut self, ui: &mut egui::Ui, textures: &std::collections::HashMap<String, egui::TextureHandle>) -> Option<Action> {
        let id = egui::Id::new("rich-editor");
        let editor_hit = ui.interact(ui.max_rect(), id, egui::Sense::click());
        let has_focus = ui.ctx().memory(|memory| memory.has_focus(id));
        if !has_focus || self.keys_blocked {
            self.preedit.clear();
        }
        if has_focus && !self.keys_blocked {
            self.keyboard(ui);
        }
        if !self.keys_blocked {
            let mut menu_mark: Option<Mark> = None;
            let mut menu_kind: Option<Kind> = None;
            editor_hit.context_menu(|ui| {
                let has_selection = self.has_selection();
                let has_clipboard = platform::clipboard_text().is_some();
                let mut item = |ui: &mut egui::Ui,
                                label: &str,
                                shortcut: &str,
                                active: bool,
                                enabled: bool|
                 -> bool {
                    let sense = if enabled {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    };
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(fs(206.0), fs(22.0)), sense);
                    let hovered = enabled && response.hovered();
                    if (active && enabled) || hovered {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(5),
                            if active {
                                mauve().linear_multiply(0.16)
                            } else {
                                surface0().linear_multiply(0.75)
                            },
                        );
                    }
                    let color = if !enabled {
                        overlay().linear_multiply(0.55)
                    } else if active {
                        mauve()
                    } else {
                        subtext()
                    };
                    let galley = ui.painter().layout_no_wrap(
                        label.to_owned(),
                        FontId::proportional(fs(11.5)),
                        color,
                    );
                    ui.painter().galley(
                        egui::pos2(
                            rect.left() + fs(8.0),
                            rect.center().y - galley.size().y * 0.5,
                        ),
                        galley,
                        color,
                    );
                    if !shortcut.is_empty() {
                        let key = ui.painter().layout_no_wrap(
                            shortcut.to_owned(),
                            FontId::proportional(fs(9.5)),
                            if enabled { overlay() } else { color },
                        );
                        ui.painter().galley(
                            egui::pos2(
                                rect.right() - fs(8.0) - key.size().x,
                                rect.center().y - key.size().y * 0.5,
                            ),
                            key,
                            if enabled { overlay() } else { color },
                        );
                    }
                    enabled
                        && response
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                };
                ui.set_width(fs(206.0));
                if item(ui, "Recortar", "Ctrl+X", false, has_selection) {
                    let text = self.selected_text();
                    ui.ctx().copy_text(text);
                    self.delete_selection();
                    ui.close();
                }
                if item(ui, "Copiar", "Ctrl+C", false, has_selection) {
                    let text = self.selected_text();
                    ui.ctx().copy_text(text);
                    ui.close();
                }
                if item(ui, "Colar", "Ctrl+V", false, has_clipboard) {
                    if let Some(text) = platform::clipboard_text() {
                        self.insert(&text);
                    }
                    ui.close();
                }
                if item(ui, "Selecionar tudo", "Ctrl+A", false, true) {
                    self.select_all();
                    ui.close();
                }
                if has_selection {
                    ui.separator();
                    for (label, shortcut, mark) in [
                        ("Negrito", "Ctrl+B", Mark::Bold),
                        ("Itálico", "Ctrl+I", Mark::Italic),
                        ("Sublinhado", "Ctrl+U", Mark::Underline),
                        ("Tachado", "Ctrl+Shift+X", Mark::Strike),
                        ("Código", "Ctrl+E", Mark::Code),
                    ] {
                        let active = self.mark_active(mark);
                        if item(ui, label, shortcut, active, true) {
                            menu_mark = Some(mark);
                            ui.close();
                        }
                    }
                    ui.separator();
                    if item(
                        ui,
                        "Título",
                        "",
                        matches!(self.block_kind(), Kind::H1 | Kind::H2 | Kind::H3),
                        true,
                    ) {
                        menu_kind = Some(Kind::H2);
                        ui.close();
                    }
                    for (label, shortcut, kind) in [
                        ("Lista com marcadores", "Ctrl+Shift+8", Kind::Bullet),
                        ("Lista numerada", "Ctrl+Shift+7", Kind::Ordered),
                        ("Lista de tarefas", "Ctrl+Shift+9", Kind::Task(false)),
                        ("Citação", "", Kind::Quote),
                    ] {
                        let active = self.block_kind() == kind;
                        if item(ui, label, shortcut, active, true) {
                            menu_kind = Some(kind);
                            ui.close();
                        }
                    }
                }
            });
            if let Some(mark) = menu_mark {
                self.toggle_mark(mark);
            }
            if let Some(kind) = menu_kind {
                self.set_kind(kind);
            }
        }
        self.caret = self.clamp();
        let body_width = (ui.available_width() - fs(14.0)).max(fs(90.0));
        let mut y = ui.cursor().min.y;
        let left = ui.cursor().min.x;
        let mut galleys: Vec<(Arc<egui::Galley>, Pos2, f32)> = Vec::new();
        let mut action: Option<Action> = None;
        let mut caret_rect: Option<Rect> = None;
        let mut caret_font: Option<(egui::FontId, Color32)> = None;
        let selection = self.selection();
        let mut click_block: Option<usize> = None;
        let mut click_pos: Option<Pos2> = None;
        let mut block_rects: Vec<Rect> = Vec::with_capacity(self.doc.blocks.len());
        let mut double = false;
        let mut triple = false;

        for index in 0..self.doc.blocks.len() {
            let block = self.doc.blocks[index].clone();
            let (font, size, color, top, bottom) = match block.kind {
                Kind::H1 => (bold(15.4), 15.4, ink(), fs(7.0), fs(4.0)),
                Kind::H2 => (bold(14.0), 14.0, ink(), fs(6.0), fs(3.0)),
                Kind::H3 => (bold(12.6), 12.6, subtext(), fs(5.0), fs(3.0)),
                Kind::Quote => (FontId::proportional(fs(13.0)), 13.0, subtext(), fs(3.0), fs(6.0)),
                Kind::Code => (FontId::monospace(fs(12.0)), 12.0, ink(), fs(4.0), fs(6.0)),
                _ => (FontId::proportional(fs(14.0)), 14.0, ink(), 0.0, fs(9.0)),
            };
            let bottom = if block.list() { fs(2.5) } else { bottom };
            y += top;
            if let Some(image) = &block.image {
                let available = body_width.max(fs(120.0));
                let texture = textures.get(&image.src);
                let (natural, missing) = match texture {
                    Some(texture) => (texture.size_vec2(), false),
                    None => (egui::vec2(available, fs(64.0)), true),
                };
                let max_width = (available - fs(24.0)).max(fs(80.0));
                let scale = (max_width / natural.x.max(1.0))
                    .min(fs(224.0) / natural.y.max(1.0))
                    .min(1.0);
                let size = egui::vec2(natural.x * scale, natural.y * scale);
                let rect = Rect::from_min_size(
                    egui::pos2(left + (available - size.x) / 2.0, y),
                    size,
                );
                let response = ui.interact(
                    rect,
                    egui::Id::new(("img", index, &image.src)),
                    egui::Sense::click_and_drag(),
                );
                if let Some(texture) = texture {
                    ui.painter().image(
                        texture.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().rect_filled(rect, CornerRadius::same(6), surface0());
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "imagem não encontrada",
                        FontId::proportional(fs(10.0)),
                        red(),
                    );
                }
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0, surface1().linear_multiply(0.6)),
                    egui::StrokeKind::Inside,
                );
                let caption = if image.alt.trim().is_empty() {
                    image.src.chars().take(48).collect::<String>()
                } else {
                    image.alt.clone()
                };
                let cap_width = available.max(fs(80.0));
                let font = FontId::proportional(fs(10.5));
                let expanded = self.caption_open.contains(&index);
                let caption_galley = if expanded {
                    ui.painter().layout(caption.clone(), font.clone(), overlay(), cap_width)
                } else {
                    let mut text = caption.clone();
                    let mut galley =
                        ui.painter().layout_no_wrap(text.clone(), font.clone(), overlay());
                    if galley.size().x > cap_width {
                        while !text.is_empty() && galley.size().x > cap_width {
                            text.pop();
                            galley = ui.painter().layout_no_wrap(
                                format!("{}…", text.trim_end()),
                                font.clone(),
                                overlay(),
                            );
                        }
                    }
                    galley
                };
                let caption_pos = egui::pos2(
                    left + (available - caption_galley.size().x) / 2.0,
                    rect.bottom() + fs(3.0),
                );
                ui.painter()
                    .galley(caption_pos, caption_galley.clone(), overlay());
                let caption_rect = Rect::from_min_size(
                    caption_pos,
                    caption_galley.size(),
                );
                let caption_hit = ui.interact(
                    caption_rect,
                    egui::Id::new(("cap", index, &image.src)),
                    egui::Sense::click(),
                );
                if caption_hit.clicked() {
                    if expanded {
                        self.caption_open.remove(&index);
                    } else {
                        self.caption_open.insert(index);
                    }
                }
                if caption_hit.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if response.drag_started() {
                    self.drag_image = Some(index);
                }
                if response.clicked() && self.drag_image.is_none() {
                    action = Some(Action::Image(image.src.clone()));
                }
                let mut image_action: Option<Action> = None;
                response.context_menu(|ui| {
                    ui.set_width(fs(150.0));
                    if ui.button("Visualizar imagem").clicked() {
                        image_action = Some(Action::Image(image.src.clone()));
                        ui.close();
                    }
                    if ui.button("Abrir local").clicked() {
                        image_action = Some(Action::OpenImage(image.src.clone()));
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .button(egui::RichText::new("Excluir").color(red()))
                        .clicked()
                    {
                        image_action = Some(Action::DeleteImage(image.src.clone()));
                        ui.close();
                    }
                });
                if image_action.is_some() {
                    action = image_action;
                }
                let consumed = rect.union(caption_rect).height() + fs(10.0);
                y = rect.bottom() + fs(6.0) + caption_galley.size().y + fs(6.0);
                let _ = consumed;
                let _ = missing;
                block_rects.push(
                    rect.union(caption_rect)
                        .expand2(egui::vec2(fs(4.0), fs(4.0))),
                );
                galleys.push((ui.painter().layout_no_wrap(String::new(), font.clone(), color), Pos2::ZERO, 0.0));
                continue;
            }

            let mut job = LayoutJob::default();
            let runs = &block.runs;
            let mut text = String::new();
            for run in runs {
                text.push_str(&run.text);
            }
            if block.kind == Kind::Code {
                let format = TextFormat {
                    font_id: font.clone(),
                    color: ink(),
                    ..Default::default()
                };
                job.append(&text, 0.0, format);
            } else {
                for run in runs {
                    let mut format = TextFormat {
                        font_id: font.clone(),
                        color,
                        ..Default::default()
                    };
                    if run.marks.bold {
                        format.font_id = bold(size);
                    }
                    if run.marks.italic {
                        format.italics = true;
                    }
                    if block.kind == Kind::Quote {
                        format.italics = true;
                    }
                    if run.marks.strike {
                        format.strikethrough = Stroke::new(1.2, subtext());
                    }
                    if run.marks.underline || run.link.is_some() {
                        format.underline = Stroke::new(1.0, if run.link.is_some() { blue() } else { subtext() });
                    }
                    if run.marks.code {
                        format.font_id = FontId::monospace(fs(12.5));
                        format.background = surface0().linear_multiply(0.7);
                        format.color = ink();
                    }
                    if run.link.is_some() {
                        format.color = blue();
                    }
                    if matches!(block.kind, Kind::Task(true)) {
                        format.strikethrough = Stroke::new(1.2, overlay());
                        if run.link.is_none() {
                            format.color = overlay();
                        }
                    }
                    job.append(&run.text, 0.0, format);
                }
            }
            let mut gutter = match block.kind {
                Kind::Bullet => fs(18.0),
                Kind::Ordered => fs(22.0),
                Kind::Task(_) => fs(20.0),
                Kind::Quote => fs(10.0),
                Kind::Code => fs(8.0),
                _ => 0.0,
            } + fs(2.0) * block.level as f32;
            if !block.list() && block.kind != Kind::Quote {
                gutter = 0.0;
            }
            let indent = if block.list() {
                block.level as f32 * fs(18.0)
            } else {
                0.0
            };
            job.wrap.max_width = (body_width - fs(2.0) - gutter - indent).max(fs(60.0));
            let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
            let text_x = left + indent + gutter;
            let mut text_y = y;
            if block.kind == Kind::Code {
                let rect = Rect::from_min_max(
                    egui::pos2(left, y - fs(2.0)),
                    egui::pos2(left + body_width, y + galley.size().y + fs(8.0)),
                );
                ui.painter().rect_filled(rect, CornerRadius::same(6), crust().linear_multiply(0.8));
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0, surface0().linear_multiply(0.7)),
                    egui::StrokeKind::Inside,
                );
                text_y += fs(4.0);
            }
            let origin = egui::pos2(text_x, text_y);
            if block.kind == Kind::Quote {
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        egui::pos2(left, y),
                        egui::vec2(2.0, galley.size().y.max(fs(16.0))),
                    ),
                    0.0,
                    surface1(),
                );
            }
            if let Kind::Task(done) = block.kind {
                let box_rect = Rect::from_center_size(
                    egui::pos2(left + fs(7.0), y + fs(9.0)),
                    egui::vec2(fs(12.0), fs(12.0)),
                );
                let response = ui.interact(
                    box_rect,
                    egui::Id::new(("task", index)),
                    egui::Sense::click(),
                );
                ui.painter().rect_filled(
                    box_rect,
                    CornerRadius::same(3),
                    if done { mauve().linear_multiply(0.35) } else { surface0().linear_multiply(0.6) },
                );
                ui.painter().rect_stroke(
                    box_rect,
                    CornerRadius::same(3),
                    Stroke::new(1.0, if done { mauve() } else { surface2() }),
                    egui::StrokeKind::Inside,
                );
                if done {
                    ui.painter().line_segment(
                        [
                            box_rect.left_center() + egui::vec2(fs(3.0), 0.0),
                            box_rect.center() + egui::vec2(0.0, fs(2.5)),
                        ],
                        Stroke::new(1.5, mauve()),
                    );
                    ui.painter().line_segment(
                        [
                            box_rect.center() + egui::vec2(0.0, fs(2.5)),
                            box_rect.right_center() + egui::vec2(-fs(2.5), -fs(2.0)),
                        ],
                        Stroke::new(1.5, mauve()),
                    );
                }
                if response.clicked() {
                    if let Kind::Task(done) = self.doc.blocks[index].kind {
                        self.doc.blocks[index].kind = Kind::Task(!done);
                    }
                    self.scroll_to_caret = false;
                }
            } else if matches!(block.kind, Kind::Bullet | Kind::Ordered) {
                let label = if block.kind == Kind::Bullet {
                    "•".to_string()
                } else {
                    let mut count = 1usize;
                    let mut cursor = index;
                    while cursor > 0 && matches!(self.doc.blocks[cursor - 1].kind, Kind::Ordered) {
                        count += 1;
                        cursor -= 1;
                    }
                    format!("{count}.")
                };
                ui.painter().text(
                    egui::pos2(left + indent + gutter - fs(4.0), y + fs(1.0)),
                    egui::Align2::RIGHT_TOP,
                    label,
                    FontId::proportional(fs(12.5)),
                    if block.kind == Kind::Ordered { mauve() } else { mauve() },
                );
            }
            if block.kind == Kind::H3 {
                // sem transformação do texto (offsets continuam corretos)
            }
            ui.painter().galley(origin, galley.clone(), color);
            if text.is_empty() && block.kind == Kind::Para && self.doc.blocks.len() == 1 {
                ui.painter().text(
                    origin,
                    egui::Align2::LEFT_TOP,
                    "escreva aqui…",
                    FontId::proportional(fs(14.0)),
                    if cfg!(target_os = "android") {
                        subtext()
                    } else {
                        overlay().linear_multiply(0.7)
                    },
                );
            }
            galleys.push((galley.clone(), origin, body_width));

            // seleção
            let sel_a = if selection.0.block == index {
                Some(selection.0.offset)
            } else if selection.0.block < index {
                Some(0)
            } else {
                None
            };
            let sel_b = if selection.1.block == index {
                Some(selection.1.offset)
            } else if selection.1.block > index {
                Some(block_text_len(&block))
            } else {
                None
            };
            if let (Some(a), Some(b)) = (sel_a, sel_b) {
                if a != b {
                    paint_selection(ui, &galley, origin, a.min(b), b.max(a));
                }
            }

            // caret (desenhado no fim, por cima de tudo)
            if has_focus && self.caret.block == index {
                let cursor = CCursor::new(self.caret.offset.min(block_text_len(&block)));
                let rect = galley.pos_from_cursor(cursor);
                let top = origin + rect.min.to_vec2();
                let height = rect.height().max(fs(14.0));
                let caret_rect_now = Rect::from_min_max(
                    top,
                    egui::pos2(top.x + 1.5, top.y + height),
                );
                caret_rect = Some(caret_rect_now);
                caret_font = Some((font.clone(), color));
            }
            let height = galley.size().y.max(fs(18.0)) + fs(2.0);
            let hit_rect = Rect::from_min_size(
                egui::pos2(left, y - fs(2.0)),
                egui::vec2(body_width, height),
            );
            // clique no texto
            if let Some(pointer) = ui.ctx().input(|input| input.pointer.interact_pos()) {
                if hit_rect.contains(pointer)
                    && ui.ctx().input(|input| input.pointer.primary_clicked() || input.pointer.primary_pressed())
                {
                    let local = pointer - origin;
                    let cursor = galley.cursor_from_pos(local);
                    click_block = Some(index);
                    click_pos = Some(pointer);
                    if input_click_count(ui) >= 3 {
                        triple = true;
                    } else if input_click_count(ui) == 2 {
                        double = true;
                    }
                    let _ = cursor;
                }
            }
            block_rects.push(hit_rect);
            y += height + bottom;
            let _ = text_x;
        }

        let content_height = y - ui.cursor().min.y;
        let (trailing_rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), content_height.max(fs(40.0))),
            egui::Sense::hover(),
        );

        // clique em área vazia: usa o bloco mais próximo ou cria parágrafo no fim
        if click_block.is_none() && action.is_none() {
            let clicked = ui.ctx().input(|input| {
                input.pointer.primary_clicked()
                    && input
                        .pointer
                        .interact_pos()
                        .map(|pos| ui.clip_rect().contains(pos))
                        .unwrap_or(false)
            });
            if clicked {
                if let Some(pointer) = ui.ctx().input(|input| input.pointer.interact_pos()) {
                    let inside_rects = block_rects
                        .iter()
                        .position(|rect| rect.contains(pointer));
                    let mut index = inside_rects.unwrap_or_else(|| {
                        block_rects
                            .iter()
                            .enumerate()
                            .min_by(|(_, a), (_, b)| {
                                (a.center().y - pointer.y)
                                    .abs()
                                    .total_cmp(&(b.center().y - pointer.y).abs())
                            })
                            .map(|(index, _)| index)
                            .unwrap_or(0)
                    });
                    if pointer.y > trailing_rect.bottom() - fs(2.0)
                        || self.doc.blocks.is_empty()
                    {
                        let last_empty = self
                            .doc
                            .blocks
                            .last()
                            .map(|block| {
                                block.image.is_none() && block.text().trim().is_empty()
                            })
                            .unwrap_or(false);
                        if last_empty {
                            index = self.doc.blocks.len() - 1;
                        } else {
                            self.doc.blocks.push(Block::para());
                            index = self.doc.blocks.len() - 1;
                        }
                    } else if self.doc.blocks[index].image.is_some() {
                        let at = if pointer.y > block_rects[index].center().y {
                            index + 1
                        } else {
                            index
                        };
                        self.doc.blocks.insert(at, Block::para());
                        index = at;
                    }
                    click_block = Some(index);
                    click_pos = Some(pointer);
                }
            }
        }

        if let (Some(index), Some(pointer)) = (click_block, click_pos) {
            self.focus = true;
            ui.memory_mut(|memory| memory.request_focus(egui::Id::new("rich-editor")));
            let offset = galleys
                .get(index)
                .map(|(galley, origin, _)| {
                    galley
                        .cursor_from_pos(clamp_to_galley(pointer - *origin, galley))
                        .index.0
                        .min(self.doc.char_len(index))
                })
                .unwrap_or(0);
            if triple {
                self.anchor = Some(Caret { block: index, offset: 0 });
                self.caret = Caret {
                    block: index,
                    offset: self.doc.char_len(index),
                };
            } else if double {
                let text: Vec<char> = self.doc.text(index).chars().collect();
                let mut start = offset.min(text.len());
                let mut end = start;
                while start > 0 && text[start - 1].is_alphanumeric() {
                    start -= 1;
                }
                while end < text.len() && text[end].is_alphanumeric() {
                    end += 1;
                }
                self.anchor = Some(Caret { block: index, offset: start });
                self.caret = Caret { block: index, offset: end };
            } else if ui.ctx().input(|input| input.modifiers.shift) {
                if self.anchor.is_none() {
                    self.anchor = Some(self.caret);
                }
                self.caret = Caret { block: index, offset };
            } else {
                self.anchor = Some(Caret { block: index, offset });
                self.caret = Caret { block: index, offset };
            }
            self.stored = self.marks_at(self.caret);
            self.desired_x = None;
        }

        // arraste de seleção
        if ui.ctx().input(|input| input.pointer.primary_down()) {
            if let Some(pointer) = ui.ctx().input(|input| input.pointer.interact_pos()) {
                if ui.ctx().input(|input| input.pointer.delta().length() > 0.0) && click_block.is_none() {
                    if let Some(index) = self.block_at(pointer, &galleys, &block_rects) {
                        if self.anchor.is_some() {
                            let (galley, origin, _) = &galleys[index];
                            let offset = galley
                                .cursor_from_pos(clamp_to_galley(pointer - *origin, galley))
                                .index.0
                                .min(self.doc.char_len(index));
                            self.caret = Caret { block: index, offset };
                            let clip = ui.clip_rect();
                            self.scroll_to_caret =
                                pointer.y < clip.top() + fs(18.0)
                                    || pointer.y > clip.bottom() - fs(18.0);
                        }
                    }
                }
            }
        }

        if let Some(from) = self.drag_image {
            if let Some(pointer) = ui.ctx().input(|input| input.pointer.interact_pos()) {
                let slot = block_rects
                    .iter()
                    .filter(|rect| pointer.y > rect.center().y)
                    .count();
                let line_y = if slot < block_rects.len() {
                    block_rects[slot].top() - fs(2.0)
                } else {
                    block_rects
                        .last()
                        .map(|rect| rect.bottom() + fs(2.0))
                        .unwrap_or(pointer.y)
                };
                let left = block_rects.first().map(|rect| rect.left()).unwrap_or(left);
                let right = block_rects.first().map(|rect| rect.right()).unwrap_or(left + body_width);
                ui.painter().line_segment(
                    [egui::pos2(left, line_y), egui::pos2(right, line_y)],
                    egui::Stroke::new(2.0, mauve()),
                );
                if let Some(source) = block_rects.get(from) {
                    let ghost = Rect::from_min_size(
                        egui::pos2(source.left(), pointer.y - source.height() / 2.0),
                        source.size(),
                    );
                    ui.painter().rect_filled(
                        ghost,
                        CornerRadius::same(6),
                        mantle().gamma_multiply(0.9),
                    );
                    ui.painter().rect_stroke(
                        ghost,
                        CornerRadius::same(6),
                        egui::Stroke::new(1.0, mauve().linear_multiply(0.8)),
                        egui::StrokeKind::Inside,
                    );
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                if ui.ctx().input(|input| input.pointer.any_released()) {
                    let to = if slot > from { slot - 1 } else { slot };
                    let to = to.min(self.doc.blocks.len().saturating_sub(1));
                    if to != from {
                        let block = self.doc.blocks.remove(from);
                        self.doc.blocks.insert(to, block);
                        self.caret = Caret { block: to, offset: 0 };
                        self.anchor = None;
                    }
                    self.drag_image = None;
                    self.scroll_to_caret = false;
                }
            } else if !ui.ctx().input(|input| input.pointer.primary_down()) {
                self.drag_image = None;
            }
        }
        self.block_rects = block_rects.clone();
        if self.drag_image.is_none() {
            if let Some(pointer) = ui.ctx().input(|input| input.pointer.hover_pos()) {
                if ui.clip_rect().contains(pointer)
                    && self.block_at(pointer, &galleys, &block_rects).is_some()
                {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                }
            }
        }

        self.galleys = galleys;
        if let (true, Some(rect)) = (has_focus, caret_rect) {
            let phase = (ui.ctx().input(|input| input.time) * 2.0).fract();
            if phase < 0.5 {
                ui.painter()
                    .rect_filled(rect.expand2(egui::vec2(0.0, fs(1.0))), 0.0, ink());
            }
        }
        if has_focus && !self.keys_blocked {
            if let (Some(rect), Some((font, color))) = (caret_rect, caret_font.as_ref()) {
                if !self.preedit.is_empty() {
                    let galley = ui.painter().layout_no_wrap(
                        self.preedit.clone(),
                        font.clone(),
                        *color,
                    );
                    let pos = egui::pos2(rect.left() + fs(1.0), rect.top());
                    ui.painter().galley(pos, galley.clone(), *color);
                    let y = pos.y + galley.size().y;
                    ui.painter().line_segment(
                        [egui::pos2(pos.x, y), egui::pos2(pos.x + galley.size().x, y)],
                        egui::Stroke::new(1.0, *color),
                    );
                }
                ui.ctx().output_mut(|out| {
                    out.ime = Some(egui::output::IMEOutput {
                        purpose: egui::IMEPurpose::Normal,
                        rect: ui.clip_rect(),
                        cursor_rect: rect,
                        should_interrupt_composition: false,
                    });
                });
            }
        }
        if self.scroll_to_caret {
            if let Some(rect) = caret_rect {
                ui.scroll_to_rect(rect.expand2(egui::vec2(0.0, fs(30.0))), Some(egui::Align::Center));
            }
            self.scroll_to_caret = false;
        }
        if ui.ctx().memory(|memory| memory.has_focus(egui::Id::new("rich-editor"))) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
        action.or_else(|| self.last_action.take())
    }

    fn block_at(
        &self,
        pointer: Pos2,
        galleys: &[(Arc<egui::Galley>, Pos2, f32)],
        block_rects: &[Rect],
    ) -> Option<usize> {
        if let Some(index) = block_rects.iter().position(|rect| rect.contains(pointer)) {
            return Some(index);
        }
        for (index, (galley, origin, _)) in galleys.iter().enumerate() {
            let height = galley.size().y.max(fs(18.0));
            let rect = Rect::from_min_size(*origin, egui::vec2(galley.size().x, height));
            if pointer.y >= rect.top() - fs(4.0) && pointer.y <= rect.bottom() + fs(10.0) {
                return Some(index);
            }
        }
        None
    }
}

fn clamp_to_galley(local: egui::Vec2, galley: &egui::Galley) -> egui::Vec2 {
    let size = galley.size();
    egui::vec2(
        local.x.clamp(0.0, size.x.max(1.0)),
        local.y.clamp(0.0, (size.y - 0.5).max(0.0)),
    )
}

fn input_click_count(ui: &egui::Ui) -> u32 {
    ui.ctx().input(|input| input.pointer.button_double_clicked(egui::PointerButton::Primary) as u32 * 2
        + input.pointer.button_triple_clicked(egui::PointerButton::Primary) as u32 * 3)
}

fn paint_selection(ui: &egui::Ui, galley: &egui::Galley, origin: Pos2, a: usize, b: usize) {
    let mut char_index = 0usize;
    for row in &galley.rows {
        let len = row.glyphs.len();
        let start = char_index;
        let end = char_index + len;
        if end > a && start < b {
            let lo = a.max(start) - start;
            let hi = b.min(end) - start;
            let x0 = row
                .glyphs
                .get(lo)
                .map(|glyph| origin.x + glyph.pos.x)
                .unwrap_or_else(|| origin.x + row.size.x);
            let x1 = row
                .glyphs
                .get(hi.saturating_sub(1))
                .map(|glyph| origin.x + glyph.pos.x + glyph.advance_width)
                .unwrap_or(x0 + 2.0);
            let rect = Rect::from_min_max(
                egui::pos2(x0, origin.y + row.min_y()),
                egui::pos2(x1.max(x0 + 1.0), origin.y + row.max_y()),
            );
            ui.painter()
                .rect_filled(rect, 0.0, mauve().linear_multiply(0.35));
        }
        char_index = end + if row.ends_with_newline { 1 } else { 0 };
    }
}

// ---------------------------------------------------------------- helpers de runs

fn block_text_len(block: &Block) -> usize {
    block.runs.iter().map(|run| run.text.chars().count()).sum()
}

fn split_runs(runs: &[Run], offset: usize) -> (Vec<Run>, Vec<Run>) {
    let mut left: Vec<Run> = Vec::new();
    let mut right: Vec<Run> = Vec::new();
    let mut at = 0usize;
    let mut done = false;
    for run in runs {
        let len = run.text.chars().count();
        if done {
            right.push(run.clone());
            continue;
        }
        if offset >= at + len {
            left.push(run.clone());
            at += len;
            continue;
        }
        if offset <= at {
            done = true;
            right.push(run.clone());
            continue;
        }
        let local = offset - at;
        let chars: Vec<char> = run.text.chars().collect();
        let first: String = chars[..local].iter().collect();
        let second: String = chars[local..].iter().collect();
        if !first.is_empty() {
            left.push(Run {
                text: first,
                marks: run.marks,
                link: run.link.clone(),
            });
        }
        if !second.is_empty() {
            right.push(Run {
                text: second,
                marks: run.marks,
                link: run.link.clone(),
            });
        }
        done = true;
        at += len;
    }
    (merge_runs(left), merge_runs(right))
}

fn insert_runs(block: &mut Block, offset: usize, text: &str, marks: Marks) {
    if block.kind == Kind::Code {
        let existing = block.text();
        let chars: Vec<char> = existing.chars().collect();
        let at = offset.min(chars.len());
        let mut out: String = chars[..at].iter().collect();
        out.push_str(text);
        out.extend(&chars[at..]);
        block.runs = vec![Run {
            text: out,
            marks: Marks {
                code: true,
                ..Default::default()
            },
            link: None,
        }];
        return;
    }
    let (mut left, right) = split_runs(&block.runs, offset);
    if !text.is_empty() {
        left.push(Run {
            text: text.to_string(),
            marks,
            link: None,
        });
    }
    left.extend(right);
    block.runs = merge_runs(left);
}

fn delete_range_runs(block: &mut Block, start: usize, end: usize) {
    if end <= start {
        return;
    }
    let (left, _) = split_runs(&block.runs, start);
    let (_, right) = split_runs(&block.runs, end);
    let mut runs = left;
    runs.extend(right);
    block.runs = merge_runs(runs);
}

fn toggle_runs(runs: &[Run], start: usize, end: usize, mark: Mark) -> Vec<Run> {
    let (before, rest) = split_runs(runs, start);
    let (middle, after) = split_runs(&rest, end - start);
    let mut out = before;
    for mut run in middle {
        run.marks.apply(mark);
        out.push(run);
    }
    out.extend(after);
    merge_runs(out)
}

impl Doc {
    fn merge(&mut self, target: usize, source: usize) {        if source >= self.blocks.len() || target >= self.blocks.len() {
            return;
        }
        if self.blocks[source].image.is_some() {
            self.blocks.remove(source);
            return;
        }
        if self.blocks[target].image.is_some() {
            self.blocks.remove(source);
            return;
        }
        let mut runs = self.blocks[target].runs.clone();
        runs.extend(self.blocks[source].runs.clone());
        self.blocks[target].runs = merge_runs(runs);
        self.blocks.remove(source);
        if self.blocks.is_empty() {
            self.blocks.push(Block::para());
        }
    }

    fn delete(&mut self, a: Caret, b: Caret) {
        if a.block == b.block {
            if let Some(block) = self.blocks.get_mut(a.block) {
                delete_range_runs(block, a.offset, b.offset);
            }
            return;
        }
        if let Some(block) = self.blocks.get_mut(a.block) {
            delete_range_runs(block, a.offset, block_text_len(block));
        }
        for _ in a.block + 1..b.block {
            if a.block + 1 < self.blocks.len() {
                self.blocks.remove(a.block + 1);
            }
        }
        if a.block + 1 < self.blocks.len() {
            let (_, right) = split_runs(&self.blocks[a.block + 1].runs.clone(), b.offset);
            let _ = right;
            self.blocks[a.block + 1].runs = split_runs(&self.blocks[a.block + 1].runs.clone(), b.offset).1;
            self.merge(a.block, a.block + 1);
        }
        if self.blocks.is_empty() {
            self.blocks.push(Block::para());
        }
    }
}

#[cfg(test)]
mod command_tests {
    use super::*;

    #[test]
    fn typing_and_enter_split() {
        let mut ed = Editor::new("um");
        ed.caret.offset = 2;
        ed.insert(" x");
        assert_eq!(ed.markdown(), "um x");
        ed.enter();
        ed.insert("dois");
        assert_eq!(ed.doc.blocks.len(), 2);
        assert_eq!(ed.markdown(), "um x\n\ndois");
    }

    #[test]
    fn input_rule_bullet_and_enter() {
        let mut ed = Editor::new("");
        ed.insert("-");
        ed.insert_char(' ');
        assert_eq!(ed.doc.blocks[0].kind, Kind::Bullet);
        ed.insert("item");
        ed.enter();
        assert_eq!(ed.doc.blocks.len(), 2);
        assert_eq!(ed.doc.blocks[1].kind, Kind::Bullet);
        ed.enter();
        assert_eq!(ed.doc.blocks[1].kind, Kind::Para);
    }

    #[test]
    fn mark_toggle_roundtrip() {
        let mut ed = Editor::new("abc");
        ed.anchor = Some(Caret { block: 0, offset: 0 });
        ed.caret = Caret { block: 0, offset: 3 };
        ed.toggle_mark(Mark::Bold);
        assert_eq!(ed.markdown(), "**abc**");
        ed.toggle_mark(Mark::Bold);
        assert_eq!(ed.markdown(), "abc");
    }

    #[test]
    fn task_and_quote_parse() {
        let doc = parse("- [x] feito\n\n> fala");
        assert!(matches!(doc.blocks[0].kind, Kind::Task(true)));
        assert_eq!(doc.blocks[1].kind, Kind::Quote);
    }

    #[test]
    fn emoji_paste_backspace_cycles() {
        let mut ed = Editor::new("");
        for _ in 0..5 {
            ed.insert("\u{1F913}");
            assert_eq!(ed.caret.offset, 1);
            assert!(ed.markdown().contains('\u{1F913}'));
            ed.backspace();
            assert_eq!(ed.caret.offset, 0);
            assert_eq!(ed.markdown(), "");
        }
    }

    #[test]
    fn emoji_markdown_roundtrip() {
        let mut ed = Editor::new("");
        ed.insert("teste \u{1F913}");
        let body = ed.markdown();
        assert_eq!(body, "teste \u{1F913}");
        let mut again = Editor::new(&body);
        again.caret = Caret { block: 0, offset: 7 };
        assert_eq!(again.markdown(), body);
    }
}
