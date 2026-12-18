use std::{
    collections::HashMap,
    path::Path,
    sync::{
        LazyLock,
        atomic::{AtomicU64, Ordering},
        mpsc::Sender,
    },
};

use cpui::{Align, Bitmap, Color, Ui, Waker, Window};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use syntect::{easy::HighlightLines, highlighting::ThemeSet, parsing::SyntaxSet};

use crate::{clipboard, latex, mermaid};

#[derive(Clone, Default)]
pub struct Document {
    blocks: Vec<Block>,
}

#[derive(Clone)]
enum Block {
    Heading(u8, Vec<Inline>),
    Paragraph(Vec<Inline>),
    Code {
        language: String,
        code: String,
    },
    Quote(Vec<Block>),
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Block>>,
    },
    Table {
        alignments: Vec<Alignment>,
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Rule,
}

#[derive(Clone)]
enum Inline {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        strike: bool,
    },
    Code(String),
    Link {
        content: Vec<Inline>,
        destination: String,
    },
    Image {
        destination: String,
        alt: String,
    },
    Math {
        source: String,
        display: bool,
    },
    Task(bool),
    Break,
}

#[derive(Clone, Default)]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
}

pub enum PreviewEvent {
    Parsed {
        window: Window,
        generation: u64,
        document: Document,
    },
    Image {
        window: Window,
        destination: String,
        result: Result<Bitmap, String>,
    },
    Mermaid {
        window: Window,
        key: MermaidKey,
        result: Result<Bitmap, String>,
    },
    Latex {
        window: Window,
        key: FormulaKey,
        result: Result<latex::RenderedFormula, String>,
    },
}

#[derive(Clone, Hash, PartialEq, Eq)]
pub struct MermaidKey {
    source: String,
    dark: bool,
}

#[derive(Clone, Hash, PartialEq, Eq)]
pub struct FormulaKey {
    source: String,
    inline: bool,
    font_size: u32,
    foreground: String,
    opacity: u32,
}

#[derive(Clone)]
enum Resource<T> {
    Pending,
    Ready(T),
    Failed(String),
}

#[derive(Default)]
pub struct Preview {
    document: Document,
    generation: u64,
    loaded: bool,
    images: HashMap<String, Resource<Bitmap>>,
    diagrams: HashMap<MermaidKey, Resource<Bitmap>>,
    formulas: HashMap<FormulaKey, Resource<latex::RenderedFormula>>,
}

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

impl Preview {
    pub fn parse(
        &mut self,
        window: Window,
        source: &str,
        tx: &Sender<PreviewEvent>,
        waker: &Waker,
    ) {
        let generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        self.generation = generation;
        self.loaded = false;
        let source = source.to_string();
        let tx = tx.clone();
        let waker = waker.clone();
        std::thread::spawn(move || {
            let document = parse(&source);
            let _ = tx.send(PreviewEvent::Parsed {
                window,
                generation,
                document,
            });
            waker.wake();
        });
    }

    pub fn is_ready(&self) -> bool {
        self.loaded
    }

    pub fn is_settled(&self) -> bool {
        !self
            .images
            .values()
            .any(|resource| matches!(resource, Resource::Pending))
            && !self
                .diagrams
                .values()
                .any(|resource| matches!(resource, Resource::Pending))
            && !self
                .formulas
                .values()
                .any(|resource| matches!(resource, Resource::Pending))
    }

    pub fn apply(&mut self, event: PreviewEvent) {
        match event {
            PreviewEvent::Parsed {
                generation,
                document,
                ..
            } => {
                if generation == self.generation {
                    self.document = document;
                    self.loaded = true;
                }
            }
            PreviewEvent::Image {
                destination,
                result,
                ..
            } => {
                self.images.insert(destination, resource(result));
            }
            PreviewEvent::Mermaid { key, result, .. } => {
                self.diagrams.insert(key, resource(result));
            }
            PreviewEvent::Latex { key, result, .. } => {
                self.formulas.insert(key, resource(result));
            }
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui<'_>,
        window: Window,
        note_path: Option<&Path>,
        dark: bool,
        max_width: f32,
        tx: &Sender<PreviewEvent>,
    ) -> Option<String> {
        let document = std::mem::take(&mut self.document);
        let waker = ui.waker();
        let clicked = self.show_blocks(
            ui,
            window,
            &document.blocks,
            note_path,
            dark,
            max_width,
            tx,
            &waker,
        );
        self.document = document;
        clicked
    }

    fn show_blocks(
        &mut self,
        ui: &mut Ui<'_>,
        window: Window,
        blocks: &[Block],
        note_path: Option<&Path>,
        dark: bool,
        max_width: f32,
        tx: &Sender<PreviewEvent>,
        waker: &Waker,
    ) -> Option<String> {
        let mut clicked = None;
        for block in blocks {
            ui.key(block as *const Block, |ui| match block {
                Block::Heading(level, inlines) => {
                    let size = match level {
                        1 => 30.0,
                        2 => 24.0,
                        3 => 20.0,
                        _ => 17.0,
                    };
                    let border = ui.theme().border;
                    ui.column()
                        .w_fill()
                        .pt(if *level == 1 { 4 } else { 8 })
                        .pb(6)
                        .gap(6)
                        .children(|ui| {
                            ui.column().w_fill().text_size(size).children(|ui| {
                                merge_click(
                                    &mut clicked,
                                    self.show_inlines(
                                        ui,
                                        window,
                                        inlines,
                                        note_path,
                                        dark,
                                        max_width,
                                        tx,
                                        waker,
                                        None,
                                    ),
                                );
                            });
                            if *level <= 2 {
                                ui.column().w_fill().h(1).bg(border).children(|_| {});
                            }
                        });
                }
                Block::Paragraph(inlines) => {
                    ui.column().w_fill().py(4).children(|ui| {
                        merge_click(
                            &mut clicked,
                            self.show_inlines(
                                ui,
                                window,
                                inlines,
                                note_path,
                                dark,
                                max_width,
                                tx,
                                waker,
                                None,
                            ),
                        );
                    });
                }
                Block::Code { language, code } => {
                    if language.eq_ignore_ascii_case("mermaid") {
                        self.show_mermaid(ui, window, code, dark, max_width, tx, waker);
                    } else {
                        show_code(ui, language, code, dark);
                    }
                }
                Block::Quote(children) => {
                    let accent = ui.theme().accent;
                    let muted = ui.theme().muted;
                    ui.row().w_fill().my(4).children(|ui| {
                        ui.column().w(3).h_fill().bg(accent).children(|_| {});
                        ui.column().w_fill().px(12).py(4).bg(muted).children(|ui| {
                            merge_click(
                                &mut clicked,
                                self.show_blocks(
                                    ui,
                                    window,
                                    children,
                                    note_path,
                                    dark,
                                    max_width - 16.0,
                                    tx,
                                    waker,
                                ),
                            );
                        });
                    });
                }
                Block::List { ordered, start, items } => {
                    ui.column().w_fill().gap(2).children(|ui| {
                        for (index, item) in items.iter().enumerate() {
                            let task = item.first().and_then(|block| match block {
                                Block::Paragraph(inlines) => {
                                    inlines.iter().find_map(|inline| match inline {
                                        Inline::Task(checked) => Some(*checked),
                                        _ => None,
                                    })
                                }
                                _ => None,
                            });
                            let marker = if task.is_some() {
                                String::new()
                            } else if *ordered {
                                format!("{}.", start + index as u64)
                            } else {
                                "•".to_string()
                            };
                            ui.row().w_fill().items_start().gap(8).children(|ui| {
                                ui.column().w(22).children(|ui| {
                                    ui.text(marker).muted().selectable();
                                });
                                ui.column().w_fill().children(|ui| {
                                    merge_click(
                                        &mut clicked,
                                        self.show_blocks(
                                            ui,
                                            window,
                                            item,
                                            note_path,
                                            dark,
                                            max_width - 30.0,
                                            tx,
                                            waker,
                                        ),
                                    );
                                });
                            });
                        }
                    });
                }
                Block::Table {
                    alignments,
                    head,
                    rows,
                } => {
                    let columns = head
                        .len()
                        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
                        .max(1);
                    let border = ui.theme().border;
                    let muted = ui.theme().muted;
                    ui.grid_cols(columns as u32).w_fill().items_stretch().my(6).children(|ui| {
                        for row in std::iter::once(head).chain(rows.iter()) {
                            for index in 0..columns {
                                let cell = row.get(index).cloned().unwrap_or_default();
                                let is_head = std::ptr::eq(row, head);
                                let align = match alignments
                                    .get(index)
                                    .copied()
                                    .unwrap_or(Alignment::None)
                                {
                                    Alignment::Center => Align::Center,
                                    Alignment::Right => Align::End,
                                    _ => Align::Start,
                                };
                                ui.column()
                                    .w_fill()
                                    .p(6)
                                    .border(1, border)
                                    .when(is_head, |cell| cell.bg(muted))
                                    .children(|ui| {
                                        if is_head {
                                            ui.column().w_fill().children(|ui| {
                                                merge_click(
                                                    &mut clicked,
                                                    self.show_inlines(
                                                        ui,
                                                        window,
                                                        &cell,
                                                        note_path,
                                                        dark,
                                                        max_width / columns as f32,
                                                        tx,
                                                        waker,
                                                        Some(align),
                                                    ),
                                                );
                                            });
                                        } else {
                                            merge_click(
                                                &mut clicked,
                                                self.show_inlines(
                                                    ui,
                                                    window,
                                                    &cell,
                                                    note_path,
                                                    dark,
                                                    max_width / columns as f32,
                                                    tx,
                                                    waker,
                                                    Some(align),
                                                ),
                                            );
                                        }
                                    });
                            }
                        }
                    });
                }
                Block::Rule => {
                    let border = ui.theme().border;
                    ui.column().w_fill().h(1).my(10).bg(border).children(|_| {});
                }
            });
        }
        clicked
    }

    fn show_inlines(
        &mut self,
        ui: &mut Ui<'_>,
        window: Window,
        inlines: &[Inline],
        note_path: Option<&Path>,
        dark: bool,
        max_width: f32,
        tx: &Sender<PreviewEvent>,
        waker: &Waker,
        align: Option<Align>,
    ) -> Option<String> {
        let mut clicked = None;
        let mut start = 0;
        for index in 0..=inlines.len() {
            let resource = inlines
                .get(index)
                .filter(|inline| matches!(inline, Inline::Image { .. } | Inline::Math { .. }));
            if index < inlines.len() && resource.is_none() {
                continue;
            }
            if start < index {
                merge_click(&mut clicked, show_text_inlines(ui, &inlines[start..index], align));
            }
            if let Some(inline) = resource {
                match inline {
                    Inline::Image { destination, alt } => {
                        self.show_image(
                            ui,
                            window,
                            destination,
                            alt,
                            note_path,
                            max_width,
                            tx,
                            waker,
                        );
                    }
                    Inline::Math { source, display } => {
                        self.show_formula(ui, window, source, !display, dark, tx, waker);
                    }
                    _ => unreachable!(),
                }
            }
            start = index + 1;
        }
        clicked
    }

    fn show_image(
        &mut self,
        ui: &mut Ui<'_>,
        window: Window,
        destination: &str,
        alt: &str,
        note_path: Option<&Path>,
        max_width: f32,
        tx: &Sender<PreviewEvent>,
        waker: &Waker,
    ) {
        if !self.images.contains_key(destination) {
            self.images
                .insert(destination.to_string(), Resource::Pending);
            let destination = destination.to_string();
            let note_path = note_path.map(Path::to_path_buf);
            let tx = tx.clone();
            let waker = waker.clone();
            std::thread::spawn(move || {
                let result = clipboard::load_image(&destination, note_path.as_deref());
                let _ = tx.send(PreviewEvent::Image {
                    window,
                    destination,
                    result,
                });
                waker.wake();
            });
        }
        match self.images.get(destination) {
            Some(Resource::Ready(bitmap)) => show_bitmap(ui, bitmap, alt, max_width),
            Some(Resource::Failed(error)) => {
                ui.alert(format!("无法显示图片 {alt}：{error}")).warning();
            }
            _ => {
                ui.text(format!("正在加载图片：{alt}"))
                    .muted()
                    .text_sm()
                    .selectable();
            }
        }
    }

    fn show_mermaid(
        &mut self,
        ui: &mut Ui<'_>,
        window: Window,
        source: &str,
        dark: bool,
        max_width: f32,
        tx: &Sender<PreviewEvent>,
        waker: &Waker,
    ) {
        let key = MermaidKey {
            source: source.to_string(),
            dark,
        };
        if !self.diagrams.contains_key(&key) {
            self.diagrams.insert(key.clone(), Resource::Pending);
            let tx = tx.clone();
            let waker = waker.clone();
            let job_key = key.clone();
            std::thread::spawn(move || {
                let result = mermaid::render_diagram(&job_key.source, job_key.dark);
                let _ = tx.send(PreviewEvent::Mermaid {
                    window,
                    key: job_key,
                    result,
                });
                waker.wake();
            });
        }
        match self.diagrams.get(&key) {
            Some(Resource::Ready(bitmap)) => show_bitmap(ui, bitmap, "Mermaid 图表", max_width),
            Some(Resource::Failed(error)) => {
                ui.alert(format!("Mermaid 渲染失败：{error}")).danger();
                show_code(ui, "mermaid", source, dark);
            }
            _ => {
                ui.text("正在渲染 Mermaid 图表…").muted().text_sm();
            }
        }
    }

    fn show_formula(
        &mut self,
        ui: &mut Ui<'_>,
        window: Window,
        source: &str,
        inline: bool,
        dark: bool,
        tx: &Sender<PreviewEvent>,
        waker: &Waker,
    ) {
        let theme = ui.theme();
        let (foreground, opacity) = latex::svg_color(theme.foreground);
        let key = FormulaKey {
            source: source.to_string(),
            inline,
            font_size: theme.font_size.to_bits(),
            foreground,
            opacity: opacity.to_bits(),
        };
        if !self.formulas.contains_key(&key) {
            self.formulas.insert(key.clone(), Resource::Pending);
            let tx = tx.clone();
            let waker = waker.clone();
            let job_key = key.clone();
            std::thread::spawn(move || {
                let result = latex::render_formula(
                    &job_key.source,
                    job_key.inline,
                    f32::from_bits(job_key.font_size),
                    &job_key.foreground,
                    f32::from_bits(job_key.opacity),
                );
                let _ = tx.send(PreviewEvent::Latex {
                    window,
                    key: job_key,
                    result,
                });
                waker.wake();
            });
        }
        match self.formulas.get(&key) {
            Some(Resource::Ready(formula)) => {
                ui.column().w_fill().items_center().py(2).children(|ui| {
                    ui.image(&formula.image)
                        .size(formula.width, formula.height)
                        .alt(format!("LaTeX 公式：{source}"));
                });
            }
            Some(Resource::Failed(_)) => {
                ui.text(source).italic().selectable();
            }
            _ => {
                ui.text(source).italic().muted().selectable();
            }
        }
        let _ = dark;
    }
}

fn resource<T>(result: Result<T, String>) -> Resource<T> {
    match result {
        Ok(value) => Resource::Ready(value),
        Err(error) => Resource::Failed(error),
    }
}

fn show_bitmap(ui: &mut Ui<'_>, bitmap: &Bitmap, alt: &str, max_width: f32) {
    let (pixel_width, pixel_height) = bitmap.size();
    let width = (pixel_width as f32).min(max_width.max(80.0));
    let height = width * pixel_height as f32 / pixel_width.max(1) as f32;
    ui.column().w_fill().items_center().py(4).children(|ui| {
        ui.image(bitmap).size(width, height).alt(alt);
    });
}

fn show_text_inlines(ui: &mut Ui<'_>, inlines: &[Inline], align: Option<Align>) -> Option<String> {
    let rich = ui
        .rich_text::<String>(|text| {
            for inline in inlines {
                show_inline(text, inline, None);
            }
        })
        .selectable()
        .w_fill();
    match align {
        Some(align) => rich.text_align(align).clicked_key(),
        None => rich.clicked_key(),
    }
}

fn merge_click(clicked: &mut Option<String>, next: Option<String>) {
    if clicked.is_none() {
        *clicked = next;
    }
}

fn show_inline(text: &mut cpui::RichTextUi<'_, '_, String>, inline: &Inline, link: Option<&str>) {
    match inline {
        Inline::Text {
            text: value,
            bold,
            italic,
            strike,
        } => {
            let mut run = match link {
                Some(destination) => text.link(value, destination.to_string()),
                None => text.text(value),
            };
            if *bold {
                run = run.font_bold();
            }
            if *italic {
                run = run.italic();
            }
            if *strike {
                run.line_through();
            }
        }
        Inline::Code(value) => {
            text.code(value);
        }
        Inline::Link {
            content,
            destination,
        } => {
            for inline in content {
                show_inline(text, inline, Some(destination));
            }
        }
        Inline::Task(checked) => {
            text.text(if *checked { "☑ " } else { "☐ " });
        }
        Inline::Break => {
            text.text("\n");
        }
        Inline::Image { alt, .. } => {
            text.text(alt);
        }
        Inline::Math { source, .. } => {
            text.italic(source);
        }
    }
}

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static THEMES: LazyLock<ThemeSet> = LazyLock::new(ThemeSet::load_defaults);

fn show_code(ui: &mut Ui<'_>, language: &str, code: &str, dark: bool) {
    let theme_name = if dark {
        "base16-ocean.dark"
    } else {
        "base16-ocean.light"
    };
    let theme = THEMES
        .themes
        .get(theme_name)
        .unwrap_or_else(|| THEMES.themes.values().next().unwrap());
    let syntax = SYNTAXES
        .find_syntax_by_token(language)
        .unwrap_or_else(|| SYNTAXES.find_syntax_plain_text());
    let mut highlighter = HighlightLines::new(syntax, theme);
    let muted = ui.theme().muted;
    ui.column()
        .w_fill()
        .p(10)
        .my(4)
        .gap(1)
        .bg(muted)
        .rounded_md()
        .children(|ui| {
            if !language.is_empty() {
                ui.text(language).text_sm().muted().selectable();
            }
            for line in code.trim_end_matches('\n').lines() {
                let ranges = highlighter.highlight_line(line, &SYNTAXES).ok();
                ui.rich_text::<()>(|text| {
                    if let Some(ranges) = &ranges {
                        for (style, value) in ranges {
                            text.text(*value).mono().text_color(syntect_color(style));
                        }
                    } else {
                        text.text(line).mono();
                    }
                    if line.is_empty() {
                        text.text(" ");
                    }
                })
                .selectable()
                .w_fill();
            }
        });
}

fn syntect_color(style: &syntect::highlighting::Style) -> Color {
    let color = style.foreground;
    Color {
        r: color.r as f32 / 255.0,
        g: color.g as f32 / 255.0,
        b: color.b as f32 / 255.0,
        a: color.a as f32 / 255.0,
    }
}

pub fn parse(source: &str) -> Document {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_MATH);
    options.insert(Options::ENABLE_GFM);
    let events = Parser::new_ext(source, options).collect::<Vec<_>>();
    let mut index = 0;
    Document {
        blocks: parse_blocks(&events, &mut index, None),
    }
}

fn parse_blocks(events: &[Event], index: &mut usize, stop: Option<TagEnd>) -> Vec<Block> {
    let mut blocks = Vec::new();
    while *index < events.len() {
        if stop.is_some() && matches!(&events[*index], Event::End(end) if Some(*end) == stop) {
            *index += 1;
            break;
        }
        match &events[*index] {
            Event::Start(Tag::Paragraph) => {
                *index += 1;
                blocks.push(Block::Paragraph(parse_inlines(
                    events,
                    index,
                    TagEnd::Paragraph,
                )));
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let tag_level = *level;
                let level = heading_level(tag_level);
                *index += 1;
                blocks.push(Block::Heading(
                    level,
                    parse_inlines(events, index, TagEnd::Heading(tag_level)),
                ));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let language = match kind {
                    CodeBlockKind::Fenced(language) => language.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                *index += 1;
                let mut code = String::new();
                while *index < events.len() {
                    match &events[*index] {
                        Event::Text(text) => code.push_str(text),
                        Event::End(TagEnd::CodeBlock) => {
                            *index += 1;
                            break;
                        }
                        _ => {}
                    }
                    *index += 1;
                }
                blocks.push(Block::Code { language, code });
            }
            Event::Start(Tag::BlockQuote(_)) => {
                *index += 1;
                blocks.push(Block::Quote(parse_blocks(
                    events,
                    index,
                    Some(TagEnd::BlockQuote(None)),
                )));
            }
            Event::Start(Tag::List(first)) => {
                let ordered = first.is_some();
                let start = first.unwrap_or(1);
                *index += 1;
                let mut items = Vec::new();
                while *index < events.len() {
                    match &events[*index] {
                        Event::Start(Tag::Item) => {
                            *index += 1;
                            items.push(parse_blocks(events, index, Some(TagEnd::Item)));
                        }
                        Event::End(TagEnd::List(_)) => {
                            *index += 1;
                            break;
                        }
                        _ => *index += 1,
                    }
                }
                blocks.push(Block::List {
                    ordered,
                    start,
                    items,
                });
            }
            Event::Start(Tag::Table(alignments)) => {
                let alignments = alignments.clone();
                *index += 1;
                blocks.push(parse_table(events, index, alignments));
            }
            Event::Start(Tag::HtmlBlock) => {
                *index += 1;
                let mut html = String::new();
                while *index < events.len() {
                    match &events[*index] {
                        Event::Html(text) | Event::Text(text) => html.push_str(text),
                        Event::End(TagEnd::HtmlBlock) => {
                            *index += 1;
                            break;
                        }
                        _ => {}
                    }
                    *index += 1;
                }
                if !html.trim().is_empty() {
                    blocks.push(Block::Paragraph(vec![plain(html.trim())]));
                }
            }
            Event::Rule => {
                blocks.push(Block::Rule);
                *index += 1;
            }
            Event::DisplayMath(source) => {
                blocks.push(Block::Paragraph(vec![Inline::Math {
                    source: source.to_string(),
                    display: true,
                }]));
                *index += 1;
            }
            Event::Text(text) => {
                blocks.push(Block::Paragraph(vec![plain(text.to_string())]));
                *index += 1;
            }
            event if is_inline_event(event) => {
                blocks.push(Block::Paragraph(parse_block_inlines(events, index)));
            }
            Event::Start(_) => {
                *index += 1;
            }
            Event::End(_) => {
                *index += 1;
                if stop.is_some() {
                    break;
                }
            }
            _ => *index += 1,
        }
    }
    blocks
}

fn parse_table(events: &[Event], index: &mut usize, alignments: Vec<Alignment>) -> Block {
    let mut head = Vec::new();
    let mut rows = Vec::new();
    while *index < events.len() {
        match &events[*index] {
            Event::Start(Tag::TableHead) => {
                *index += 1;
                head = parse_table_row(events, index, TagEnd::TableHead);
            }
            Event::Start(Tag::TableRow) => {
                *index += 1;
                rows.push(parse_table_row(events, index, TagEnd::TableRow));
            }
            Event::End(TagEnd::Table) => {
                *index += 1;
                break;
            }
            _ => *index += 1,
        }
    }
    Block::Table {
        alignments,
        head,
        rows,
    }
}

fn parse_table_row(events: &[Event], index: &mut usize, stop: TagEnd) -> Vec<Vec<Inline>> {
    let mut cells = Vec::new();
    while *index < events.len() {
        match &events[*index] {
            Event::Start(Tag::TableCell) => {
                *index += 1;
                cells.push(parse_inlines(events, index, TagEnd::TableCell));
            }
            Event::End(end) if *end == stop => {
                *index += 1;
                break;
            }
            _ => *index += 1,
        }
    }
    cells
}

#[derive(Clone, Copy)]
enum InlineStop {
    Tag(TagEnd),
    Block,
}

fn is_inline_event(event: &Event) -> bool {
    match event {
        Event::Text(_)
        | Event::Code(_)
        | Event::InlineMath(_)
        | Event::DisplayMath(_)
        | Event::TaskListMarker(_)
        | Event::SoftBreak
        | Event::HardBreak
        | Event::Html(_)
        | Event::InlineHtml(_)
        | Event::FootnoteReference(_) => true,
        Event::Start(
            Tag::Emphasis
            | Tag::Strong
            | Tag::Strikethrough
            | Tag::Link { .. }
            | Tag::Image { .. }
            | Tag::Superscript
            | Tag::Subscript,
        ) => true,
        _ => false,
    }
}

fn parse_inlines(events: &[Event], index: &mut usize, stop: TagEnd) -> Vec<Inline> {
    parse_inline_style(
        events,
        index,
        InlineStop::Tag(stop),
        Style::default(),
        None,
    )
}

fn parse_block_inlines(events: &[Event], index: &mut usize) -> Vec<Inline> {
    parse_inline_style(events, index, InlineStop::Block, Style::default(), None)
}

fn parse_inline_style(
    events: &[Event],
    index: &mut usize,
    stop: InlineStop,
    style: Style,
    link: Option<String>,
) -> Vec<Inline> {
    let mut inlines = Vec::new();
    while *index < events.len() {
        match stop {
            InlineStop::Tag(end) if matches!(&events[*index], Event::End(current) if *current == end) => {
                *index += 1;
                break;
            }
            InlineStop::Block if !is_inline_event(&events[*index]) => break,
            _ => {}
        }
        match &events[*index] {
            Event::Text(value) => {
                push_text(&mut inlines, value.to_string(), &style, link.clone());
                *index += 1;
            }
            Event::Code(value) => {
                inlines.push(Inline::Code(value.to_string()));
                *index += 1;
            }
            Event::InlineMath(source) => {
                inlines.push(Inline::Math {
                    source: source.to_string(),
                    display: false,
                });
                *index += 1;
            }
            Event::DisplayMath(source) => {
                inlines.push(Inline::Math {
                    source: source.to_string(),
                    display: true,
                });
                *index += 1;
            }
            Event::TaskListMarker(checked) => {
                inlines.push(Inline::Task(*checked));
                *index += 1;
            }
            Event::SoftBreak | Event::HardBreak => {
                inlines.push(Inline::Break);
                *index += 1;
            }
            Event::Start(Tag::Emphasis) => {
                *index += 1;
                inlines.extend(parse_inline_style(
                    events,
                    index,
                    InlineStop::Tag(TagEnd::Emphasis),
                    Style {
                        italic: true,
                        ..style.clone()
                    },
                    link.clone(),
                ));
            }
            Event::Start(Tag::Strong) => {
                *index += 1;
                inlines.extend(parse_inline_style(
                    events,
                    index,
                    InlineStop::Tag(TagEnd::Strong),
                    Style {
                        bold: true,
                        ..style.clone()
                    },
                    link.clone(),
                ));
            }
            Event::Start(Tag::Strikethrough) => {
                *index += 1;
                inlines.extend(parse_inline_style(
                    events,
                    index,
                    InlineStop::Tag(TagEnd::Strikethrough),
                    Style {
                        strike: true,
                        ..style.clone()
                    },
                    link.clone(),
                ));
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                let destination = dest_url.to_string();
                *index += 1;
                inlines.extend(parse_inline_style(
                    events,
                    index,
                    InlineStop::Tag(TagEnd::Link),
                    style.clone(),
                    Some(destination),
                ));
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                let destination = dest_url.to_string();
                *index += 1;
                let alt = plain_text(&parse_inline_style(
                    events,
                    index,
                    InlineStop::Tag(TagEnd::Image),
                    style.clone(),
                    None,
                ));
                inlines.push(Inline::Image { destination, alt });
            }
            Event::Html(value) | Event::InlineHtml(value) => {
                push_text(&mut inlines, value.to_string(), &style, link.clone());
                *index += 1;
            }
            Event::Start(_) => {
                *index += 1;
            }
            Event::End(_) => {
                *index += 1;
                break;
            }
            _ => *index += 1,
        }
    }
    if let Some(destination) = link {
        vec![Inline::Link {
            content: inlines,
            destination,
        }]
    } else {
        inlines
    }
}

fn push_text(inlines: &mut Vec<Inline>, value: String, style: &Style, _link: Option<String>) {
    inlines.push(Inline::Text {
        text: value,
        bold: style.bold,
        italic: style.italic,
        strike: style.strike,
    });
}

fn plain_text(inlines: &[Inline]) -> String {
    let mut output = String::new();
    for inline in inlines {
        match inline {
            Inline::Text { text, .. } | Inline::Code(text) => output.push_str(text),
            Inline::Link { content, .. } => output.push_str(&plain_text(content)),
            Inline::Image { alt, .. } => output.push_str(alt),
            Inline::Math { source, .. } => output.push_str(source),
            Inline::Break => output.push(' '),
            Inline::Task(_) => {}
        }
    }
    output
}

fn plain(text: impl Into<String>) -> Inline {
    Inline::Text {
        text: text.into(),
        bold: false,
        italic: false,
        strike: false,
    }
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tight_list_items_keep_inline_content_in_one_paragraph() {
        let document = parse("1. **硬件服务层**：说明\n2. `f` 与 `B_ddr`\n\n## 后续\n");
        assert_eq!(document.blocks.len(), 2);
        let Block::List {
            ordered,
            start,
            items,
        } = &document.blocks[0]
        else {
            panic!("expected a list");
        };
        assert!(*ordered);
        assert_eq!(*start, 1);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].len(), 1);
        let Block::Paragraph(first) = &items[0][0] else {
            panic!("expected a paragraph for the first item");
        };
        assert!(matches!(
            &first[0],
            Inline::Text {
                text,
                bold: true,
                ..
            } if text == "硬件服务层"
        ));
        assert!(matches!(&first[1], Inline::Text { text, bold: false, .. } if text.starts_with('：')));
        assert_eq!(items[1].len(), 1);
        let Block::Paragraph(second) = &items[1][0] else {
            panic!("expected a paragraph for the second item");
        };
        assert!(matches!(&second[0], Inline::Code(code) if code == "f"));
        assert!(matches!(document.blocks[1], Block::Heading(2, _)));
    }

    #[test]
    fn ordered_lists_keep_their_start_number() {
        let document = parse("3. 第三项\n4. 第四项\n");
        let Block::List { start, items, .. } = &document.blocks[0] else {
            panic!("expected a list");
        };
        assert_eq!(*start, 3);
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn table_keeps_column_alignments() {
        let document = parse("| 参数 | 数值 |\n|---|---:|\n| f | 2.5 |\n");
        let Block::Table {
            alignments,
            head,
            rows,
        } = &document.blocks[0]
        else {
            panic!("expected a table");
        };
        assert_eq!(alignments, &[Alignment::None, Alignment::Right]);
        assert_eq!(head.len(), 2);
        assert_eq!(rows.len(), 1);
    }
}
