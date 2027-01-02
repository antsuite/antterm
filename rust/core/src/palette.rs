//! Acciones de la aplicación. El texto de búsqueda nunca se interpreta como una orden.
use crate::t;

fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| {
            Some(match c {
                'á' => 'a',
                'é' => 'e',
                'í' => 'i',
                'ó' => 'o',
                'ú' | 'ü' => 'u',
                'ñ' => 'n',
                '\u{300}'..='\u{36f}' => return None,
                '_' | ':' => ' ',
                c => c,
            })
        })
        .collect()
}

fn score(text: &str, word: &str) -> Option<usize> {
    if text.starts_with(word) {
        return Some(0);
    }
    if text.split_whitespace().any(|part| part.starts_with(word)) {
        return Some(1);
    }
    if text.contains(word) {
        return Some(2);
    }
    // Una abreviatura ha de mantener el orden, p. ej. «dva» en «Dividir abajo».
    if word.chars().count() < 3 {
        return None;
    }
    let mut chars = text.chars();
    word.chars().all(|c| chars.any(|x| x == c)).then_some(5)
}

pub fn commands(query: &str, pinned: bool) -> Vec<(&'static str, &'static str)> {
    let actions = [
        ("new_tab", t!("menu.new_tab")),
        ("new_window", t!("menu.new_window")),
        ("new_split:right", t!("menu.split_right")),
        ("new_split:down", t!("menu.split_down")),
        ("open_workspace", t!("workspace.open")),
        ("save_workspace", t!("workspace.save")),
        ("show_tasks", t!("menu.tasks")),
        ("show_history", t!("menu.history")),
        ("toggle_git_panel", t!("menu.git_panel")),
        ("start_search", t!("menu.find")),
        ("reopen_tab", t!("menu.reopen_tab")),
        ("reopen_session", t!("menu.reopen_session")),
        ("rename_tab", t!("menu.rename_tab")),
        (
            "toggle_tab_pin",
            if pinned {
                t!("tabs.unpin")
            } else {
                t!("tabs.pin")
            },
        ),
        ("new_tab_group", t!("menu.group_tab")),
        ("ungroup_tab", t!("tabs.leave_group")),
        ("tab_groups:manual", t!("menu.group_manual")),
        ("tab_groups:repository", t!("menu.group_repository")),
        ("next_tab", t!("menu.next_tab")),
        ("previous_tab", t!("menu.previous_tab")),
        ("goto_split:next", t!("menu.next_pane")),
        ("goto_split:previous", t!("menu.previous_pane")),
        ("goto_split:left", t!("menu.left_pane")),
        ("goto_split:right", t!("menu.right_pane")),
        ("goto_split:up", t!("menu.upper_pane")),
        ("goto_split:down", t!("menu.lower_pane")),
        ("equalize_splits", t!("menu.equalize")),
        ("toggle_split_zoom", t!("menu.zoom")),
        ("next_error", t!("menu.next_error")),
        ("previous_error", t!("menu.previous_error")),
        ("copy_to_clipboard", t!("menu.copy")),
        ("paste_from_clipboard", t!("menu.paste")),
        ("select_all", t!("menu.select_all")),
        ("increase_font_size", t!("menu.bigger")),
        ("decrease_font_size", t!("menu.smaller")),
        ("reset_font_size", t!("menu.actual_size")),
        ("scroll_to_top", t!("menu.top")),
        ("scroll_to_bottom", t!("menu.bottom")),
        ("scroll_page_up", t!("menu.page_up")),
        ("scroll_page_down", t!("menu.page_down")),
        ("toggle_fullscreen", t!("menu.full_screen")),
        ("check_updates", t!("menu.updates")),
        ("open_config", t!("menu.open_config")),
        ("reload_config", t!("menu.reload_config")),
        ("clear_screen", t!("menu.clear")),
        ("reset", t!("menu.reset")),
        ("close_surface", t!("menu.close_pane")),
        ("close_tab", t!("menu.close_tab")),
        ("close_window", t!("menu.close_window")),
    ];
    let query = fold(query.trim());
    let mut matches: Vec<_> = actions
        .into_iter()
        .filter_map(|(id, title)| {
            let (label, action) = (fold(title), fold(id));
            let mut rank = 0;
            for word in query.split_whitespace() {
                rank += [score(&label, word), score(&action, word)]
                    .into_iter()
                    .flatten()
                    .min()?;
            }
            Some((rank, (id, title)))
        })
        .collect();
    matches.sort_by_key(|m| m.0);
    matches.into_iter().map(|m| m.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, KeyTrigger};

    #[test]
    fn search() {
        assert_eq!(fold("PESTAÑA configuración"), "pestana configuracion");
        assert_eq!(score("dividir abajo", "dva"), Some(5));
        assert_eq!(commands("  SPLIT:right ", false)[0].0, "new_split:right");
        assert_eq!(commands("workspace save", false)[0].0, "save_workspace");
        assert!(commands("zzz999", false).is_empty());
        assert_ne!(
            commands("toggle_tab_pin", true),
            commands("toggle_tab_pin", false)
        );
    }

    #[test]
    fn actions_and_shortcuts() {
        let key = if cfg!(target_os = "macos") {
            "cmd+shift+p"
        } else {
            "ctrl+shift+p"
        };
        assert_eq!(
            Config::default().keybinds[&KeyTrigger::parse(key).unwrap()],
            "command_palette"
        );
        let mut seen = std::collections::HashSet::new();
        for (id, _) in commands("", false) {
            assert!(seen.insert(id));
            assert!(
                Config::parse(&format!("keybind = f5={id}"))
                    .errors
                    .is_empty(),
                "{id}"
            );
        }
        let c = Config::parse(&format!(
            "keybind = {key}=unbind\nkeybind = f5=command_palette"
        ));
        assert!(!c.keybinds.contains_key(&KeyTrigger::parse(key).unwrap()));
        assert_eq!(
            c.keybinds[&KeyTrigger::parse("f5").unwrap()],
            "command_palette"
        );
    }
}
