use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use data_url::DataUrl;
use gpui_kit::{ClipboardEntry, ClipboardItem, Image, ImageFormat, ImageSource, SharedUri};

pub fn images(item: &ClipboardItem) -> Vec<Image> {
    let mut images = Vec::new();
    for entry in item.entries() {
        match entry {
            ClipboardEntry::Image(image) => images.push(image.clone()),
            ClipboardEntry::ExternalPaths(paths) => {
                images.extend(paths.0.iter().filter_map(|path| read_image(path)));
            }
            ClipboardEntry::String(_) => {}
        }
    }
    images
}

pub fn save_pasted_image(image: &Image, note_path: Option<&Path>) -> io::Result<String> {
    let file_name = format!("image-{:016x}.{}", image.id(), image.format().extension());
    if let Some(parent) = note_path.and_then(Path::parent) {
        let directory = parent.join("assets");
        fs::create_dir_all(&directory)?;
        let path = directory.join(file_name);
        write_if_missing(&path, image.bytes())?;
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
    write_if_missing(&path, image.bytes())?;
    Ok(path.to_string_lossy().into_owned())
}

pub fn markdown_image(source: &str, note_path: Option<&Path>) -> Option<Image> {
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
    load_image(destination, note_path)
}

pub fn resolve_image_source(uri: &SharedUri, note_path: Option<&Path>) -> ImageSource {
    let value = uri.as_ref();
    if value.starts_with("data:") {
        return data_url_image(value)
            .map(ImageSource::Image)
            .unwrap_or_else(|| uri.clone().into());
    }
    if value.starts_with("http://") || value.starts_with("https://") {
        return uri.clone().into();
    }

    let value = value.strip_prefix("file://").unwrap_or(value);
    let path = PathBuf::from(value);
    let path = if path.is_absolute() {
        path
    } else if let Some(parent) = note_path.and_then(Path::parent) {
        parent.join(path)
    } else {
        path
    };
    path.into()
}

fn load_image(source: &str, note_path: Option<&Path>) -> Option<Image> {
    if source.starts_with("data:") {
        return data_url_image(source).map(|image| (*image).clone());
    }
    if source.starts_with("http://") || source.starts_with("https://") {
        return None;
    }
    let source = source.strip_prefix("file://").unwrap_or(source);
    let path = PathBuf::from(source);
    let path = if path.is_absolute() {
        path
    } else {
        note_path.and_then(Path::parent)?.join(path)
    };
    read_image(&path)
}

fn read_image(path: &Path) -> Option<Image> {
    let format = image_format(path)?;
    let bytes = fs::read(path).ok()?;
    Some(Image::from_bytes(format, bytes))
}

fn image_format(path: &Path) -> Option<ImageFormat> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some(ImageFormat::Png),
        "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
        "webp" => Some(ImageFormat::Webp),
        "gif" => Some(ImageFormat::Gif),
        "svg" => Some(ImageFormat::Svg),
        "bmp" => Some(ImageFormat::Bmp),
        "tif" | "tiff" => Some(ImageFormat::Tiff),
        "ico" => Some(ImageFormat::Ico),
        "pbm" | "pgm" | "ppm" | "pnm" => Some(ImageFormat::Pnm),
        _ => None,
    }
}

fn data_url_image(url: &str) -> Option<Arc<Image>> {
    let data_url = DataUrl::process(url).ok()?;
    let mime = data_url.mime_type();
    let format = ImageFormat::from_mime_type(&format!("{}/{}", mime.type_, mime.subtype))?;
    let (bytes, _) = data_url.decode_to_vec().ok()?;
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

fn write_if_missing(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    fs::write(path, bytes)
}
