use std::{fs, io, path::PathBuf};

const MAX_ENTRIES: usize = 5000;

pub struct OpenDirectory {
    pub root: DirectoryNode,
    pub truncated: bool,
}

pub struct DirectoryNode {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub children: Vec<DirectoryNode>,
}

impl OpenDirectory {
    pub fn read(path: PathBuf) -> io::Result<Self> {
        let path = crate::model::canonicalize(&path)?;
        if !path.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("不是目录：{}", path.display()),
            ));
        }
        let mut remaining = MAX_ENTRIES;
        let root = read_node(&path, &mut remaining)?;
        Ok(Self {
            root,
            truncated: remaining == 0,
        })
    }
}

impl DirectoryNode {
    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.name.to_lowercase().contains(query)
            || self.children.iter().any(|child| child.matches(query))
    }

    pub fn is_markdown_file(&self) -> bool {
        self.path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                matches!(
                    extension.to_ascii_lowercase().as_str(),
                    "md" | "markdown" | "mdown" | "mkd"
                )
            })
    }
}

fn read_node(path: &PathBuf, remaining: &mut usize) -> io::Result<DirectoryNode> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let mut children = fs::read_dir(path)
        .map(|entries| {
            entries
                .filter_map(|entry| {
                    let entry = entry.ok()?;
                    let file_type = entry.file_type().ok()?;
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let hidden = name.starts_with('.');
                    if file_type.is_dir() && !file_type.is_symlink() && !hidden {
                        Some((0, name, entry.path(), true))
                    } else if file_type.is_file() {
                        Some((1, name, entry.path(), false))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        })?
        .into_iter()
        .map(|(_order, name, path, is_dir)| DirectoryNode {
            name,
            path,
            is_dir,
            children: Vec::new(),
        })
        .collect::<Vec<_>>();
    children.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    for child in &mut children {
        if *remaining == 0 {
            break;
        }
        *remaining -= 1;
        if child.is_dir {
            child.children = read_node(&child.path, remaining)?.children;
        }
    }

    Ok(DirectoryNode {
        name,
        path: path.clone(),
        is_dir: true,
        children,
    })
}
