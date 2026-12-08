use std::{
    fs,
    hash::{Hash, Hasher},
    io,
    path::{Path, PathBuf},
};

use cpui::{Bitmap, ClipboardImage};
use data_url::DataUrl;

pub fn save_pasted_image(image: &ClipboardImage, note_path: Option<&Path>) -> io::Result<String> {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    image.size().hash(&mut hasher);
    image.png().hash(&mut hasher);
    let file_name = format!("image-{:016x}.png", hasher.finish());
    if let Some(parent) = note_path.and_then(Path::parent) {
        let directory = parent.join("assets");
        fs::create_dir_all(&directory)?;
        let path = directory.join(file_name);
        write_if_missing(&path, image.png())?;
        return Ok(format!(
            "assets/{}",
            path.file_name().unwrap().to_string_lossy()
        ));
    }

    let directory = dirs::data_local_dir()
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| PathBuf::from(".local/share"))
        .join("moji-notes")
        .join("assets");
    fs::create_dir_all(&directory)?;
    let path = directory.join(file_name);
    write_if_missing(&path, image.png())?;
    Ok(path.to_string_lossy().into_owned())
}

pub fn markdown_image(source: &str, note_path: Option<&Path>) -> Option<ClipboardImage> {
    let source = source.trim();
    let start = source.find("](")?;
    if !source.starts_with("![") || !source.ends_with(')') {
        return None;
    }
    let mut destination = source[start + 2..source.len() - 1].trim();
    if destination.starts_with('<') && destination.ends_with('>') {
        destination = &destination[1..destination.len() - 1];
    } else {
        destination = destination.split_whitespace().next()?;
    }
    let bitmap = load_image(destination, note_path).ok()?;
    ClipboardImage::from_bitmap(&bitmap)
}

pub fn load_image(source: &str, note_path: Option<&Path>) -> Result<Bitmap, String> {
    if source.starts_with("data:") {
        let data_url = DataUrl::process(source).map_err(|error| error.to_string())?;
        let mime = data_url.mime_type();
        let svg = mime.type_ == "image" && mime.subtype == "svg+xml";
        let (bytes, _) = data_url
            .decode_to_vec()
            .map_err(|error| error.to_string())?;
        return decode_image(&bytes, svg);
    }
    if source.starts_with("http://") || source.starts_with("https://") {
        return Err("在线图片暂不支持离线显示".to_string());
    }

    let source = source.strip_prefix("file://").unwrap_or(source);
    let path = PathBuf::from(source);
    let path = if path.is_absolute() {
        path
    } else if let Some(parent) = note_path.and_then(Path::parent) {
        parent.join(path)
    } else {
        path
    };
    let bytes = fs::read(&path).map_err(|error| format!("{}：{error}", path.display()))?;
    let svg = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"));
    decode_image(&bytes, svg)
}

fn decode_image(bytes: &[u8], svg: bool) -> Result<Bitmap, String> {
    if svg {
        let source = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
        return crate::latex::rasterize_svg(source, 1.0);
    }
    let image = image::load_from_memory(bytes).map_err(|error| error.to_string())?;
    let image = image.to_rgba8();
    let (width, height) = image.dimensions();
    Bitmap::from_rgba(width, height, image.into_raw())
        .ok_or_else(|| "图片尺寸或像素数据无效".to_string())
}

fn write_if_missing(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    fs::write(path, bytes)
}
