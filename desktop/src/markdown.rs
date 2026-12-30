use std::{
    collections::HashMap,
    path::Path,
    sync::{
        LazyLock,
        atomic::{AtomicU64, Ordering},
        mpsc::Sender,
    },
};

use cpui::{Align, Bitmap, Color, Response, Style as UiStyle, Ui, Waker, Window};
use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd,
};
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
    Quote {
        kind: Option<BlockQuoteKind>,
        children: Vec<Block>,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Block>>,
    },
    DefinitionList {
        items: Vec<DefinitionItem>,
    },
    FootnoteDefinition {
        label: String,
        number: usize,
        children: Vec<Block>,
    },
    Metadata(String),
    Table {
        alignments: Vec<Alignment>,
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Rule,
}

#[derive(Clone)]
struct DefinitionItem {
    term: Vec<Inline>,
    definitions: Vec<Vec<Block>>,
}

#[derive(Clone)]
enum Inline {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        strike: bool,
        superscript: bool,
        subscript: bool,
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
    FootnoteReference {
        label: String,
        number: Option<usize>,
    },
    Break,
}

#[derive(Clone, Default)]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
    superscript: bool,
    subscript: bool,
}

/// Typography and spacing tokens for [`MarkdownView`].
#[derive(Clone, Debug)]
pub struct MarkdownStyle {
    pub page_padding: f32,
    pub line_height_ratio: f32,
    pub heading_sizes: [f32; 6],
    pub paragraph_spacing: f32,
    pub list_marker_width: f32,
    pub quote_padding: f32,
    pub code_padding: f32,
    pub table_cell_padding: f32,
    pub block_spacing: f32,
    pub estimated_block_height: f32,
    pub virtualize_threshold: usize,
}

impl Default for MarkdownStyle {
    fn default() -> Self {
        Self {
            page_padding: 24.0,
            line_height_ratio: 1.62,
            heading_sizes: [32.0, 26.0, 22.0, 19.0, 17.0, 15.0],
            paragraph_spacing: 5.0,
            list_marker_width: 24.0,
            quote_padding: 12.0,
            code_padding: 12.0,
            table_cell_padding: 8.0,
            block_spacing: 6.0,
            estimated_block_height: 64.0,
            virtualize_threshold: 40,
        }
    }
}

/// A position in a rendered Markdown document, used to restore the reading place.
#[derive(Clone, Copy, Debug, Default)]
pub struct MarkdownScroll {
    pub offset: f32,
    pub row: Option<usize>,
    pub row_offset: f32,
}

/// What [`MarkdownView::show`] produced this frame.
pub struct MarkdownOutput {
    pub clicked_link: Option<String>,
    pub area: Response,
    pub virtualized: bool,
    pub rows: usize,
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
        result: Result<mermaid::RenderedDiagram, String>,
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

#[derive(Clone, Hash, PartialEq, Eq)]
struct CodeKey {
    language: String,
    code: String,
    dark: bool,
}

struct HighlightedLine {
    plain: String,
    spans: Vec<(Color, String)>,
}

#[derive(Default)]
pub struct MarkdownView {
    document: Document,
    generation: u64,
    loaded: bool,
    requested_source: Option<String>,
    style: MarkdownStyle,
    code_cache: HashMap<CodeKey, Vec<HighlightedLine>>,
    images: HashMap<String, Resource<Bitmap>>,
    diagrams: HashMap<MermaidKey, Resource<mermaid::RenderedDiagram>>,
    formulas: HashMap<FormulaKey, Resource<latex::RenderedFormula>>,
}

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

impl MarkdownView {
    pub fn with_style(style: MarkdownStyle) -> Self {
        Self {
            style,
            ..Self::default()
        }
    }

    pub fn parse(
        &mut self,
        window: Window,
        source: &str,
        tx: &Sender<PreviewEvent>,
        waker: &Waker,
    ) {
        if self.requested_source.as_deref() == Some(source) {
            return;
        }
        self.requested_source = Some(source.to_string());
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
                    self.code_cache.clear();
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
    ) -> MarkdownOutput {
        let document = std::mem::take(&mut self.document);
        let style = self.style.clone();
        let waker = ui.waker();
        let blocks = &document.blocks;
        let rows = blocks.len();
        let virtualized = rows >= style.virtualize_threshold && rows > 1;
        let mut clicked = None;
        let area = if virtualized {
            let list_style = UiStyle::column().fill().p(style.page_padding);
            let generation = self.generation;
            ui.key(("markdown-list", generation), |ui| {
                ui.list(blocks.len())
                    .estimated_row_height(style.estimated_block_height)
                    .style(list_style)
                    .show(|ui, index| {
                        merge_click(
                            &mut clicked,
                            self.show_block(
                                ui,
                                window,
                                &blocks[index],
                                note_path,
                                dark,
                                max_width,
                                tx,
                                &waker,
                                &style,
                            ),
                        );
                    })
            })
        } else {
            let (_, response) = ui
                .scroll()
                .fill()
                .p(style.page_padding)
                .children_with_response(|ui| {
                    clicked = self.show_blocks(
                        ui,
                        window,
                        blocks,
                        note_path,
                        dark,
                        max_width,
                        tx,
                        &waker,
                        &style,
                    );
                });
            response
        };
        self.document = document;
        MarkdownOutput {
            clicked_link: clicked,
            area,
            virtualized,
            rows,
        }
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
        style: &MarkdownStyle,
    ) -> Option<String> {
        let mut clicked = None;
        for block in blocks {
            merge_click(
                &mut clicked,
                self.show_block(
                    ui, window, block, note_path, dark, max_width, tx, waker, style,
                ),
            );
        }
        clicked
    }

    #[allow(clippy::too_many_arguments)]
    fn show_block(
        &mut self,
        ui: &mut Ui<'_>,
        window: Window,
        block: &Block,
        note_path: Option<&Path>,
        dark: bool,
        max_width: f32,
        tx: &Sender<PreviewEvent>,
        waker: &Waker,
        style: &MarkdownStyle,
    ) -> Option<String> {
        let mut clicked = None;
        ui.key(block as *const Block, |ui| match block {
            Block::Heading(level, inlines) => {
                let size = style.heading_sizes[(*level as usize).saturating_sub(1).min(5)];
                let border = ui.theme().border;
                let top = match level {
                    1 => 12,
                    2 => 10,
                    3 => 8,
                    _ => 6,
                };
                ui.column()
                    .w_fill()
                    .pt(top)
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
                let line_height = body_line_height(ui, style);
                ui.column()
                    .w_fill()
                    .py(style.paragraph_spacing)
                    .line_height(line_height)
                    .children(|ui| {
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
                    self.show_code(ui, language, code, dark, style);
                }
            }
            Block::Metadata(text) => {
                self.show_code(ui, "yaml", text, dark, style);
            }
            Block::Quote { kind, children } => {
                let theme = ui.theme();
                let muted = theme.muted;
                let (label, color) = match kind {
                    Some(BlockQuoteKind::Note) => (Some("注意"), theme.accent),
                    Some(BlockQuoteKind::Tip) => (Some("提示"), theme.success),
                    Some(BlockQuoteKind::Important) => (Some("重要"), theme.accent),
                    Some(BlockQuoteKind::Warning) => (Some("警告"), theme.warning),
                    Some(BlockQuoteKind::Caution) => (Some("小心"), theme.danger),
                    None => (None, theme.accent),
                };
                ui.row()
                    .w_fill()
                    .items_stretch()
                    .my(style.block_spacing)
                    .children(|ui| {
                        ui.column().w(3).h_fill().bg(color).children(|_| {});
                        ui.column()
                            .w_fill()
                            .px(style.quote_padding)
                            .py(8)
                            .bg(muted)
                            .rounded_md()
                            .gap(4)
                            .children(|ui| {
                                if let Some(label) = label {
                                    ui.text(label)
                                        .font_bold()
                                        .text_sm()
                                        .text_color(color)
                                        .selectable();
                                }
                                merge_click(
                                    &mut clicked,
                                    self.show_blocks(
                                        ui,
                                        window,
                                        children,
                                        note_path,
                                        dark,
                                        max_width - style.quote_padding * 2.0 - 3.0,
                                        tx,
                                        waker,
                                        style,
                                    ),
                                );
                            });
                    });
            }
            Block::List { ordered, start, items } => {
                ui.column()
                    .w_fill()
                    .gap(2)
                    .my(style.block_spacing)
                    .children(|ui| {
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
                                ui.column()
                                    .w(style.list_marker_width)
                                    .children(|ui| {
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
                                            max_width - style.list_marker_width - 8.0,
                                            tx,
                                            waker,
                                            style,
                                        ),
                                    );
                                });
                            });
                        }
                    });
            }
            Block::DefinitionList { items } => {
                ui.column()
                    .w_fill()
                    .gap(4)
                    .my(style.block_spacing)
                    .children(|ui| {
                        for item in items {
                            let line_height = body_line_height(ui, style);
                            ui.column()
                                .w_fill()
                                .line_height(line_height)
                                .children(|ui| {
                                    merge_click(
                                        &mut clicked,
                                        self.show_inlines(
                                            ui,
                                            window,
                                            &item.term,
                                            note_path,
                                            dark,
                                            max_width,
                                            tx,
                                            waker,
                                            None,
                                        ),
                                    );
                                });
                            for definition in &item.definitions {
                                ui.row().w_fill().items_start().gap(8).children(|ui| {
                                    ui.column().w(style.list_marker_width).children(|ui| {
                                        ui.text("•").muted().selectable();
                                    });
                                    ui.column().w_fill().children(|ui| {
                                        merge_click(
                                            &mut clicked,
                                            self.show_blocks(
                                                ui,
                                                window,
                                                definition,
                                                note_path,
                                                dark,
                                                max_width - style.list_marker_width - 8.0,
                                                tx,
                                                waker,
                                                style,
                                            ),
                                        );
                                    });
                                });
                            }
                        }
                    });
            }
            Block::FootnoteDefinition {
                label,
                number,
                children,
            } => {
                let marker = if *number > 0 {
                    format!("[{number}]")
                } else {
                    format!("[^{label}]")
                };
                ui.row()
                    .w_fill()
                    .items_start()
                    .gap(8)
                    .my(style.block_spacing)
                    .children(|ui| {
                        ui.column().w(30).children(|ui| {
                            ui.text(marker).muted().text_sm().selectable();
                        });
                        ui.column().w_fill().children(|ui| {
                            merge_click(
                                &mut clicked,
                                self.show_blocks(
                                    ui,
                                    window,
                                    children,
                                    note_path,
                                    dark,
                                    max_width - 38.0,
                                    tx,
                                    waker,
                                    style,
                                ),
                            );
                        });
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
                let line_height = body_line_height(ui, style);
                ui.grid_cols(columns as u32)
                    .w_fill()
                    .items_stretch()
                    .my(style.block_spacing)
                    .children(|ui| {
                        for (row_index, row) in
                            std::iter::once(head).chain(rows.iter()).enumerate()
                        {
                            let is_head = row_index == 0;
                            for index in 0..columns {
                                let cell = row.get(index).cloned().unwrap_or_default();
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
                                    .p(style.table_cell_padding)
                                    .line_height(line_height)
                                    .border(1, border)
                                    .when(is_head, |cell| cell.bg(muted))
                                    .children(|ui| {
                                        ui.column()
                                            .w_fill()
                                            .when(is_head, |cell| cell.font_bold())
                                            .children(|ui| {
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
                                    });
                            }
                        }
                    });
            }
            Block::Rule => {
                let border = ui.theme().border;
                ui.column()
                    .w_fill()
                    .h(1)
                    .my(style.block_spacing * 2.0)
                    .bg(border)
                    .children(|_| {});
            }
        });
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
            Some(Resource::Ready(diagram)) => show_bitmap_at(
                ui,
                &diagram.image,
                diagram.width,
                diagram.height,
                "Mermaid 图表",
                max_width,
            ),
            Some(Resource::Failed(error)) => {
                ui.alert(format!("Mermaid 渲染失败：{error}")).danger();
                let style = self.style.clone();
                self.show_code(ui, "mermaid", source, dark, &style);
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

    fn show_code(
        &mut self,
        ui: &mut Ui<'_>,
        language: &str,
        code: &str,
        dark: bool,
        style: &MarkdownStyle,
    ) {
        let key = CodeKey {
            language: language.to_string(),
            code: code.to_string(),
            dark,
        };
        if !self.code_cache.contains_key(&key) {
            let lines = highlight_code(language, code, dark);
            self.code_cache.insert(key.clone(), lines);
        }
        let lines = &self.code_cache[&key];
        show_code(ui, language, lines, style);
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
    show_bitmap_at(
        ui,
        bitmap,
        pixel_width.max(1) as f32,
        pixel_height.max(1) as f32,
        alt,
        max_width,
    );
}

fn show_bitmap_at(
    ui: &mut Ui<'_>,
    bitmap: &Bitmap,
    source_width: f32,
    source_height: f32,
    alt: &str,
    max_width: f32,
) {
    let width = source_width.min(max_width.max(80.0));
    let height = width * source_height / source_width.max(1.0);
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


fn body_line_height(ui: &Ui<'_>, style: &MarkdownStyle) -> f32 {
    let theme = ui.theme();
    theme.font_size * style.line_height_ratio / theme.text_scale.max(0.01)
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
            superscript,
            subscript,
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
                run = run.line_through();
            }
            if *superscript || *subscript {
                run = run.muted();
            }
            let _ = run;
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
        Inline::FootnoteReference { label, number } => {
            let marker = number
                .map(|number| format!("[{number}]"))
                .unwrap_or_else(|| format!("[^{label}]"));
            text.text(marker).underline();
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

fn show_code(ui: &mut Ui<'_>, language: &str, lines: &[HighlightedLine], style: &MarkdownStyle) {
    let border = ui.theme().border;
    let muted = ui.theme().muted;
    ui.column()
        .w_fill()
        .p(style.code_padding)
        .my(style.block_spacing)
        .gap(1)
        .bg(muted)
        .border(1, border)
        .rounded_md()
        .children(|ui| {
            if !language.is_empty() {
                ui.row()
                    .w_fill()
                    .pb(4)
                    .children(|ui| {
                        ui.text(language)
                            .text_sm()
                            .muted()
                            .font_bold()
                            .selectable();
                    });
            }
            for line in lines {
                ui.rich_text::<()>(|text| {
                    if line.spans.is_empty() {
                        text.text(if line.plain.is_empty() {
                            " "
                        } else {
                            &line.plain
                        })
                        .mono();
                    } else {
                        for (color, value) in &line.spans {
                            text.text(value).mono().text_color(*color);
                        }
                    }
                })
                .selectable()
                .w_fill();
            }
        });
}

fn highlight_code(language: &str, code: &str, dark: bool) -> Vec<HighlightedLine> {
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
    code.trim_end_matches('\n')
        .lines()
        .map(|line| {
            let spans = highlighter
                .highlight_line(line, &SYNTAXES)
                .ok()
                .map(|ranges| {
                    ranges
                        .into_iter()
                        .map(|(style, value)| (syntect_color(&style), value.to_string()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            HighlightedLine {
                plain: line.to_string(),
                spans,
            }
        })
        .collect()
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
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_DEFINITION_LIST);
    options.insert(Options::ENABLE_SUPERSCRIPT);
    options.insert(Options::ENABLE_SUBSCRIPT);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);
    options.insert(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);
    let events = Parser::new_ext(source, options).collect::<Vec<_>>();
    let mut footnote_numbers = HashMap::new();
    for event in &events {
        if let Event::Start(Tag::FootnoteDefinition(label)) = event {
            let next = footnote_numbers.len() + 1;
            footnote_numbers.entry(label.to_string()).or_insert(next);
        }
    }
    let ctx = ParseContext {
        footnote_numbers: &footnote_numbers,
    };
    let mut index = 0;
    let blocks = parse_blocks(&events, &mut index, None, &ctx);
    Document { blocks }
}

struct ParseContext<'a> {
    footnote_numbers: &'a HashMap<String, usize>,
}

impl ParseContext<'_> {
    fn footnote(&self, label: &str) -> Option<usize> {
        self.footnote_numbers.get(label).copied()
    }
}

fn parse_blocks(
    events: &[Event],
    index: &mut usize,
    stop: Option<TagEnd>,
    ctx: &ParseContext<'_>,
) -> Vec<Block> {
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
                    ctx,
                )));
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let tag_level = *level;
                let level = heading_level(tag_level);
                *index += 1;
                blocks.push(Block::Heading(
                    level,
                    parse_inlines(events, index, TagEnd::Heading(tag_level), ctx),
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
            Event::Start(Tag::BlockQuote(kind)) => {
                let kind = *kind;
                *index += 1;
                let children = parse_blocks(
                    events,
                    index,
                    Some(TagEnd::BlockQuote(kind)),
                    ctx,
                );
                blocks.push(Block::Quote { kind, children });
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
                            items.push(parse_blocks(events, index, Some(TagEnd::Item), ctx));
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
            Event::Start(Tag::DefinitionList) => {
                *index += 1;
                blocks.push(parse_definition_list(events, index, ctx));
            }
            Event::Start(Tag::FootnoteDefinition(label)) => {
                let label = label.to_string();
                let number = ctx.footnote(&label).unwrap_or(0);
                *index += 1;
                let children =
                    parse_blocks(events, index, Some(TagEnd::FootnoteDefinition), ctx);
                blocks.push(Block::FootnoteDefinition {
                    label,
                    number,
                    children,
                });
            }
            Event::Start(Tag::MetadataBlock(_)) => {
                *index += 1;
                let mut metadata = String::new();
                while *index < events.len() {
                    match &events[*index] {
                        Event::Text(text) => metadata.push_str(text),
                        Event::End(TagEnd::MetadataBlock(_)) => {
                            *index += 1;
                            break;
                        }
                        _ => {}
                    }
                    *index += 1;
                }
                if !metadata.trim().is_empty() {
                    blocks.push(Block::Metadata(metadata));
                }
            }
            Event::Start(Tag::Table(alignments)) => {
                let alignments = alignments.clone();
                *index += 1;
                blocks.push(parse_table(events, index, alignments, ctx));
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
                blocks.push(Block::Paragraph(parse_block_inlines(events, index, ctx)));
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

fn parse_definition_list(
    events: &[Event],
    index: &mut usize,
    ctx: &ParseContext<'_>,
) -> Block {
    let mut items: Vec<DefinitionItem> = Vec::new();
    while *index < events.len() {
        match &events[*index] {
            Event::Start(Tag::DefinitionListTitle) => {
                *index += 1;
                let term = parse_inlines(events, index, TagEnd::DefinitionListTitle, ctx);
                items.push(DefinitionItem {
                    term,
                    definitions: Vec::new(),
                });
            }
            Event::Start(Tag::DefinitionListDefinition) => {
                *index += 1;
                let definition =
                    parse_blocks(events, index, Some(TagEnd::DefinitionListDefinition), ctx);
                match items.last_mut() {
                    Some(item) => item.definitions.push(definition),
                    None => items.push(DefinitionItem {
                        term: Vec::new(),
                        definitions: vec![definition],
                    }),
                }
            }
            Event::End(TagEnd::DefinitionList) => {
                *index += 1;
                break;
            }
            _ => *index += 1,
        }
    }
    Block::DefinitionList { items }
}

fn parse_table(
    events: &[Event],
    index: &mut usize,
    alignments: Vec<Alignment>,
    ctx: &ParseContext<'_>,
) -> Block {
    let mut head = Vec::new();
    let mut rows = Vec::new();
    while *index < events.len() {
        match &events[*index] {
            Event::Start(Tag::TableHead) => {
                *index += 1;
                head = parse_table_row(events, index, TagEnd::TableHead, ctx);
            }
            Event::Start(Tag::TableRow) => {
                *index += 1;
                rows.push(parse_table_row(events, index, TagEnd::TableRow, ctx));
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

fn parse_table_row(
    events: &[Event],
    index: &mut usize,
    stop: TagEnd,
    ctx: &ParseContext<'_>,
) -> Vec<Vec<Inline>> {
    let mut cells = Vec::new();
    while *index < events.len() {
        match &events[*index] {
            Event::Start(Tag::TableCell) => {
                *index += 1;
                cells.push(parse_inlines(events, index, TagEnd::TableCell, ctx));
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

fn parse_inlines(
    events: &[Event],
    index: &mut usize,
    stop: TagEnd,
    ctx: &ParseContext<'_>,
) -> Vec<Inline> {
    parse_inline_style(
        events,
        index,
        InlineStop::Tag(stop),
        Style::default(),
        None,
        ctx,
    )
}

fn parse_block_inlines(
    events: &[Event],
    index: &mut usize,
    ctx: &ParseContext<'_>,
) -> Vec<Inline> {
    parse_inline_style(
        events,
        index,
        InlineStop::Block,
        Style::default(),
        None,
        ctx,
    )
}

fn parse_inline_style(
    events: &[Event],
    index: &mut usize,
    stop: InlineStop,
    style: Style,
    link: Option<String>,
    ctx: &ParseContext<'_>,
) -> Vec<Inline> {
    let mut inlines = Vec::new();
    while *index < events.len() {
        match stop {
            InlineStop::Tag(end)
                if matches!(&events[*index], Event::End(current) if *current == end) =>
            {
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
            Event::FootnoteReference(label) => {
                let label = label.to_string();
                let number = ctx.footnote(&label);
                inlines.push(Inline::FootnoteReference { label, number });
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
                    ctx,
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
                    ctx,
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
                    ctx,
                ));
            }
            Event::Start(Tag::Superscript) => {
                *index += 1;
                inlines.extend(parse_inline_style(
                    events,
                    index,
                    InlineStop::Tag(TagEnd::Superscript),
                    Style {
                        superscript: true,
                        ..style.clone()
                    },
                    link.clone(),
                    ctx,
                ));
            }
            Event::Start(Tag::Subscript) => {
                *index += 1;
                inlines.extend(parse_inline_style(
                    events,
                    index,
                    InlineStop::Tag(TagEnd::Subscript),
                    Style {
                        subscript: true,
                        ..style.clone()
                    },
                    link.clone(),
                    ctx,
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
                    ctx,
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
                    ctx,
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
        superscript: style.superscript,
        subscript: style.subscript,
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
            Inline::FootnoteReference { label, .. } => {
                output.push('[');
                output.push_str(label);
                output.push(']');
            }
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
        superscript: false,
        subscript: false,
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

    #[test]
    fn footnotes_are_numbered_and_rendered_as_blocks() {
        let document = parse("正文[^note]。\n\n[^note]: 脚注内容\n");
        assert_eq!(document.blocks.len(), 2);
        let Block::Paragraph(inlines) = &document.blocks[0] else {
            panic!("expected paragraph");
        };
        assert!(inlines.iter().any(|inline| matches!(
            inline,
            Inline::FootnoteReference { number: Some(1), .. }
        )));
        assert!(matches!(
            &document.blocks[1],
            Block::FootnoteDefinition { number: 1, children, .. } if !children.is_empty()
        ));
    }

    #[test]
    fn definition_lists_are_parsed() {
        let document = parse("术语\n: 定义\n");
        let Block::DefinitionList { items } = &document.blocks[0] else {
            panic!("expected definition list");
        };
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].definitions.len(), 1);
    }

    #[test]
    fn superscript_and_subscript_keep_style_flags() {
        let document = parse("x ^2^ H ~2~ O\n");
        let Block::Paragraph(inlines) = &document.blocks[0] else {
            panic!("expected paragraph");
        };
        assert!(inlines.iter().any(|inline| matches!(
            inline,
            Inline::Text { text, superscript: true, .. } if text == "2"
        )));
        assert!(inlines.iter().any(|inline| matches!(
            inline,
            Inline::Text { text, subscript: true, .. } if text == "2"
        )));
    }

    #[test]
    fn gfm_blockquote_keeps_alert_kind() {
        let document = parse("> [!WARNING]\n> 注意安全\n");
        assert!(matches!(
            &document.blocks[0],
            Block::Quote { kind: Some(BlockQuoteKind::Warning), .. }
        ));
    }

    #[test]
    fn yaml_front_matter_is_parsed_as_metadata() {
        let document = parse("---\ntitle: Demo\n---\n# Heading\n");
        assert!(matches!(&document.blocks[0], Block::Metadata(text) if text.contains("title")));
        assert!(matches!(&document.blocks[1], Block::Heading(1, _)));
    }
}
