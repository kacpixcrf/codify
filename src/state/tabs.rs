use crate::constants::editor::WELCOME_RESOURCE_URI;
use crate::constants::layout::TAB_DRAG_THRESHOLD;
use crate::editor::buffer::EditorBuffer;
use crate::editor::galley_cache::LineGalleyCache;
use crate::editor::highlighter::DocumentHighlightCache;
use crate::editor::viewport::SmoothScroll2D;
use crate::i18n::en::{UNTITLED_PREFIX, WELCOME_MARKDOWN_CONTENT, WELCOME_TAB_TITLE};
use crate::models::editor::{FileIconKind, LanguageId};
use crate::models::filesystem::FileContent;
use crate::models::session::PersistedTab;
use crate::utils::file_language::{detect_file_icon_kind, detect_language_from_file_name};
use crate::utils::path::get_base_name;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabKind {
    Welcome,
    Untitled { number: usize },
    File { path: String },
}

#[derive(Debug, Clone)]
pub struct OpenTab {
    pub id: String,
    pub kind: TabKind,
    pub name: String,
    pub language: LanguageId,
    pub icon_kind: FileIconKind,
    pub is_preview: bool,
    pub is_binary: bool,
    pub is_markdown_preview: bool,
    pub buffer: EditorBuffer,
    pub highlight_cache: DocumentHighlightCache,
    pub galley_cache: LineGalleyCache,
    pub cached_text_rev: Option<u64>,
    pub cached_text: String,
    pub scroll: SmoothScroll2D,
}

impl OpenTab {
    pub fn welcome() -> Self {
        Self {
            id: WELCOME_RESOURCE_URI.to_owned(),
            kind: TabKind::Welcome,
            name: WELCOME_TAB_TITLE.to_owned(),
            language: LanguageId::Markdown,
            icon_kind: FileIconKind::Markdown,
            is_preview: false,
            is_binary: false,
            is_markdown_preview: true,
            buffer: EditorBuffer::from_raw_text(WELCOME_MARKDOWN_CONTENT),
            highlight_cache: DocumentHighlightCache::default(),
            galley_cache: LineGalleyCache::new(),
            cached_text_rev: None,
            cached_text: String::new(),
            scroll: SmoothScroll2D::default(),
        }
    }

    pub fn untitled(number: usize) -> Self {
        let name = format!("{UNTITLED_PREFIX}-{number}");
        Self {
            id: format!("untitled:{number}"),
            kind: TabKind::Untitled { number },
            name,
            language: LanguageId::Plain,
            icon_kind: FileIconKind::Generic,
            is_preview: false,
            is_binary: false,
            is_markdown_preview: false,
            buffer: EditorBuffer::empty(),
            highlight_cache: DocumentHighlightCache::default(),
            galley_cache: LineGalleyCache::new(),
            cached_text_rev: None,
            cached_text: String::new(),
            scroll: SmoothScroll2D::default(),
        }
    }

    pub fn from_file(path: String, file_content: FileContent, is_preview: bool) -> Self {
        let name = get_base_name(&path);
        let language = detect_language_from_file_name(&name);
        let icon_kind = detect_file_icon_kind(&name);
        let is_markdown_preview = language == LanguageId::Markdown;
        Self {
            id: path.clone(),
            kind: TabKind::File { path },
            name,
            language,
            icon_kind,
            is_preview,
            is_binary: file_content.is_binary,
            is_markdown_preview,
            buffer: EditorBuffer::from_raw_text(&file_content.content),
            highlight_cache: DocumentHighlightCache::default(),
            galley_cache: LineGalleyCache::new(),
            cached_text_rev: None,
            cached_text: String::new(),
            scroll: SmoothScroll2D::default(),
        }
    }

    pub fn cached_text_str(&mut self) -> &str {
        let rev = self.buffer.revision();
        if self.cached_text_rev != Some(rev) {
            self.cached_text = self.buffer.text_string();
            self.cached_text_rev = Some(rev);
        }
        &self.cached_text
    }

    pub fn file_path(&self) -> Option<&str> {
        match &self.kind {
            TabKind::File { path } => Some(path.as_str()),
            TabKind::Welcome | TabKind::Untitled { .. } => None,
        }
    }

    pub fn is_welcome(&self) -> bool {
        matches!(self.kind, TabKind::Welcome)
    }

    pub fn is_dirty(&self) -> bool {
        !self.is_welcome() && self.buffer.is_dirty()
    }

    pub fn is_markdown(&self) -> bool {
        self.language == LanguageId::Markdown
    }

    pub fn to_persisted(&self) -> Option<PersistedTab> {
        self.file_path().map(|path| PersistedTab {
            path: path.to_owned(),
            is_preview: self.is_preview,
        })
    }
}

#[derive(Debug, Default)]
pub struct TabDragState {
    pub dragging_index: Option<usize>,
    pub drag_origin_x: f32,
    pub is_active: bool,
}

#[derive(Debug, Default)]
pub struct TabManager {
    pub tabs: Vec<OpenTab>,
    pub active_index: Option<usize>,
    pub next_untitled_number: usize,
    pub drag: TabDragState,
    pub tab_bar_scroll_x: f32,
}

impl TabManager {
    pub fn active_tab(&self) -> Option<&OpenTab> {
        self.active_index.and_then(|idx| self.tabs.get(idx))
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut OpenTab> {
        self.active_index.and_then(|idx| self.tabs.get_mut(idx))
    }

    pub fn find_by_path(&self, path: &str) -> Option<usize> {
        self.tabs
            .iter()
            .position(|tab| tab.file_path() == Some(path))
    }

    pub fn find_welcome(&self) -> Option<usize> {
        self.tabs.iter().position(OpenTab::is_welcome)
    }

    pub fn open_welcome(&mut self) -> usize {
        if let Some(existing) = self.find_welcome() {
            self.active_index = Some(existing);
            return existing;
        }
        self.tabs.push(OpenTab::welcome());
        let idx = self.tabs.len() - 1;
        self.active_index = Some(idx);
        idx
    }

    pub fn open_untitled(&mut self) -> usize {
        self.next_untitled_number += 1;
        let num = self.next_untitled_number;
        self.tabs.push(OpenTab::untitled(num));
        let idx = self.tabs.len() - 1;
        self.active_index = Some(idx);
        idx
    }

    pub fn open_file(&mut self, path: String, content: FileContent, pin: bool) -> usize {
        if let Some(existing_idx) = self.find_by_path(&path) {
            if pin {
                self.tabs[existing_idx].is_preview = false;
            }
            self.active_index = Some(existing_idx);
            return existing_idx;
        }

        if !pin
            && let Some(preview_idx) = self
                .tabs
                .iter()
                .position(|tab| tab.is_preview && !tab.is_dirty())
        {
            self.tabs[preview_idx] = OpenTab::from_file(path, content, true);
            self.active_index = Some(preview_idx);
            return preview_idx;
        }

        self.tabs.push(OpenTab::from_file(path, content, !pin));
        let idx = self.tabs.len() - 1;
        self.active_index = Some(idx);
        idx
    }

    pub fn pin_tab(&mut self, index: usize) {
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.is_preview = false;
        }
    }

    pub fn close_tab_at(&mut self, index: usize) -> Option<OpenTab> {
        if index >= self.tabs.len() {
            return None;
        }
        let removed = self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active_index = None;
        } else if let Some(active) = self.active_index {
            if active == index {
                self.active_index = Some(index.min(self.tabs.len() - 1));
            } else if active > index {
                self.active_index = Some(active - 1);
            }
        }
        Some(removed)
    }

    pub fn close_all(&mut self) {
        self.tabs.clear();
        self.active_index = None;
    }

    pub fn rename_path(&mut self, old_path: &str, new_path: &str) {
        for tab in &mut self.tabs {
            if let TabKind::File { path } = &mut tab.kind {
                if path == old_path {
                    *path = new_path.to_owned();
                    tab.id = new_path.to_owned();
                    let name = get_base_name(new_path);
                    let next_language = detect_language_from_file_name(&name);
                    if tab.language != next_language {
                        tab.language = next_language;
                        tab.highlight_cache = DocumentHighlightCache::default();
                        tab.galley_cache.reset();
                    }
                    tab.icon_kind = detect_file_icon_kind(&name);
                    tab.name = name;
                } else if path.starts_with(&format!("{old_path}/"))
                    || path.starts_with(&format!("{old_path}\\"))
                {
                    let suffix = &path[old_path.len()..];
                    let updated = format!("{new_path}{suffix}");
                    *path = updated.clone();
                    tab.id = updated;
                }
            }
        }
    }

    pub fn convert_untitled_to_file(&mut self, mut index: usize, path: String) -> usize {
        if let Some(dup_idx) = self
            .tabs
            .iter()
            .position(|tab| tab.id == path)
            .filter(|&dup| dup != index)
        {
            self.close_tab_at(dup_idx);
            if dup_idx < index {
                index -= 1;
            }
        }
        if let Some(tab) = self.tabs.get_mut(index) {
            let name = get_base_name(&path);
            let next_language = detect_language_from_file_name(&name);
            tab.id = path.clone();
            tab.kind = TabKind::File { path };
            if tab.language != next_language {
                tab.language = next_language;
                tab.highlight_cache = DocumentHighlightCache::default();
                tab.galley_cache.reset();
            }
            tab.icon_kind = detect_file_icon_kind(&name);
            tab.name = name;
            tab.is_preview = false;
            tab.buffer.mark_saved();
            self.active_index = Some(index);
        }
        index
    }

    pub fn remove_tabs_under_path(&mut self, target_path: &str) {
        let mut idx = 0usize;
        while idx < self.tabs.len() {
            let matches = self.tabs[idx].file_path().is_some_and(|p| {
                p == target_path
                    || p.starts_with(&format!("{target_path}/"))
                    || p.starts_with(&format!("{target_path}\\"))
            });
            if matches {
                self.close_tab_at(idx);
            } else {
                idx += 1;
            }
        }
    }

    pub fn update_drag_swap(&mut self, pointer_x: f32, tab_centers: &[f32]) {
        let Some(drag_idx) = self.drag.dragging_index else {
            return;
        };
        if !self.drag.is_active {
            if (pointer_x - self.drag.drag_origin_x).abs() >= TAB_DRAG_THRESHOLD {
                self.drag.is_active = true;
            } else {
                return;
            }
        }

        if drag_idx + 1 < tab_centers.len()
            && pointer_x > tab_centers[drag_idx + 1] + TAB_DRAG_THRESHOLD
        {
            self.tabs.swap(drag_idx, drag_idx + 1);
            self.drag.dragging_index = Some(drag_idx + 1);
            if self.active_index == Some(drag_idx) {
                self.active_index = Some(drag_idx + 1);
            } else if self.active_index == Some(drag_idx + 1) {
                self.active_index = Some(drag_idx);
            }
            return;
        }

        if drag_idx > 0
            && pointer_x < tab_centers[drag_idx - 1] - TAB_DRAG_THRESHOLD
        {
            self.tabs.swap(drag_idx, drag_idx - 1);
            self.drag.dragging_index = Some(drag_idx - 1);
            if self.active_index == Some(drag_idx) {
                self.active_index = Some(drag_idx - 1);
            } else if self.active_index == Some(drag_idx - 1) {
                self.active_index = Some(drag_idx);
            }
        }
    }

    pub fn end_drag(&mut self) {
        self.drag = TabDragState::default();
    }

    pub fn dirty_tab_indices(&self) -> Vec<usize> {
        self.tabs
            .iter()
            .enumerate()
            .filter_map(|(idx, tab)| tab.is_dirty().then_some(idx))
            .collect()
    }

    pub fn has_dirty_tabs(&self) -> bool {
        self.tabs.iter().any(OpenTab::is_dirty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_clean_preview_tab_and_pins_when_requested() {
        let mut mgr = TabManager::default();
        let file_a = FileContent {
            path: "/a.js".to_owned(),
            content: "const a = 1;".to_owned(),
            is_binary: false,
        };
        let file_b = FileContent {
            path: "/b.js".to_owned(),
            content: "const b = 2;".to_owned(),
            is_binary: false,
        };
        let idx_a = mgr.open_file("/a.js".to_owned(), file_a, false);
        assert_eq!(idx_a, 0);
        assert!(mgr.tabs[0].is_preview);

        let idx_b = mgr.open_file("/b.js".to_owned(), file_b.clone(), false);
        assert_eq!(idx_b, 0);
        assert_eq!(mgr.tabs.len(), 1);
        assert_eq!(mgr.tabs[0].name, "b.js");

        mgr.open_file("/b.js".to_owned(), file_b, true);
        assert!(!mgr.tabs[0].is_preview);
    }

    #[test]
    fn swaps_tabs_with_hysteresis_without_jitter() {
        let mut mgr = TabManager::default();
        mgr.open_untitled();
        mgr.open_untitled();
        let centers = [100.0, 220.0];
        mgr.drag = TabDragState {
            dragging_index: Some(0),
            drag_origin_x: 100.0,
            is_active: true,
        };
        mgr.update_drag_swap(224.0, &centers);
        assert_eq!(mgr.drag.dragging_index, Some(0));

        mgr.update_drag_swap(232.0, &centers);
        assert_eq!(mgr.drag.dragging_index, Some(1));
        assert_eq!(mgr.tabs[1].name, "Untitled-1");

        mgr.update_drag_swap(232.0, &centers);
        assert_eq!(mgr.drag.dragging_index, Some(1));
    }
}
