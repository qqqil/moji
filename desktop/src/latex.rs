use std::{
    fs,
    hash::{Hash, Hasher},
};

use cpui::{Bitmap, Color};
use resvg::{tiny_skia, usvg};

use crate::mermaid::{javascript_string, run_chrome_dump};

const MATHJAX_JS: &[u8] = include_bytes!("../assets/tex-svg.js");

#[derive(Clone)]
pub struct RenderedFormula {
    pub image: Bitmap,
    pub width: f32,
    pub height: f32,
}

pub fn render_formula(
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

    svg = replace_svg_attr(&svg, "width", &format!("{width:.1}"));
    svg = replace_svg_attr(&svg, "height", &format!("{height:.1}"));
    svg = remove_svg_attr(&svg, "style");
    svg = rewrite_rects_as_paths(&svg);
    svg = svg.replace("currentColor", foreground);
    if opacity < 0.999 {
        svg = svg.replacen("<g ", &format!("<g opacity=\"{opacity:.3}\" "), 1);
    }

    let image = rasterize_svg(&svg, 2.0)?;
    let _ = fs::remove_file(script_path);
    let _ = fs::remove_file(html_path);
    let _ = fs::remove_file(dump_path);
    let _ = fs::remove_dir_all(profile_path);
    Ok(RenderedFormula {
        image,
        width,
        height,
    })
}

pub fn rasterize_svg(svg: &str, scale: f32) -> Result<Bitmap, String> {
    let options = usvg::Options::default();
    let tree = usvg::Tree::from_str(svg, &options).map_err(|error| error.to_string())?;
    let size = tree.size();
    let scale = scale.max(0.1);
    let width = (size.width() * scale).ceil().max(1.0) as u32;
    let height = (size.height() * scale).ceil().max(1.0) as u32;
    let mut pixmap =
        tiny_skia::Pixmap::new(width, height).ok_or_else(|| "SVG 尺寸过大".to_string())?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let png = pixmap.encode_png().map_err(|error| error.to_string())?;
    Bitmap::from_png(&png).map_err(|error| error.to_string())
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

pub fn svg_color(color: Color) -> (String, f32) {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    (
        format!(
            "#{:02x}{:02x}{:02x}",
            channel(color.r),
            channel(color.g),
            channel(color.b)
        ),
        color.a.clamp(0.0, 1.0),
    )
}
