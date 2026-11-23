use std::{
    collections::HashMap,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
};

use gpui_kit::component::text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin};
use gpui_kit::component::{ActiveTheme as _, text::markdown_ast, v_flex};
use gpui_kit::*;

const MERMAID_JS: &[u8] = include_bytes!("../assets/mermaid.min.js");
const MAX_IMAGE_DIMENSION: f64 = 4096.0;

#[derive(Clone, Hash, PartialEq, Eq)]
struct DiagramKey {
    source: String,
    dark: bool,
}

#[derive(Clone)]
enum DiagramState {
    Pending,
    Ready(PathBuf),
    Failed(String),
}

#[derive(Default)]
struct DiagramCache {
    entries: HashMap<DiagramKey, DiagramState>,
}

#[derive(Clone)]
pub struct MermaidPlugin {
    cache: Arc<Mutex<DiagramCache>>,
    view: WeakEntity<gpui_kit::component::text::TextViewState>,
}

impl MermaidPlugin {
    pub fn new(view: &Entity<gpui_kit::component::text::TextViewState>) -> Self {
        Self {
            cache: Arc::default(),
            view: view.downgrade(),
        }
    }
}

impl MarkdownPlugin for MermaidPlugin {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        "mermaid"
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Code(code) = node else {
            return None;
        };
        if !code
            .lang
            .as_deref()
            .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"))
        {
            return None;
        }
        Some(
            MarkdownNode::new("mermaid", ())
                .text(code.value.clone())
                .markdown(
                    cx.node_source(node)
                        .map(str::to_string)
                        .unwrap_or_else(|| code.value.clone()),
                )
                .accessibility_label("Mermaid 图表"),
        )
    }

    fn render(&self, node: &MarkdownNode, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let source = node.as_text().to_string();
        let key = DiagramKey {
            source,
            dark: cx.theme().is_dark(),
        };
        let state = self.cache.lock().unwrap().entries.get(&key).cloned();

        match state {
            Some(DiagramState::Ready(path)) => img(path)
                .object_fit(ObjectFit::Contain)
                .max_w(relative(1.))
                .into_any_element(),
            Some(DiagramState::Failed(error)) => v_flex()
                .gap_2()
                .child(
                    div()
                        .text_color(cx.theme().danger)
                        .child(format!("Mermaid 渲染失败：{error}")),
                )
                .child(node.as_text().to_string())
                .into_any_element(),
            Some(DiagramState::Pending) => render_pending(cx),
            None => {
                let mut cache = self.cache.lock().unwrap();
                if cache.entries.len() >= 64
                    && let Some(oldest) = cache.entries.keys().next().cloned()
                {
                    cache.entries.remove(&oldest);
                }
                cache.entries.insert(key.clone(), DiagramState::Pending);
                drop(cache);
                let cache = Arc::downgrade(&self.cache);
                let view = self.view.clone();
                cx.defer(move |cx| {
                    if view.upgrade().is_none() {
                        return;
                    }
                    let source = key.source.clone();
                    let dark = key.dark;
                    let task = cx.background_executor().spawn(async move {
                        render_diagram(&source, dark).map_err(|error| error.to_string())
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
                                Ok(path) => DiagramState::Ready(path),
                                Err(error) => DiagramState::Failed(error),
                            },
                        );
                        drop(cache);
                        let _ = view.update(cx, |view, cx| view.invalidate_inline_layout(cx));
                    })
                    .detach();
                });
                render_pending(cx)
            }
        }
    }
}

fn render_pending(cx: &App) -> AnyElement {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child("正在渲染 Mermaid 图表…")
        .into_any_element()
}

fn render_diagram(source: &str, dark: bool) -> Result<PathBuf, String> {
    let job_dir = std::env::temp_dir().join(format!("moji-mermaid-{}", std::process::id()));
    fs::create_dir_all(&job_dir).map_err(|error| error.to_string())?;

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    dark.hash(&mut hasher);
    let id = format!("{:016x}", hasher.finish());
    let script_path = job_dir.join(format!("{id}.js"));
    let html_path = job_dir.join(format!("{id}.html"));
    let dump_path = job_dir.join(format!("{id}-dump.html"));
    let svg_path = job_dir.join(format!("{id}.svg"));
    let png_path = job_dir.join(format!("{id}.png"));
    let profile_path =
        std::env::temp_dir().join(format!("moji-mermaid-profile-{}-{id}", std::process::id()));

    fs::write(&script_path, MERMAID_JS).map_err(|error| error.to_string())?;
    fs::write(&html_path, render_html(source, dark, &format!("{id}.js")))
        .map_err(|error| error.to_string())?;

    let dump = run_chrome_dump(&html_path, &dump_path, &profile_path)?;
    let svg = extract_svg(&dump)?;
    let (width, height) = svg_dimensions(&svg)?;
    let scale = (MAX_IMAGE_DIMENSION / width)
        .min(MAX_IMAGE_DIMENSION / height)
        .min(1.0);
    let display_width = (width * scale).ceil().max(1.0);
    let display_height = (height * scale).ceil().max(1.0);
    let svg = svg.replacen(
        "width=\"100%\"",
        &format!("width=\"{display_width}\" height=\"{display_height}\""),
        1,
    );
    fs::write(&svg_path, svg).map_err(|error| error.to_string())?;

    run_chrome_screenshot(
        &svg_path,
        &png_path,
        &profile_path,
        display_width as u32,
        display_height as u32,
    )?;

    let _ = fs::remove_file(script_path);
    let _ = fs::remove_file(html_path);
    let _ = fs::remove_file(dump_path);
    let _ = fs::remove_file(svg_path);
    let _ = fs::remove_dir_all(profile_path);
    Ok(png_path)
}

fn render_html(source: &str, dark: bool, script_name: &str) -> String {
    let source = javascript_string(source);
    let theme = if dark { "dark" } else { "default" };
    format!(
        r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<script src="{script_name}"></script>
</head>
<body>
<div id="diagram"></div>
<pre id="error"></pre>
<script>
mermaid.initialize({{ startOnLoad: false, securityLevel: 'strict', theme: '{theme}' }});
mermaid.render('mermaid-diagram', {source}).then(({{ svg }}) => {{
  document.getElementById('diagram').innerHTML = svg;
  document.body.setAttribute('data-mermaid-status', 'done');
}}).catch(error => {{
  document.getElementById('error').textContent = String(error);
  document.body.setAttribute('data-mermaid-status', 'error');
}});
</script>
</body>
</html>"#
    )
}

pub(crate) fn javascript_string(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\u{08}' => output.push_str("\\b"),
            '\u{0c}' => output.push_str("\\f"),
            '<' => output.push_str("\\u003c"),
            '>' => output.push_str("\\u003e"),
            '&' => output.push_str("\\u0026"),
            character if character < ' ' => {
                output.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => output.push(character),
        }
    }
    output.push('"');
    output
}

fn extract_svg(dump: &str) -> Result<String, String> {
    if !dump.contains("data-mermaid-status=\"done\"") {
        return Err("Mermaid 语法或浏览器渲染错误".to_string());
    }
    let start = dump.find("<svg").ok_or("渲染结果中没有 SVG")?;
    let end = dump.rfind("</svg>").ok_or("SVG 不完整")? + "</svg>".len();
    Ok(dump[start..end].to_string())
}

fn svg_dimensions(svg: &str) -> Result<(f64, f64), String> {
    let tag = svg.split('>').next().ok_or("SVG 标签不完整")?;
    let view_box = tag
        .split("viewBox=\"")
        .nth(1)
        .and_then(|value| value.split('"').next())
        .ok_or("SVG 缺少 viewBox")?;
    let dimensions = view_box
        .replace(',', " ")
        .split_whitespace()
        .filter_map(|value| value.parse::<f64>().ok())
        .collect::<Vec<_>>();
    if dimensions.len() != 4 || dimensions[2] <= 0.0 || dimensions[3] <= 0.0 {
        return Err("SVG viewBox 无效".to_string());
    }
    Ok((dimensions[2], dimensions[3]))
}

fn chrome_binary() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("MOJI_CHROME").map(PathBuf::from) {
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!("MOJI_CHROME 不存在：{}", path.display()));
    }
    for candidate in [
        "/opt/google/chrome/chrome",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
    ] {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Ok(path);
        }
    }
    Err("未找到 Chrome/Chromium，可通过 MOJI_CHROME 指定路径".to_string())
}

fn chrome_command(profile: &Path) -> Result<Command, String> {
    let mut command = Command::new(chrome_binary()?);
    command
        .arg("--headless=new")
        .arg("--disable-gpu")
        .arg("--disable-dev-shm-usage")
        .arg("--disable-background-networking")
        .arg("--disable-extensions")
        .arg("--disable-sync")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--allow-file-access-from-files")
        .arg("--hide-scrollbars")
        .arg("--force-device-scale-factor=1")
        .arg(format!("--user-data-dir={}", profile.display()));
    Ok(command)
}

pub(crate) fn run_chrome_dump(
    input: &Path,
    output: &Path,
    profile: &Path,
) -> Result<String, String> {
    let result = chrome_command(profile)?
        .arg("--dump-dom")
        .arg("--virtual-time-budget=10000")
        .arg(file_url(input))
        .output()
        .map_err(|error| error.to_string())?;
    if !result.status.success() {
        return Err(chrome_error(&result));
    }
    fs::write(output, &result.stdout).map_err(|error| error.to_string())?;
    String::from_utf8(result.stdout).map_err(|error| error.to_string())
}

fn run_chrome_screenshot(
    input: &Path,
    output: &Path,
    profile: &Path,
    width: u32,
    height: u32,
) -> Result<(), String> {
    let result = chrome_command(profile)?
        .arg(format!("--screenshot={}", output.display()))
        .arg(format!("--window-size={width},{height}"))
        .arg("--default-background-color=00000000")
        .arg(file_url(input))
        .output()
        .map_err(|error| error.to_string())?;
    if !result.status.success() {
        return Err(chrome_error(&result));
    }
    if !output.is_file() {
        return Err("Chrome 未生成 PNG".to_string());
    }
    Ok(())
}

fn chrome_error(output: &std::process::Output) -> String {
    let message = String::from_utf8_lossy(&output.stderr);
    let message = message.trim();
    if message.is_empty() {
        format!("Chrome 退出状态：{}", output.status)
    } else {
        message.chars().take(1000).collect()
    }
}

fn file_url(path: &Path) -> String {
    format!("file://{}", path.display())
}
