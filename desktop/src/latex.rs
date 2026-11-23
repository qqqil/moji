use std::{
    collections::HashMap,
    fs,
    hash::{Hash, Hasher},
    sync::{Arc, Mutex},
};

use gpui_kit::component::text::{
    InlineElement, InlineRenderContext, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
    TextViewState, markdown_ast,
};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;

use crate::mermaid::{javascript_string, run_chrome_dump};

const MATHJAX_JS: &[u8] = include_bytes!("../assets/tex-svg.js");

#[derive(Clone)]
struct RenderedFormula {
    image: Arc<Image>,
    width: f32,
    height: f32,
    baseline: f32,
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct FormulaKey {
    source: String,
    inline: bool,
    font_size: u32,
    foreground: String,
    opacity: u32,
}

#[derive(Clone)]
enum FormulaState {
    Pending,
    Ready(RenderedFormula),
    Failed,
}

#[derive(Default)]
struct FormulaCache {
    entries: HashMap<FormulaKey, FormulaState>,
}

#[derive(Clone)]
pub struct LatexPlugin {
    cache: Arc<Mutex<FormulaCache>>,
    view: WeakEntity<TextViewState>,
    inline: bool,
}

impl LatexPlugin {
    pub fn block(view: &Entity<TextViewState>) -> Self {
        Self {
            cache: Arc::default(),
            view: view.downgrade(),
            inline: false,
        }
    }

    pub fn inline(view: &Entity<TextViewState>) -> Self {
        Self {
            cache: Arc::default(),
            view: view.downgrade(),
            inline: true,
        }
    }

    fn render_image(
        &self,
        node: &MarkdownNode,
        font_size: f32,
        cx: &mut App,
    ) -> Option<RenderedFormula> {
        let (foreground, opacity) = svg_color(cx.theme().foreground);
        let key = FormulaKey {
            source: node.as_text().to_string(),
            inline: self.inline,
            font_size: font_size.to_bits(),
            foreground,
            opacity: opacity.to_bits(),
        };
        let state = self.cache.lock().unwrap().entries.get(&key).cloned();
        match state {
            Some(FormulaState::Ready(image)) => Some(image),
            Some(FormulaState::Failed) => None,
            Some(FormulaState::Pending) => None,
            None => {
                let mut cache = self.cache.lock().unwrap();
                if cache.entries.len() >= 128
                    && let Some(oldest) = cache.entries.keys().next().cloned()
                {
                    cache.entries.remove(&oldest);
                }
                cache.entries.insert(key.clone(), FormulaState::Pending);
                drop(cache);
                let cache = Arc::downgrade(&self.cache);
                let view = self.view.clone();
                cx.defer(move |cx| {
                    if view.upgrade().is_none() {
                        return;
                    }
                    let source = key.source.clone();
                    let inline = key.inline;
                    let font_size = f32::from_bits(key.font_size);
                    let foreground = key.foreground.clone();
                    let opacity = f32::from_bits(key.opacity);
                    let task = cx.background_executor().spawn(async move {
                        render_formula(&source, inline, font_size, &foreground, opacity)
                    });
                    cx.spawn(async move |cx| {
                        let result = task.await;
                        let Some(cache) = cache.upgrade() else {
                            return;
                        };
                        let mut cache = cache.lock().unwrap();
                        if !cache.entries.contains_key(&key) {
                            return;
                        }
                        cache.entries.insert(
                            key,
                            match result {
                                Ok(image) => FormulaState::Ready(image),
                                Err(error) => {
                                    eprintln!("LaTeX 渲染失败：{error}");
                                    FormulaState::Failed
                                }
                            },
                        );
                        drop(cache);
                        let _ = view.update(cx, |view, cx| view.invalidate_inline_layout(cx));
                    })
                    .detach();
                });
                None
            }
        }
    }
}

impl MarkdownPlugin for LatexPlugin {
    fn is_block(&self) -> bool {
        !self.inline
    }

    fn name(&self) -> &str {
        if self.inline { "inline-latex" } else { "latex" }
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        if self.inline {
            let markdown_ast::Node::InlineMath(math) = node else {
                return None;
            };
            return Some(math_node(
                self.name(),
                &math.value,
                cx.node_source(node)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("${}$", math.value)),
            ));
        }

        if let markdown_ast::Node::Math(math) = node {
            return Some(math_node(
                self.name(),
                &math.value,
                cx.node_source(node)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("$$\n{}\n$$", math.value)),
            ));
        }
        let markdown_ast::Node::Paragraph(_) = node else {
            return None;
        };
        let source = cx.node_source(node)?;
        let body = source.trim().strip_prefix("$$")?.strip_suffix("$$")?.trim();
        if body.is_empty() {
            return None;
        }
        Some(math_node(self.name(), body, source.to_string()))
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let font_size = f32::from(window.text_style().font_size.to_pixels(window.rem_size()));
        match self.render_image(node, font_size, cx) {
            Some(image) => div()
                .w_full()
                .flex()
                .justify_center()
                .py_1()
                .child(
                    img(image.image)
                        .object_fit(ObjectFit::Contain)
                        .w(px(image.width))
                        .h(px(image.height)),
                )
                .into_any_element(),
            None => v_flex()
                .gap_2()
                .child(node.as_text().to_string())
                .into_any_element(),
        }
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        _window: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let font_size = f32::from(context.font_size());
        let image = self.render_image(node, font_size, cx)?;
        let source = node.as_text().to_string();
        let foreground = cx.theme().foreground;
        let fallback = move || render_formula_text(&source, foreground);
        Some(
            InlineElement::new(
                img(image.image)
                    .object_fit(ObjectFit::Contain)
                    .w(px(image.width))
                    .h(px(image.height))
                    .with_loading(fallback.clone())
                    .with_fallback(fallback),
            )
            .with_baseline(px(image.baseline)),
        )
    }
}

fn math_node(name: &str, source: &str, markdown: String) -> MarkdownNode {
    MarkdownNode::new(name.to_string(), ())
        .text(source.to_string())
        .markdown(markdown)
        .accessibility_label(format!("LaTeX 公式：{source}"))
}

fn render_formula_text(source: &str, color: Hsla) -> AnyElement {
    div()
        .text_color(color)
        .italic()
        .child(source.to_string())
        .into_any_element()
}

fn render_formula(
    source: &str,
    inline: bool,
    font_size: f32,
    foreground: &str,
    opacity: f32,
) -> Result<RenderedFormula, String> {
    let job_dir = std::env::temp_dir().join(format!("moji-latex-{}", std::process::id()));
    fs::create_dir_all(&job_dir).map_err(|error| error.to_string())?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    inline.hash(&mut hasher);
    font_size.to_bits().hash(&mut hasher);
    foreground.hash(&mut hasher);
    opacity.to_bits().hash(&mut hasher);
    let id = format!("{:016x}", hasher.finish());
    let script_path = job_dir.join(format!("{id}.js"));
    let html_path = job_dir.join(format!("{id}.html"));
    let dump_path = job_dir.join(format!("{id}-dump.html"));
    let profile_path =
        std::env::temp_dir().join(format!("moji-latex-profile-{}-{id}", std::process::id()));

    fs::write(&script_path, MATHJAX_JS).map_err(|error| error.to_string())?;
    fs::write(
        &html_path,
        formula_html(source, inline, &format!("{id}.js")),
    )
    .map_err(|error| error.to_string())?;
    let dump = run_chrome_dump(&html_path, &dump_path, &profile_path)?;
    let mut svg = extract_formula_svg(&dump)?;
    let width_ex = svg_dimension(&svg, "width")?;
    let height_ex = svg_dimension(&svg, "height")?;
    let font_size = if inline {
        font_size.max(10.0)
    } else {
        (font_size * 1.18).max(12.0)
    };
    let ex = font_size * 0.5;
    let width = (width_ex * ex).ceil().max(1.0);
    let height = (height_ex * ex).ceil().max(1.0);
    let baseline = svg_baseline(&svg, height).unwrap_or(height);

    svg = replace_svg_attr(&svg, "width", &format!("{width:.1}"));
    svg = replace_svg_attr(&svg, "height", &format!("{height:.1}"));
    svg = remove_svg_attr(&svg, "style");
    svg = rewrite_rects_as_paths(&svg);
    svg = svg.replace("currentColor", foreground);
    if opacity < 0.999 {
        svg = svg.replacen("<g ", &format!("<g opacity=\"{opacity:.3}\" "), 1);
    }

    let _ = fs::remove_file(script_path);
    let _ = fs::remove_file(html_path);
    let _ = fs::remove_file(dump_path);
    let _ = fs::remove_dir_all(profile_path);
    Ok(RenderedFormula {
        image: Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes())),
        width,
        height,
        baseline,
    })
}

fn formula_html(source: &str, inline: bool, script_name: &str) -> String {
    let source = javascript_string(source);
    let display = if inline { "false" } else { "true" };
    format!(
        r#"<!doctype html>
<html>
<head><meta charset="utf-8"><script src="{script_name}"></script></head>
<body><div id="formula"></div><pre id="error"></pre>
<script>
MathJax.tex2svgPromise({source}, {{ display: {display} }}).then(node => {{
  document.getElementById('formula').appendChild(node);
  document.body.setAttribute('data-math-status', 'done');
}}).catch(error => {{
  document.getElementById('error').textContent = String(error);
  document.body.setAttribute('data-math-status', 'error');
}});
</script></body></html>"#
    )
}

fn extract_formula_svg(dump: &str) -> Result<String, String> {
    if !dump.contains("data-math-status=\"done\"") || dump.contains("<g data-mml-node=\"merror\"") {
        return Err("LaTeX 语法或 MathJax 渲染错误".to_string());
    }
    let start = dump.find("<svg").ok_or("公式结果中没有 SVG")?;
    let end = dump.rfind("</svg>").ok_or("公式 SVG 不完整")? + "</svg>".len();
    Ok(dump[start..end].to_string())
}

fn svg_attr<'a>(svg: &'a str, name: &str) -> Option<&'a str> {
    let pattern = format!("{name}=\"");
    let start = svg.find(&pattern)? + pattern.len();
    let end = svg[start..].find('"')?;
    Some(&svg[start..start + end])
}

fn svg_dimension(svg: &str, name: &str) -> Result<f32, String> {
    svg_attr(svg, name)
        .and_then(|value| value.strip_suffix("ex"))
        .and_then(|value| value.parse::<f32>().ok())
        .ok_or_else(|| format!("SVG {name} 无效"))
}

fn svg_view_box(svg: &str) -> Option<(f32, f32, f32, f32)> {
    let values = svg_attr(svg, "viewBox")?
        .split(|ch: char| ch == ',' || ch.is_ascii_whitespace())
        .filter(|part| !part.is_empty())
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let [x, y, width, height] = values.as_slice() else {
        return None;
    };
    Some((*x, *y, *width, *height))
}

fn svg_baseline(svg: &str, pixel_height: f32) -> Option<f32> {
    let (_, y, _, height) = svg_view_box(svg)?;
    if !y.is_finite() || !height.is_finite() || height <= 0.0 {
        return None;
    }
    Some((-y / height * pixel_height).clamp(0.0, pixel_height))
}

fn replace_svg_attr(svg: &str, name: &str, value: &str) -> String {
    let pattern = format!("{name}=\"");
    let Some(start) = svg.find(&pattern).map(|start| start + pattern.len()) else {
        return svg.to_string();
    };
    let Some(end) = svg[start..].find('"') else {
        return svg.to_string();
    };
    let mut output = String::with_capacity(svg.len() + value.len());
    output.push_str(&svg[..start]);
    output.push_str(value);
    output.push_str(&svg[start + end..]);
    output
}

fn remove_svg_attr(svg: &str, name: &str) -> String {
    let pattern = format!(" {name}=\"");
    let Some(start) = svg.find(&pattern) else {
        return svg.to_string();
    };
    let Some(end) = svg[start + pattern.len()..].find('"') else {
        return svg.to_string();
    };
    let mut output = String::with_capacity(svg.len());
    output.push_str(&svg[..start]);
    output.push_str(&svg[start + pattern.len() + end + 1..]);
    output
}

fn rewrite_rects_as_paths(svg: &str) -> String {
    let mut output = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(start) = rest.find("<rect") {
        output.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            output.push_str(&rest[start..]);
            return output;
        };
        let tag = &rest[start..start + end + 1];
        output.push_str(&rect_path(tag).unwrap_or_else(|| tag.to_string()));
        let mut consumed = start + end + 1;
        if rest[consumed..].starts_with("</rect>") {
            consumed += "</rect>".len();
        }
        rest = &rest[consumed..];
    }
    output.push_str(rest);
    output
}

fn rect_path(attrs: &str) -> Option<String> {
    let width = svg_attr(attrs, "width")?.parse::<f32>().ok()?;
    let height = svg_attr(attrs, "height")?.parse::<f32>().ok()?;
    let x = svg_attr(attrs, "x")
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(0.0);
    let y = svg_attr(attrs, "y")
        .and_then(|value| value.parse::<f32>().ok())
        .unwrap_or(0.0);
    let right = x + width;
    let bottom = y + height;
    Some(format!(
        "<path d=\"M {x:.3} {y:.3} L {right:.3} {y:.3} L {right:.3} {bottom:.3} L {x:.3} {bottom:.3} Z\"></path>"
    ))
}

fn svg_color(color: Hsla) -> (String, f32) {
    let rgba: Rgba = color.into();
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    (
        format!(
            "#{:02x}{:02x}{:02x}",
            channel(rgba.r),
            channel(rgba.g),
            channel(rgba.b)
        ),
        rgba.a.clamp(0.0, 1.0),
    )
}
