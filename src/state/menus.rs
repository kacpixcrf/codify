use crate::models::explorer::ContextTargetKind;

#[derive(Debug, Clone)]
pub struct ContextMenuState {
    pub target_kind: ContextTargetKind,
    pub target_path: Option<String>,
    pub target_name: Option<String>,
    pub is_dir: bool,
    pub position: egui::Pos2,
}

#[derive(Debug, Clone)]
pub struct EditorContextMenuState {
    pub position: egui::Pos2,
}

#[derive(Debug, Clone)]
pub struct TabContextMenuState {
    pub tab_index: usize,
    pub position: egui::Pos2,
}

#[derive(Debug, Default)]
pub struct MenuOverlayState {
    pub file_menu_open: bool,
    pub file_recent_submenu_open: bool,
    pub file_menu_anchor: Option<egui::Pos2>,
    pub file_menu_button_rect: Option<egui::Rect>,
    pub context_menu: Option<ContextMenuState>,
    pub editor_context_menu: Option<EditorContextMenuState>,
    pub tab_context_menu: Option<TabContextMenuState>,
}

impl MenuOverlayState {
    pub fn is_any_open(&self) -> bool {
        self.file_menu_open
            || self.context_menu.is_some()
            || self.editor_context_menu.is_some()
            || self.tab_context_menu.is_some()
    }

    pub fn close_menus(&mut self) {
        self.file_menu_open = false;
        self.file_recent_submenu_open = false;
        self.file_menu_button_rect = None;
        self.context_menu = None;
        self.editor_context_menu = None;
        self.tab_context_menu = None;
    }

    pub fn toggle_file_menu(&mut self, anchor: egui::Pos2) {
        let opening = !self.file_menu_open;
        self.close_menus();
        if opening {
            self.file_menu_open = true;
            self.file_menu_anchor = Some(anchor);
        }
    }

    pub fn open_context_menu(
        &mut self,
        target_kind: ContextTargetKind,
        target_path: Option<String>,
        target_name: Option<String>,
        is_dir: bool,
        position: egui::Pos2,
    ) {
        self.close_menus();
        self.context_menu = Some(ContextMenuState {
            target_kind,
            target_path,
            target_name,
            is_dir,
            position,
        });
    }

    pub fn open_editor_context_menu(&mut self, position: egui::Pos2) {
        self.close_menus();
        self.editor_context_menu = Some(EditorContextMenuState { position });
    }

    pub fn open_tab_context_menu(&mut self, tab_index: usize, position: egui::Pos2) {
        self.close_menus();
        self.tab_context_menu = Some(TabContextMenuState {
            tab_index,
            position,
        });
    }
}
