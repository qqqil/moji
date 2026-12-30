use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Most entries a search looks at, and most matches it keeps, so that a huge tree stays bounded.
pub const MAX_SEARCH_VISITED: usize = 500_000;
pub const MAX_SEARCH_MATCHES: usize = 5_000;
/// Most entries of a directory the tree shows. Every row is declared on each frame, so a
/// directory with far more than this would make the window crawl; the search finds the rest.
pub const MAX_LISTED_ENTRIES: usize = 10_000;

/// An entry of a directory: a visible directory or a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectoryNode {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

impl DirectoryNode {
    /// The directory to open, with its path made absolute.
    pub fn root(path: PathBuf) -> io::Result<Self> {
        let path = crate::model::canonicalize(&path)?;
        if !path.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("不是目录：{}", path.display()),
            ));
        }
        Ok(Self {
            name: name_of(&path),
            path,
            is_dir: true,
        })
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

    /// Whether the name contains `query`, which is expected in lower case.
    pub fn matches(&self, query: &str) -> bool {
        query.is_empty() || self.name.to_lowercase().contains(query)
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Lists one level of `path`: directories first, then files, each by name. Hidden directories,
/// symbolic links and special files are left out.
pub fn read_children(path: &Path) -> io::Result<Vec<DirectoryNode>> {
    let mut children = read_entries(path)?;
    children.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(children)
}

/// Lists one level of `path` in the order the file system gives it, with the same entries as
/// `read_children`.
fn read_entries(path: &Path) -> io::Result<Vec<DirectoryNode>> {
    Ok(fs::read_dir(path)?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let file_type = entry.file_type().ok()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let hidden = name.starts_with('.');
            if file_type.is_dir() && !file_type.is_symlink() && !hidden {
                Some(DirectoryNode {
                    name,
                    path: entry.path(),
                    is_dir: true,
                })
            } else if file_type.is_file() {
                Some(DirectoryNode {
                    name,
                    path: entry.path(),
                    is_dir: false,
                })
            } else {
                None
            }
        })
        .collect())
}

/// A directory open in the sidebar. Only the listings of the directories that are expanded are
/// held, and each is read again on a timer so that changes on disk show up.
pub struct DirectoryTree {
    root: DirectoryNode,
    listings: HashMap<PathBuf, Arc<Vec<DirectoryNode>>>,
    reading: HashMap<PathBuf, u64>,
    failed: HashMap<PathBuf, String>,
    expanded: BTreeSet<PathBuf>,
    reads: u64,
}

/// A directory to look at again, with what is known of it now.
pub struct ListingRead {
    pub path: PathBuf,
    known: Option<Arc<Vec<DirectoryNode>>>,
}

impl ListingRead {
    /// What reading the directory found different from what is known, if anything.
    pub fn change(self, fresh: io::Result<Vec<DirectoryNode>>) -> Option<ListingChange> {
        let unchanged = match (&fresh, &self.known) {
            (Ok(fresh), Some(known)) => **known == *fresh,
            (Err(_), None) => true,
            _ => false,
        };
        (!unchanged).then(|| ListingChange {
            path: self.path,
            known: self.known,
            listing: fresh.map_err(|error| error.to_string()),
        })
    }
}

/// What looking at a directory again found different from what is shown.
pub struct ListingChange {
    pub path: PathBuf,
    known: Option<Arc<Vec<DirectoryNode>>>,
    pub listing: Result<Vec<DirectoryNode>, String>,
}

impl DirectoryTree {
    pub fn new(root: DirectoryNode) -> Self {
        let mut expanded = BTreeSet::new();
        expanded.insert(root.path.clone());
        Self {
            root,
            listings: HashMap::new(),
            reading: HashMap::new(),
            failed: HashMap::new(),
            expanded,
            reads: 0,
        }
    }

    pub fn root(&self) -> &DirectoryNode {
        &self.root
    }

    /// The entries of `path`, or why it could not be read; `None` when it was never read.
    pub fn listing(&self, path: &Path) -> Option<Result<&[DirectoryNode], &str>> {
        if let Some(listing) = self.listings.get(path) {
            Some(Ok(listing.as_slice()))
        } else {
            self.failed.get(path).map(|error| Err(error.as_str()))
        }
    }

    /// Whether the listing of `path` is being read.
    pub fn is_reading(&self, path: &Path) -> bool {
        self.reading.contains_key(path)
    }

    /// The directories the user has open.
    pub fn expanded(&self) -> &BTreeSet<PathBuf> {
        &self.expanded
    }

    pub fn set_expanded(&mut self, expanded: BTreeSet<PathBuf>) {
        self.expanded = expanded;
    }

    /// Asks for the listing of a directory that is not known yet; `None` when it already is, or
    /// when it is on its way. Otherwise the number that tells whether the result is still wanted.
    pub fn begin_load(&mut self, path: &Path) -> Option<u64> {
        if self.listings.contains_key(path)
            || self.failed.contains_key(path)
            || self.reading.contains_key(path)
        {
            return None;
        }
        self.reads = self.reads.wrapping_add(1);
        self.reading.insert(path.to_path_buf(), self.reads);
        Some(self.reads)
    }

    /// The directories to look at again, to see whether they changed: a directory comes before
    /// the ones below it, so that one that is gone takes them along.
    pub fn begin_poll(&self) -> Vec<ListingRead> {
        self.listings
            .keys()
            .chain(self.failed.keys())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|path| ListingRead {
                known: self.listings.get(&path).cloned(),
                path,
            })
            .collect()
    }

    /// Takes the listing of a directory that was expanded for the first time, when it is still
    /// the one wanted; `None` when a later read superseded it, otherwise whether the tree
    /// changed.
    pub fn apply_load(
        &mut self,
        path: PathBuf,
        read: u64,
        listing: Result<Vec<DirectoryNode>, String>,
    ) -> Option<bool> {
        if self.reading.get(&path) != Some(&read) {
            return None;
        }
        self.reading.remove(&path);
        Some(self.set_listing(path, listing))
    }

    /// Takes what looking at the open directories again found changed, as long as nothing else
    /// was read since; whether the tree changed.
    pub fn apply_poll(&mut self, changes: Vec<ListingChange>) -> bool {
        let mut changed = false;
        for change in changes {
            let wanted = match (self.listings.get(&change.path), &change.known) {
                (Some(current), Some(known)) => Arc::ptr_eq(current, known),
                (None, None) => true,
                _ => false,
            };
            if wanted {
                changed |= self.set_listing(change.path, change.listing);
            }
        }
        changed
    }

    fn set_listing(&mut self, path: PathBuf, listing: Result<Vec<DirectoryNode>, String>) -> bool {
        match listing {
            Ok(listing) => {
                self.failed.remove(&path);
                let previous = self.listings.get(&path);
                if previous.is_some_and(|previous| **previous == listing) {
                    return false;
                }
                let gone = previous
                    .map(|previous| removed_directories(previous, &listing))
                    .unwrap_or_default();
                self.listings.insert(path, Arc::new(listing));
                for directory in gone {
                    self.forget(&directory);
                }
                true
            }
            Err(error) => {
                let changed =
                    self.listings.remove(&path).is_some() || self.failed.get(&path) != Some(&error);
                self.failed.insert(path, error);
                changed
            }
        }
    }

    /// Forgets a directory that is gone, and everything below it.
    fn forget(&mut self, path: &Path) {
        let inside = |other: &Path| other.starts_with(path);
        self.listings.retain(|other, _| !inside(other));
        self.failed.retain(|other, _| !inside(other));
        self.reading.retain(|other, _| !inside(other));
        self.expanded.retain(|other| !inside(other));
    }

    /// Drops what is no longer shown: a directory that is collapsed is read again when opened.
    pub fn prune(&mut self) {
        let expanded = &self.expanded;
        self.listings.retain(|path, _| expanded.contains(path));
        self.failed.retain(|path, _| expanded.contains(path));
        self.reading.retain(|path, _| expanded.contains(path));
    }
}

/// The directories of `previous` that `listing` no longer holds.
fn removed_directories(previous: &[DirectoryNode], listing: &[DirectoryNode]) -> Vec<PathBuf> {
    previous
        .iter()
        .filter(|node| node.is_dir && !listing.iter().any(|other| other.path == node.path))
        .map(|node| node.path.clone())
        .collect()
}

/// A match, with the matches below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchNode {
    pub node: DirectoryNode,
    pub children: Vec<SearchNode>,
}

/// What a search found: the opened directory, the matches below it and the directories that
/// lead to them.
pub struct SearchResult {
    pub root: SearchNode,
    /// Whether the search stopped at its limits before seeing everything.
    pub truncated: bool,
}

/// Finds the entries below `root` whose name contains `query`.
pub fn search(root: &DirectoryNode, query: &str) -> SearchResult {
    search_within(root, query, MAX_SEARCH_VISITED, MAX_SEARCH_MATCHES)
}

fn search_within(
    root: &DirectoryNode,
    query: &str,
    max_visited: usize,
    max_matches: usize,
) -> SearchResult {
    let query = query.to_lowercase();
    let mut matches = Vec::new();
    let mut pending = vec![root.path.clone()];
    let mut visited = 0;
    let mut truncated = false;
    'walk: while let Some(directory) = pending.pop() {
        // A directory that cannot be read is left out, as it is in the tree.
        let Ok(children) = read_entries(&directory) else {
            continue;
        };
        for child in children {
            if visited == max_visited {
                truncated = true;
                break 'walk;
            }
            visited += 1;
            if child.is_dir {
                pending.push(child.path.clone());
            }
            if child.name.to_lowercase().contains(&query) {
                if matches.len() == max_matches {
                    truncated = true;
                    break 'walk;
                }
                matches.push(child);
            }
        }
    }

    struct Link {
        node: DirectoryNode,
        children: Vec<PathBuf>,
    }

    // Every entry on the way to a match, by path, and which of them lead to another.
    let mut links = HashMap::new();
    links.insert(
        root.path.clone(),
        Link {
            node: root.clone(),
            children: Vec::new(),
        },
    );
    let mut linked = HashSet::new();
    for found in matches {
        let Ok(relative) = found.path.strip_prefix(&root.path) else {
            continue;
        };
        let mut parent = root.path.clone();
        let mut path = root.path.clone();
        for component in relative.components() {
            path.push(component);
            let node = if path == found.path {
                found.clone()
            } else {
                DirectoryNode {
                    name: component.as_os_str().to_string_lossy().into_owned(),
                    path: path.clone(),
                    is_dir: true,
                }
            };
            links.entry(path.clone()).or_insert(Link {
                node,
                children: Vec::new(),
            });
            if linked.insert((parent.clone(), path.clone()))
                && let Some(link) = links.get_mut(&parent)
            {
                link.children.push(path.clone());
            }
            parent = path.clone();
        }
    }

    fn assemble(path: &Path, links: &HashMap<PathBuf, Link>) -> SearchNode {
        let link = links.get(path);
        let mut children = link
            .map(|link| link.children.as_slice())
            .unwrap_or_default()
            .iter()
            .filter_map(|child| links.contains_key(child).then(|| assemble(child, links)))
            .collect::<Vec<_>>();
        children.sort_by(|a, b| {
            b.node
                .is_dir
                .cmp(&a.node.is_dir)
                .then_with(|| a.node.name.to_lowercase().cmp(&b.node.name.to_lowercase()))
        });
        SearchNode {
            node: link.map(|link| link.node.clone()).unwrap_or_else(|| DirectoryNode {
                name: name_of(path),
                path: path.to_path_buf(),
                is_dir: true,
            }),
            children,
        }
    }

    SearchResult {
        root: assemble(&root.path, &links),
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A directory that removes itself when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static COUNT: AtomicUsize = AtomicUsize::new(0);
            let unique = format!(
                "{}-{}-{}",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_nanos())
                    .unwrap_or_default()
            );
            let path = std::env::temp_dir().join(format!("moji-directory-{tag}-{unique}"));
            fs::create_dir_all(&path).expect("temporary directory");
            Self(path)
        }

        fn dir(&self, relative: &str) -> PathBuf {
            let path = self.0.join(relative);
            fs::create_dir_all(&path).expect("directory");
            path
        }

        fn file(&self, relative: &str) -> PathBuf {
            let path = self.0.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("parent directory");
            }
            fs::write(&path, "x").expect("file");
            path
        }

        fn root(&self) -> DirectoryNode {
            DirectoryNode::root(self.0.clone()).expect("root directory")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn names(tree: &DirectoryTree, path: &Path) -> Vec<String> {
        tree.listing(path)
            .and_then(Result::ok)
            .unwrap_or_default()
            .iter()
            .map(|node| node.name.clone())
            .collect()
    }

    /// Reads `path` the way the sidebar does when the directory is expanded; whether the tree
    /// changed, or `None` when the read was not wanted.
    fn load(tree: &mut DirectoryTree, path: &Path) -> Option<bool> {
        let read = tree.begin_load(path)?;
        let listing = read_children(path).map_err(|error| error.to_string());
        tree.apply_load(path.to_path_buf(), read, listing)
    }

    /// Looks at the known directories again; the ones whose listing changed.
    fn poll(tree: &mut DirectoryTree) -> Vec<PathBuf> {
        let mut changed = Vec::new();
        for read in tree.begin_poll() {
            let fresh = read_children(&read.path);
            if let Some(change) = read.change(fresh) {
                let path = change.path.clone();
                if tree.apply_poll(vec![change]) {
                    changed.push(path);
                }
            }
        }
        changed
    }

    #[test]
    fn lists_directories_first_then_files_by_name() {
        let temp = TempDir::new("order");
        temp.file("b.md");
        temp.file("A.md");
        temp.dir("z");
        temp.dir("m");
        let listing = read_children(&temp.root().path).expect("listing");
        let names = listing
            .iter()
            .map(|node| (node.name.as_str(), node.is_dir))
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [("m", true), ("z", true), ("A.md", false), ("b.md", false)]
        );
    }

    #[test]
    fn leaves_out_hidden_directories_and_symbolic_links() {
        let temp = TempDir::new("hidden");
        temp.dir(".git");
        temp.file(".env");
        temp.file("note.md");
        temp.dir("real");
        #[cfg(unix)]
        {
            let root = temp.root().path;
            std::os::unix::fs::symlink(root.join("real"), root.join("link-to-dir"))
                .expect("link to directory");
            std::os::unix::fs::symlink(root.join("note.md"), root.join("link-to-file"))
                .expect("link to file");
        }
        let names = read_children(&temp.root().path)
            .expect("listing")
            .into_iter()
            .map(|node| node.name)
            .collect::<Vec<_>>();
        assert_eq!(names, ["real", ".env", "note.md"]);
    }

    #[test]
    fn reads_a_directory_when_it_is_expanded_and_notices_changes() {
        let temp = TempDir::new("tree");
        temp.file("data/old.md");
        let mut tree = DirectoryTree::new(temp.root());
        let root = tree.root().path.clone();
        let data = root.join("data");

        assert_eq!(load(&mut tree, &root), Some(true));
        assert_eq!(load(&mut tree, &root), None);
        assert!(poll(&mut tree).is_empty());
        assert_eq!(names(&tree, &root), ["data"]);

        // A directory added below one that is open shows up without the root being read again.
        assert_eq!(load(&mut tree, &data), Some(true));
        assert_eq!(names(&tree, &data), ["old.md"]);
        let pf_opt = temp.dir("data/pf-opt-20261228");
        assert_eq!(poll(&mut tree), [data.clone()]);
        assert_eq!(names(&tree, &data), ["pf-opt-20261228", "old.md"]);
        assert!(poll(&mut tree).is_empty());

        // A directory that is gone takes its own listing and its expansion with it.
        tree.set_expanded([root.clone(), data.clone(), pf_opt.clone()].into_iter().collect());
        assert_eq!(load(&mut tree, &pf_opt), Some(true));
        fs::remove_dir_all(&pf_opt).expect("remove directory");
        assert_eq!(poll(&mut tree), [data.clone()]);
        assert!(tree.listing(&pf_opt).is_none());
        assert!(!tree.expanded().contains(&pf_opt));
    }

    #[test]
    fn ignores_a_listing_that_was_read_before_a_later_one_was_taken() {
        let temp = TempDir::new("superseded");
        let mut tree = DirectoryTree::new(temp.root());
        let root = tree.root().path.clone();
        assert_eq!(load(&mut tree, &root), Some(true));

        // Two looks at the directory are under way; the second one is taken first.
        let first = tree.begin_poll().remove(0);
        temp.file("new.md");
        let older = first
            .change(Ok(read_children(&root).expect("listing")))
            .expect("the first look is out of date");
        let second = tree.begin_poll().remove(0);
        temp.file("newer.md");
        let newer = second
            .change(Ok(read_children(&root).expect("listing")))
            .expect("the second look is out of date");

        assert!(tree.apply_poll(vec![newer]));
        assert!(!tree.apply_poll(vec![older]));
        assert_eq!(names(&tree, &root), ["new.md", "newer.md"]);
    }

    #[test]
    fn ignores_the_listing_of_a_read_that_was_pruned() {
        let temp = TempDir::new("pruned-read");
        let mut tree = DirectoryTree::new(temp.root());
        let root = tree.root().path.clone();
        let first = tree.begin_load(&root).expect("first read");
        let stale = read_children(&root).expect("listing");
        assert!(tree.begin_load(&root).is_none(), "a read is already on its way");

        // The directory was collapsed meanwhile, so its listing is no longer wanted.
        tree.set_expanded(BTreeSet::new());
        tree.prune();
        assert_eq!(tree.apply_load(root.clone(), first, Ok(stale)), None);
        assert!(tree.listing(&root).is_none());
        assert!(tree.begin_load(&root).is_some());
    }

    #[test]
    fn keeps_the_reason_a_directory_could_not_be_read() {
        let temp = TempDir::new("failed");
        let mut tree = DirectoryTree::new(temp.root());
        let root = tree.root().path.clone();
        let missing = root.join("missing");
        assert_eq!(load(&mut tree, &missing), Some(true));
        assert!(matches!(tree.listing(&missing), Some(Err(_))));
        assert_eq!(load(&mut tree, &missing), None);
        // The next look reads it again, and takes the failure away once the directory is there.
        assert!(poll(&mut tree).is_empty());
        temp.dir("missing");
        assert_eq!(poll(&mut tree), [missing.clone()]);
        assert!(matches!(tree.listing(&missing), Some(Ok(_))));
    }

    #[test]
    fn drops_the_listing_of_a_directory_that_is_collapsed() {
        let temp = TempDir::new("pruned");
        temp.dir("data");
        let mut tree = DirectoryTree::new(temp.root());
        let root = tree.root().path.clone();
        let data = root.join("data");
        assert_eq!(load(&mut tree, &root), Some(true));
        assert_eq!(load(&mut tree, &data), Some(true));

        tree.set_expanded([root.clone()].into_iter().collect());
        tree.prune();
        assert!(tree.listing(&data).is_none());
        assert!(tree.begin_load(&data).is_some());
    }

    #[test]
    fn search_returns_matches_with_the_directories_that_lead_to_them() {
        let temp = TempDir::new("search");
        temp.file("data/pf-opt-20261228/report.md");
        temp.file("data/pf-unit-validation/notes.md");
        temp.file("docs/guide.md");
        temp.file("docs/pf-opt.md");
        temp.dir(".git/pf-opt");
        let root = temp.root();

        let result = search(&root, "pf-opt");
        assert!(!result.truncated);
        let data = &result.root.children[0];
        assert_eq!(data.node.name, "data");
        assert_eq!(data.children.len(), 1);
        assert_eq!(data.children[0].node.name, "pf-opt-20261228");
        assert!(data.children[0].node.is_dir);
        assert!(data.children[0].children.is_empty());
        let docs = &result.root.children[1];
        assert_eq!(docs.node.name, "docs");
        assert_eq!(docs.children.len(), 1);
        assert_eq!(docs.children[0].node.name, "pf-opt.md");

        assert!(search(&root, "nothing").root.children.is_empty());
    }

    #[test]
    fn search_stops_at_its_limits() {
        let temp = TempDir::new("limits");
        for index in 0..10 {
            temp.file(&format!("note-{index}.md"));
        }
        let root = temp.root();

        let visited = search_within(&root, "note", 4, 100);
        assert!(visited.truncated);
        assert_eq!(visited.root.children.len(), 4);

        let matched = search_within(&root, "note", 100, 3);
        assert!(matched.truncated);
        assert_eq!(matched.root.children.len(), 3);
    }
}
