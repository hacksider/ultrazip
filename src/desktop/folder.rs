//! A single level of the archive. Keep the engine's complete member list
//! separate, including for archives that omit directory records.
use super::*;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Folder {
    pub path: String,
    directories: Vec<Entry>,
    files: Vec<usize>,
    pub bytes: u64,
    pub encrypted: bool,
    pub last_click: Option<Id>,
}

impl Folder {
    fn read(contents: &[Entry], path: String) -> Self {
        let prefix = if path.is_empty() {
            String::new()
        } else {
            format!("{path}/")
        };
        let mut view = Self {
            path,
            ..Default::default()
        };
        let mut seen = HashSet::new();
        for (index, entry) in contents.iter().enumerate() {
            let Some(relative) = entry.name.strip_prefix(&prefix) else {
                continue;
            };
            if relative.is_empty() {
                continue;
            }
            view.bytes = view.bytes.saturating_add(entry.size.unwrap_or_default());
            view.encrypted |= entry.encrypted;
            let end = relative.find('/').unwrap_or(relative.len());
            if !entry.directory && end == relative.len() {
                view.files.push(index);
            } else if seen.insert(&relative[..end]) {
                view.directories.push(Entry {
                    name: entry.name[..prefix.len() + end].to_owned(),
                    directory: true,
                    size: None,
                    encrypted: false,
                });
            }
        }
        view
    }

    pub fn len(&self) -> usize {
        self.directories.len() + self.files.len()
    }

    pub fn item<'a>(&'a self, contents: &'a [Entry], index: usize) -> &'a Entry {
        self.directories
            .get(index)
            .unwrap_or_else(|| &contents[self.files[index - self.directories.len()]])
    }

    pub fn parent(&self) -> String {
        self.path
            .rsplit_once('/')
            .map_or("", |(parent, _)| parent)
            .to_owned()
    }
}

pub(super) fn label(entry: &Entry) -> &str {
    entry.name.rsplit('/').next().unwrap_or_default()
}

impl App {
    pub(super) fn clear_listing(&mut self) {
        self.contents.clear();
        self.folder = Folder::default();
        self.loaded = false;
        self.selected.clear();
        self.search.clear();
    }

    pub(super) fn navigate(&mut self, path: String) {
        self.folder = Folder::read(&self.contents, path);
        self.selected.clear();
        self.search.clear();
    }

    pub(super) fn update_listing(&mut self, contents: Vec<Entry>) {
        self.contents = contents;
        let path = std::mem::take(&mut self.folder.path);
        self.folder = Folder::read(&self.contents, path);
        // A refresh can remove the current folder, including an implicit one.
        if !self.folder.path.is_empty()
            && self.folder.len() == 0
            && !self
                .contents
                .iter()
                .any(|e| e.directory && e.name == self.folder.path)
        {
            self.navigate(String::new());
        }
        self.loaded = true;
    }

    pub(super) fn extraction_paths(&self) -> HashSet<String> {
        let mut implicit: HashSet<_> = self.selected.iter().map(String::as_str).collect();
        if implicit.is_empty() && !self.folder.path.is_empty() {
            implicit.insert(self.folder.path.as_str());
        }
        let mut paths: HashSet<_> = implicit.iter().copied().map(str::to_owned).collect();
        // The engine verifies every requested name exists. Convert implicit
        // directories into exact members; never turn a missing choice into
        // an empty include set (which would extract everything).
        if implicit.is_empty() {
            return paths;
        }
        for entry in &self.contents {
            implicit.remove(entry.name.as_str());
            if implicit.is_empty() {
                return paths;
            }
        }
        for entry in &self.contents {
            if let Some(parent) = entry
                .name
                .rmatch_indices('/')
                .map(|(i, _)| &entry.name[..i])
                .find(|parent| implicit.contains(parent))
            {
                paths.remove(parent);
                paths.insert(entry.name.clone());
            }
        }
        paths
    }
}
