use crate::models::explorer::ActivityTab;
use crate::services::clipboard::read_clipboard_text;
use crate::state::workspace::WorkspaceState;
use crate::ui::actions::UiAction;
use crate::utils::path::get_parent_dir;
use egui::{Event, Key, Modifiers, RawInput};

fn is_cut_shortcut(modifiers: Modifiers, key: Key) -> bool {
    key == Key::Cut || (modifiers.command_only() && key == Key::X)
}

fn is_copy_shortcut(modifiers: Modifiers, key: Key) -> bool {
    key == Key::Copy
        || (modifiers.command_only() && key == Key::C)
        || (cfg!(target_os = "windows")
            && modifiers.ctrl
            && !modifiers.alt
            && !modifiers.shift
            && key == Key::Insert)
}

fn is_paste_shortcut(modifiers: Modifiers, key: Key) -> bool {
    key == Key::Paste
        || (modifiers.command_only() && key == Key::V)
        || (cfg!(target_os = "windows")
            && modifiers.shift
            && !modifiers.alt
            && !modifiers.ctrl
            && key == Key::Insert)
}

fn route_clipboard_events(
    events: &mut Vec<Event>,
    wants_keyboard: bool,
    mut read_clipboard: impl FnMut() -> Option<String>,
) {
    if !wants_keyboard {
        return;
    }

    let original = std::mem::take(events);
    events.reserve(original.len());
    for event in original {
        if let Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = event
        {
            if is_cut_shortcut(modifiers, key) {
                events.push(Event::Cut);
                continue;
            }
            if is_copy_shortcut(modifiers, key) {
                events.push(Event::Copy);
                continue;
            }
            if is_paste_shortcut(modifiers, key) {
                if let Some(contents) = read_clipboard() {
                    let normalized = contents.replace("\r\n", "\n");
                    if !normalized.is_empty() {
                        events.push(Event::Paste(normalized));
                    }
                }
                continue;
            }
        }
        events.push(event);
    }
}

pub fn route_clipboard_shortcuts(ctx: &egui::Context, raw_input: &mut RawInput) {
    let wants_keyboard = ctx.egui_wants_keyboard_input();
    route_clipboard_events(&mut raw_input.events, wants_keyboard, || {
        read_clipboard_text().ok()
    });
}

fn consume_exact(input: &mut egui::InputState, modifiers: Modifiers, key: Key) -> bool {
    if input.modifiers.alt != modifiers.alt
        || input.modifiers.shift != modifiers.shift
        || input.modifiers.command != modifiers.command
    {
        return false;
    }
    input.consume_key(modifiers, key)
}

pub fn dispatch_global_shortcuts(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    if state.modal.is_open() {
        return;
    }

    let text_input_focused = ctx.egui_wants_keyboard_input();
    let menu_open = state.menus.is_any_open();
    let inline_open = state.explorer.inline_input.is_some();

    ctx.input_mut(|input| {
        if consume_exact(input, Modifiers::ALT, Key::F4) {
            state.menus.close_menus();
            actions.push(UiAction::CloseWindow);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND, Key::Q) {
            state.menus.close_menus();
            actions.push(UiAction::ExitApp);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND | Modifiers::SHIFT, Key::N) {
            state.menus.close_menus();
            actions.push(UiAction::NewWindow);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND, Key::N) {
            state.menus.close_menus();
            actions.push(UiAction::NewTextFile);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND | Modifiers::SHIFT, Key::O) {
            state.menus.close_menus();
            actions.push(UiAction::RequestOpenFolder);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND, Key::O) {
            state.menus.close_menus();
            actions.push(UiAction::RequestOpenFile);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
            state.menus.close_menus();
            actions.push(UiAction::SaveAsActive);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND, Key::S) {
            state.menus.close_menus();
            actions.push(UiAction::SaveActive);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND | Modifiers::SHIFT, Key::W) {
            state.menus.close_menus();
            actions.push(UiAction::CloseFolder);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND, Key::W) {
            state.menus.close_menus();
            actions.push(UiAction::CloseActiveEditor);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND, Key::P) {
            state.menus.close_menus();
            actions.push(UiAction::OpenQuickOpen);
            return;
        }
        if !inline_open && consume_exact(input, Modifiers::COMMAND | Modifiers::SHIFT, Key::F) {
            state.menus.close_menus();
            actions.push(UiAction::OpenGlobalSearch);
            return;
        }
        if !inline_open && consume_exact(input, Modifiers::COMMAND, Key::G) {
            state.menus.close_menus();
            actions.push(UiAction::OpenGoToLine);
            return;
        }
        if consume_exact(input, Modifiers::ALT, Key::Z) {
            state.menus.close_menus();
            actions.push(UiAction::ToggleWordWrap);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab) {
            state.menus.close_menus();
            actions.push(UiAction::SwitchTabPrev);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND, Key::Tab) {
            state.menus.close_menus();
            actions.push(UiAction::SwitchTabNext);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND, Key::Plus)
            || consume_exact(input, Modifiers::COMMAND, Key::Equals)
            || consume_exact(input, Modifiers::COMMAND | Modifiers::SHIFT, Key::Equals)
        {
            state.menus.close_menus();
            actions.push(UiAction::ZoomIn);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND, Key::Minus) {
            state.menus.close_menus();
            actions.push(UiAction::ZoomOut);
            return;
        }
        if consume_exact(input, Modifiers::COMMAND, Key::Num0) {
            state.menus.close_menus();
            actions.push(UiAction::ZoomReset);
            return;
        }
        for (idx, key) in [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ]
        .into_iter()
        .enumerate()
        {
            if consume_exact(input, Modifiers::COMMAND, key) {
                state.menus.close_menus();
                actions.push(UiAction::SwitchTabIndex(idx));
                return;
            }
        }
        if !inline_open && consume_exact(input, Modifiers::COMMAND, Key::H) {
            state.menus.close_menus();
            state.open_find(true);
            return;
        }
        if !inline_open && consume_exact(input, Modifiers::COMMAND, Key::F) {
            state.menus.close_menus();
            state.open_find(false);
            return;
        }

        if menu_open && consume_exact(input, Modifiers::NONE, Key::Escape) {
            state.menus.close_menus();
            return;
        }

        if menu_open || inline_open {
            return;
        }

        if (state.agent.is_typing() || state.agent.is_running)
            && (consume_exact(input, Modifiers::NONE, Key::Escape)
                || consume_exact(input, Modifiers::COMMAND | Modifiers::ALT, Key::X))
        {
            actions.push(UiAction::AgentCancel);
            return;
        }

        if consume_exact(input, Modifiers::COMMAND | Modifiers::ALT, Key::A) {
            if state.agent.is_typing() {
                actions.push(UiAction::AgentTogglePauseTyping);
            } else {
                actions.push(UiAction::AgentSolveCursorQuestion);
            }
            return;
        }

        if !text_input_focused {
            if consume_exact(input, Modifiers::NONE, Key::F2) {
                state.handle_rename_shortcut();
                return;
            }
            if consume_exact(input, Modifiers::SHIFT, Key::Delete) {
                state.handle_delete_shortcut(true);
                return;
            }
            if consume_exact(input, Modifiers::NONE, Key::Delete) {
                state.handle_delete_shortcut(false);
                return;
            }
            if consume_exact(input, Modifiers::COMMAND, Key::Z) {
                state.undo_explorer_action();
                return;
            }
            if consume_exact(input, Modifiers::COMMAND | Modifiers::SHIFT | Modifiers::ALT, Key::C) {
                if let Some(selected) = state.explorer.selected_path.clone() {
                    actions.push(UiAction::CopyRelativePathToClipboard(selected));
                }
                return;
            }
            if consume_exact(input, Modifiers::COMMAND | Modifiers::ALT, Key::C) {
                if let Some(selected) = state.explorer.selected_path.clone() {
                    actions.push(UiAction::CopyPathToClipboard(selected));
                }
                return;
            }
            if consume_exact(input, Modifiers::COMMAND | Modifiers::ALT, Key::R) {
                if let Some(selected) = state.explorer.selected_path.clone() {
                    actions.push(UiAction::RevealInFileManager(selected));
                }
                return;
            }
            if consume_exact(input, Modifiers::NONE, Key::Escape)
                && state.explorer.clear_cut_clipboard()
            {
                return;
            }
            if state.sidebar_visible && state.activity_tab == ActivityTab::Explorer {
                if consume_exact(input, Modifiers::COMMAND, Key::A) {
                    state.explorer.select_all();
                    return;
                }
                if consume_exact(input, Modifiers::COMMAND, Key::X) {
                    let selected = state.explorer.effective_selection();
                    if !selected.is_empty() {
                        state.cut_paths_to_explorer_clipboard(selected);
                    }
                    return;
                }
                if consume_exact(input, Modifiers::COMMAND, Key::C) {
                    let selected = state.explorer.effective_selection();
                    if !selected.is_empty() {
                        state.copy_paths_to_explorer_clipboard(selected);
                    }
                    return;
                }
                if consume_exact(input, Modifiers::COMMAND, Key::V) {
                    let target_dir = state
                        .explorer
                        .selected_path
                        .as_ref()
                        .and_then(|selected| {
                            state
                                .explorer
                                .flattened_rows
                                .iter()
                                .find(|row| &row.path == selected)
                                .map(|row| {
                                    if row.is_dir {
                                        row.path.clone()
                                    } else {
                                        get_parent_dir(&row.path)
                                    }
                                })
                        })
                        .filter(|dir| !dir.is_empty())
                        .or_else(|| state.root_path().map(ToOwned::to_owned));
                    if let Some(dir) = target_dir {
                        state.paste_into_directory(&dir);
                    }
                }
            }
        } else if !state.find.is_open && consume_exact(input, Modifiers::NONE, Key::F2) {
            state.handle_rename_shortcut();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::agent_typing::{TypingPlanMeta, TypingSession};
    use crate::editor::buffer::EditorBuffer;
    use crate::models::agent::{AgentTypingConfig, TaskDifficulty};
    use crate::models::editor::LanguageId;
    use egui::{Event, RawInput};

    fn press_shortcut(
        ctx: &egui::Context,
        state: &mut WorkspaceState,
        modifiers: Modifiers,
        key: Key,
    ) -> Vec<UiAction> {
        let raw = RawInput {
            events: vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let mut actions = Vec::new();
        let mut out = ctx.run_ui(raw, |ui| {
            ui.ctx().input_mut(|input| input.modifiers = modifiers);
            dispatch_global_shortcuts(ui.ctx(), state, &mut actions);
        });
        out.textures_delta.clear();
        actions
    }

    #[test]
    fn ctrl_alt_a_toggles_pause_and_ctrl_alt_x_clears_typing() {
        let ctx = egui::Context::default();
        let mut state = WorkspaceState::default();
        let ctrl_alt = Modifiers::COMMAND | Modifiers::ALT;

        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl_alt, Key::A).as_slice(),
            [UiAction::AgentSolveCursorQuestion]
        ));

        let (req_id, _flag) = state.agent.begin_completion();
        assert!(state.agent.is_active_request(req_id));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl_alt, Key::X).as_slice(),
            [UiAction::AgentCancel]
        ));
        assert!(state.cancel_agent_activity());
        assert!(!state.agent.is_running);
        assert!(!state.agent.is_active_request(req_id));

        let mut buffer = EditorBuffer::empty();
        let session = TypingSession::start(
            &mut buffer,
            0,
            "let x = 1;",
            LanguageId::Javascript,
            &AgentTypingConfig::default(),
            true,
            TypingPlanMeta {
                tab_id: "tab".to_owned(),
                model_used: "m".to_owned(),
                fallback_from: None,
                difficulty: TaskDifficulty::Simple,
            },
        );
        state.agent.begin_typing(session);

        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl_alt, Key::A).as_slice(),
            [UiAction::AgentTogglePauseTyping]
        ));
        assert_eq!(state.toggle_pause_agent_typing(std::time::Instant::now()), Some(true));
        assert!(state.agent.is_typing_paused());
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl_alt, Key::A).as_slice(),
            [UiAction::AgentTogglePauseTyping]
        ));
        assert_eq!(state.toggle_pause_agent_typing(std::time::Instant::now()), Some(false));
        assert!(!state.agent.is_typing_paused());

        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl_alt, Key::X).as_slice(),
            [UiAction::AgentCancel]
        ));
    }

    #[test]
    fn explorer_shortcuts_copy_cut_and_escape_clears_cut_state() {
        let ctx = egui::Context::default();
        let mut state = WorkspaceState::default();
        state.explorer.select_single("/root/a.js".to_owned());
        state.explorer.toggle_select("/root/b.js".to_owned());

        let _ = press_shortcut(&ctx, &mut state, Modifiers::COMMAND, Key::C);
        assert_eq!(
            state
                .explorer
                .clipboard
                .as_ref()
                .map(|c| (c.mode, c.paths.len())),
            Some((crate::models::explorer::ExplorerClipboardMode::Copy, 2))
        );

        let _ = press_shortcut(&ctx, &mut state, Modifiers::COMMAND, Key::X);
        assert!(state.explorer.is_cut_path("/root/a.js"));
        assert!(state.explorer.is_cut_path("/root/b.js"));

        let _ = press_shortcut(&ctx, &mut state, Modifiers::NONE, Key::Escape);
        assert!(state.explorer.clipboard.is_none());
        assert!(!state.explorer.is_cut_path("/root/a.js"));

        state.explorer.nodes = vec![
            crate::models::explorer::TreeNode {
                name: "a.js".to_owned(),
                path: "/root/a.js".to_owned(),
                is_dir: false,
                is_expanded: false,
                is_loaded: false,
                children: Vec::new(),
            },
            crate::models::explorer::TreeNode {
                name: "dir".to_owned(),
                path: "/root/dir".to_owned(),
                is_dir: true,
                is_expanded: true,
                is_loaded: true,
                children: vec![crate::models::explorer::TreeNode {
                    name: "b.js".to_owned(),
                    path: "/root/dir/b.js".to_owned(),
                    is_dir: false,
                    is_expanded: false,
                    is_loaded: false,
                    children: Vec::new(),
                }],
            },
        ];
        state.explorer.rebuild_flattened_rows();
        state.explorer.clear_selection();

        state.activity_tab = ActivityTab::Agent;
        let _ = press_shortcut(&ctx, &mut state, Modifiers::COMMAND, Key::A);
        assert!(state.explorer.selected_paths.is_empty());

        state.explorer.select_single("/root/a.js".to_owned());
        state.explorer.clipboard = None;
        let _ = press_shortcut(&ctx, &mut state, Modifiers::COMMAND, Key::C);
        assert!(state.explorer.clipboard.is_none());
        let _ = press_shortcut(&ctx, &mut state, Modifiers::COMMAND, Key::X);
        assert!(state.explorer.clipboard.is_none());

        state.activity_tab = ActivityTab::Explorer;
        state.sidebar_visible = true;
        let _ = press_shortcut(&ctx, &mut state, Modifiers::COMMAND, Key::A);
        assert!(state.explorer.is_selected("/root/a.js"));
        assert!(state.explorer.is_selected("/root/dir"));
        assert!(state.explorer.is_selected("/root/dir/b.js"));
        assert_eq!(
            state.explorer.effective_selection(),
            vec!["/root/a.js", "/root/dir"]
        );
    }

    #[test]
    fn route_clipboard_events_respects_keyboard_focus() {
        let key_event = |modifiers, key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };

        let mut explorer_events = vec![
            key_event(Modifiers::COMMAND, Key::C),
            key_event(Modifiers::COMMAND, Key::X),
            key_event(Modifiers::COMMAND, Key::V),
            key_event(Modifiers::SHIFT, Key::Delete),
        ];
        let mut read_count = 0usize;
        route_clipboard_events(&mut explorer_events, false, || {
            read_count += 1;
            Some("hello\r\nworld".to_owned())
        });
        assert_eq!(read_count, 0);
        assert!(explorer_events.iter().all(|event| matches!(event, Event::Key { .. })));

        let mut editor_events = vec![
            key_event(Modifiers::COMMAND, Key::C),
            key_event(Modifiers::COMMAND, Key::X),
            key_event(Modifiers::COMMAND, Key::V),
            key_event(Modifiers::COMMAND | Modifiers::ALT, Key::C),
            key_event(Modifiers::SHIFT, Key::Delete),
        ];
        route_clipboard_events(&mut editor_events, true, || {
            read_count += 1;
            Some("hello\r\nworld".to_owned())
        });
        assert_eq!(read_count, 1);
        assert!(matches!(editor_events[0], Event::Copy));
        assert!(matches!(editor_events[1], Event::Cut));
        assert!(matches!(&editor_events[2], Event::Paste(text) if text == "hello\nworld"));
        assert!(matches!(
            editor_events[3],
            Event::Key {
                key: Key::C,
                ..
            }
        ));
        assert!(matches!(
            editor_events[4],
            Event::Key {
                key: Key::Delete,
                ..
            }
        ));

        let mut empty_paste_events = vec![key_event(Modifiers::COMMAND, Key::V)];
        route_clipboard_events(&mut empty_paste_events, true, || Some(String::new()));
        assert!(empty_paste_events.is_empty());
    }

    #[test]
    fn workspace_and_zoom_shortcuts_emit_expected_actions() {
        let ctx = egui::Context::default();
        let mut state = WorkspaceState::default();
        let ctrl = Modifiers::COMMAND;
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;

        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl, Key::P).as_slice(),
            [UiAction::OpenQuickOpen]
        ));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl_shift, Key::F).as_slice(),
            [UiAction::OpenGlobalSearch]
        ));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl, Key::G).as_slice(),
            [UiAction::OpenGoToLine]
        ));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, Modifiers::ALT, Key::Z).as_slice(),
            [UiAction::ToggleWordWrap]
        ));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl, Key::Tab).as_slice(),
            [UiAction::SwitchTabNext]
        ));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl_shift, Key::Tab).as_slice(),
            [UiAction::SwitchTabPrev]
        ));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl, Key::Num1).as_slice(),
            [UiAction::SwitchTabIndex(0)]
        ));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl, Key::Num9).as_slice(),
            [UiAction::SwitchTabIndex(8)]
        ));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl, Key::Equals).as_slice(),
            [UiAction::ZoomIn]
        ));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl_shift, Key::Equals).as_slice(),
            [UiAction::ZoomIn]
        ));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl, Key::Minus).as_slice(),
            [UiAction::ZoomOut]
        ));
        assert!(matches!(
            press_shortcut(&ctx, &mut state, ctrl, Key::Num0).as_slice(),
            [UiAction::ZoomReset]
        ));
    }
}
