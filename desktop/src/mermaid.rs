use std::{
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    process::Command,
};

use cpui::Bitmap;

const MERMAID_JS: &[u8] = include_bytes!("../assets/mermaid.min.js");
const MAX_IMAGE_DIMENSION: f64 = 4096.0;
const SUPERSAMPLE: f64 = 2.0;

#[derive(Clone)]
pub struct RenderedDiagram {
    pub image: Bitmap,
    pub width: f32,
    pub height: f32,
}

pub fn render_diagram(source: &str, dark: bool) -> Result<RenderedDiagram, String> {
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
    let (display_width, display_height, pixel_width, pixel_height) =
        layout_pixels(width, height);
    let svg = clear_max_width(&svg);
    let svg = svg.replacen(
        "width=\"100%\"",
        &format!("width=\"{pixel_width}\" height=\"{pixel_height}\""),
        1,
    );
    fs::write(&svg_path, svg).map_err(|error| error.to_string())?;

    run_chrome_screenshot(
        &svg_path,
        &png_path,
        &profile_path,
        pixel_width,
        pixel_height,
    )?;
    let bytes = fs::read(&png_path).map_err(|error| error.to_string())?;
    let bitmap = Bitmap::from_png(&bytes).map_err(|error| error.to_string());

    let _ = fs::remove_file(script_path);
    let _ = fs::remove_file(html_path);
    let _ = fs::remove_file(dump_path);
    let _ = fs::remove_file(svg_path);
    let _ = fs::remove_file(png_path);
    let _ = fs::remove_dir_all(profile_path);
    bitmap.map(|image| RenderedDiagram {
        image,
        width: display_width as f32,
        height: display_height as f32,
    })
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

fn layout_pixels(width: f64, height: f64) -> (f64, f64, u32, u32) {
    let scale = (MAX_IMAGE_DIMENSION / width)
        .min(MAX_IMAGE_DIMENSION / height)
        .min(1.0);
    let display_width = (width * scale).ceil().max(1.0);
    let display_height = (height * scale).ceil().max(1.0);
    let pixel_scale = SUPERSAMPLE
        .min(MAX_IMAGE_DIMENSION / display_width)
        .min(MAX_IMAGE_DIMENSION / display_height);
    let pixel_width = (display_width * pixel_scale).ceil().max(1.0) as u32;
    let pixel_height = (display_height * pixel_scale).ceil().max(1.0) as u32;
    (display_width, display_height, pixel_width, pixel_height)
}

fn clear_max_width(svg: &str) -> String {
    let Some(tag_end) = svg.find('>') else {
        return svg.to_string();
    };
    let tag = &svg[..tag_end];
    let Some(start) = tag.find("max-width:") else {
        return svg.to_string();
    };
    let value_start = start + "max-width:".len();
    let rest = &tag[value_start..];
    let end = match rest.find(';') {
        Some(offset) => value_start + offset,
        None => match rest.find('"') {
            Some(offset) => value_start + offset,
            None => return svg.to_string(),
        },
    };
    format!("{}none{}", &svg[..value_start], &svg[end..])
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
    #[cfg(not(windows))]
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
    #[cfg(windows)]
    {
        let roots = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "LOCALAPPDATA"]
            .into_iter()
            .filter_map(|name| std::env::var_os(name).map(PathBuf::from))
            .collect::<Vec<_>>();
        let browsers = [
            r"Google\Chrome\Application\chrome.exe",
            r"Microsoft\Edge\Application\msedge.exe",
            r"Chromium\Application\chrome.exe",
        ];
        for root in &roots {
            for browser in browsers {
                let path = root.join(browser);
                if path.is_file() {
                    return Ok(path);
                }
            }
        }
    }
    Err("未找到 Chrome/Chromium/Edge，可通过 MOJI_CHROME 指定路径".to_string())
}

fn chrome_command(profile: &Path) -> Result<Command, String> {
    let mut command = Command::new(chrome_binary()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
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
    let raw = path.to_string_lossy();
    #[cfg(windows)]
    let url = {
        let text = raw.replace('\\', "/");
        let text = if let Some(rest) = text.strip_prefix("//?/UNC/") {
            format!("//{rest}")
        } else if let Some(rest) = text.strip_prefix("//?/") {
            rest.to_string()
        } else {
            text
        };
        if text.starts_with("//") {
            format!("file:{text}")
        } else if text.starts_with('/') {
            format!("file://{text}")
        } else {
            format!("file:///{text}")
        }
    };
    #[cfg(not(windows))]
    let url = format!("file://{raw}");
    encode_url(&url)
}

fn encode_url(url: &str) -> String {
    let mut output = String::with_capacity(url.len());
    for &byte in url.as_bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'.'
                    | b'_'
                    | b'~'
                    | b'/'
                    | b':'
                    | b'!'
                    | b'$'
                    | b'&'
                    | b'\''
                    | b'('
                    | b')'
                    | b'*'
                    | b'+'
                    | b','
                    | b';'
                    | b'='
                    | b'@'
            )
        {
            output.push(byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clears_max_width_so_supersampled_svg_is_not_clamped() {
        let svg = r#"<svg id="m" width="100%" style="max-width: 630.015625px;" viewBox="4 4 630 190"><style>text{font-size:16px}</style></svg>"#;
        let cleared = clear_max_width(svg);
        assert_eq!(
            cleared,
            r#"<svg id="m" width="100%" style="max-width:none;" viewBox="4 4 630 190"><style>text{font-size:16px}</style></svg>"#
        );
    }

    #[test]
    fn clears_max_width_without_trailing_semicolon() {
        let svg = r#"<svg style="max-width: 200px" viewBox="0 0 200 100"></svg>"#;
        let cleared = clear_max_width(svg);
        assert_eq!(
            cleared,
            r#"<svg style="max-width:none" viewBox="0 0 200 100"></svg>"#
        );
    }

    #[test]
    fn layout_supersamples_small_diagrams_and_caps_large_ones() {
        assert_eq!(layout_pixels(630.015625, 190.0), (631.0, 190.0, 1262, 380));
        assert_eq!(
            layout_pixels(5000.0, 1000.0),
            (4096.0, 820.0, 4096, 820)
        );
        assert_eq!(
            layout_pixels(3000.0, 100.0),
            (3000.0, 100.0, 4096, 137)
        );
    }
}
