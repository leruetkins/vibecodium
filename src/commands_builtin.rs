use std::sync::Arc;
use crate::commands::{Command, CommandRegistry};

/// Registers metadata for the application's built-in commands in the command registry.
pub fn register_builtin_commands(registry: &CommandRegistry) {
    // 1. Save the current note (Ctrl+S)
    registry.register(Command {
        id: "editor:save".into(),
        name: "Save current note".into(),
        owner: None,
        hotkey: Some("Ctrl+S".into()),
        icon: Some("save".into()),
        callback: Arc::new(|| {}),
    });

    // 1.1 Voice dictation (Ctrl+Shift+D)
    registry.register(Command {
        id: "editor:dictate".into(),
        name: "Dictate".into(),
        owner: None,
        hotkey: Some("Ctrl+Shift+D".into()),
        icon: Some("mic".into()),
        callback: Arc::new(|| {}),
    });

    // 1.2 Pause or resume the current dictation session.
    registry.register(Command {
        id: "dictation:pause".into(),
        name: "Pause or resume dictation".into(),
        owner: None,
        hotkey: None,
        icon: Some("pause".into()),
        callback: Arc::new(|| {}),
    });

    for (id, name, icon) in [
        ("dictation:source:microphone", "Dictation source: microphone", "mic"),
        ("dictation:source:system", "Dictation source: computer audio", "speaker"),
        ("dictation:source:both", "Dictation source: microphone and computer audio", "layers"),
    ] {
        registry.register(Command {
            id: id.into(),
            name: name.into(),
            owner: None,
            hotkey: None,
            icon: Some(icon.into()),
            callback: Arc::new(|| {}),
        });
    }

    // 2. New empty tab (Ctrl+N)
    registry.register(Command {
        id: "workspace:new-tab".into(),
        name: "New empty tab".into(),
        owner: None,
        hotkey: Some("Ctrl+N".into()),
        icon: Some("plus".into()),
        callback: Arc::new(|| {}),
    });

    // 3. Close the current tab (Ctrl+W)
    registry.register(Command {
        id: "workspace:close-tab".into(),
        name: "Close active tab".into(),
        owner: None,
        hotkey: Some("Ctrl+W".into()),
        icon: Some("close".into()),
        callback: Arc::new(|| {}),
    });

    // 4. Toggle the left sidebar (Ctrl+B)
    registry.register(Command {
        id: "view:toggle-left-sidebar".into(),
        name: "Toggle left sidebar".into(),
        owner: None,
        hotkey: Some("Ctrl+\\".into()),
        icon: Some("panel-left".into()),
        callback: Arc::new(|| {}),
    });

    // 5. Toggle the right sidebar
    registry.register(Command {
        id: "view:toggle-right-sidebar".into(),
        name: "Toggle right sidebar".into(),
        owner: None,
        hotkey: None,
        icon: Some("panel-right".into()),
        callback: Arc::new(|| {}),
    });

    // Toggle the vertical panel (Ribbon)
    registry.register(Command {
        id: "view:toggle-ribbon".into(),
        name: "Toggle vertical ribbon rail".into(),
        owner: None,
        hotkey: None,
        icon: None,
        callback: Arc::new(|| {}),
    });

    // 6. Toggle settings (Ctrl+,)
    registry.register(Command {
        id: "app:open-settings".into(),
        name: "Open settings".into(),
        owner: None,
        hotkey: Some("Ctrl+,".into()),
        icon: Some("settings".into()),
        callback: Arc::new(|| {}),
    });

    // 7. Toggle line wrapping (Word Wrap)
    registry.register(Command {
        id: "editor:toggle-word-wrap".into(),
        name: "Toggle word wrap".into(),
        owner: None,
        hotkey: None,
        icon: None,
        callback: Arc::new(|| {}),
    });

    // 8. Command palette (Ctrl+P)
    registry.register(Command {
        id: "app:open-command-palette".into(),
        name: "Open command palette".into(),
        owner: None,
        hotkey: Some("Ctrl+P".into()),
        icon: None,
        callback: Arc::new(|| {}),
    });

    // 9. Quick switcher menu / file search (Ctrl+O)
    registry.register(Command {
        id: "app:open-search-dialog".into(),
        name: "Quick switcher: Open search".into(),
        owner: None,
        hotkey: Some("Ctrl+O".into()),
        icon: Some("search".into()),
        callback: Arc::new(|| {}),
    });

    // 10. Split right (Ctrl+\)
    registry.register(Command {
        id: "workspace:split-right".into(),
        name: "Split right".into(),
        owner: None,
        hotkey: Some("Ctrl+\\".into()),
        icon: Some("split".into()),
        callback: Arc::new(|| {}),
    });

    // 11. Split down (Ctrl+Shift+\)
    registry.register(Command {
        id: "workspace:split-down".into(),
        name: "Split down".into(),
        owner: None,
        hotkey: Some("Ctrl+Shift+\\".into()),
        icon: Some("split-down".into()),
        callback: Arc::new(|| {}),
    });

    // 12. Export to PDF
    registry.register(Command {
        id: "app:export-pdf".into(),
        name: "Export to PDF".into(),
        owner: None,
        hotkey: None,
        icon: None,
        callback: Arc::new(|| {}),
    });

    // ─────────────────────────────────────────────────────────────────────────
    // Formatting Commands (Editor Toolbar & Keybindings)
    // ─────────────────────────────────────────────────────────────────────────

    registry.register(Command {
        id: "editor:undo".into(),
        name: "Undo".into(),
        owner: None,
        hotkey: Some("Ctrl+Z".into()),
        icon: Some("undo".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:redo".into(),
        name: "Redo".into(),
        owner: None,
        hotkey: Some("Ctrl+Y".into()),
        icon: Some("redo".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:clear-formatting".into(),
        name: "Clear formatting".into(),
        owner: None,
        hotkey: None,
        icon: Some("eraser".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:heading-1".into(),
        name: "Heading 1".into(),
        owner: None,
        hotkey: None,
        icon: Some("h1".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:heading-2".into(),
        name: "Heading 2".into(),
        owner: None,
        hotkey: None,
        icon: Some("h2".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:heading-3".into(),
        name: "Heading 3".into(),
        owner: None,
        hotkey: None,
        icon: Some("h3".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:heading-4".into(),
        name: "Heading 4".into(),
        owner: None,
        hotkey: None,
        icon: Some("h4".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:heading-5".into(),
        name: "Heading 5".into(),
        owner: None,
        hotkey: None,
        icon: Some("h5".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:heading-6".into(),
        name: "Heading 6".into(),
        owner: None,
        hotkey: None,
        icon: Some("h6".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:bold".into(),
        name: "Bold".into(),
        owner: None,
        hotkey: Some("Ctrl+B".into()),
        icon: Some("bold".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:italic".into(),
        name: "Italic".into(),
        owner: None,
        hotkey: Some("Ctrl+I".into()),
        icon: Some("italic".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:strikethrough".into(),
        name: "Strikethrough".into(),
        owner: None,
        hotkey: None,
        icon: Some("strikethrough".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:underline".into(),
        name: "Underline".into(),
        owner: None,
        hotkey: Some("Ctrl+U".into()),
        icon: Some("underline".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:highlight".into(),
        name: "Highlight".into(),
        owner: None,
        hotkey: None,
        icon: Some("highlighter".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:inline-code".into(),
        name: "Inline code".into(),
        owner: None,
        hotkey: None,
        icon: Some("code".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:code-block".into(),
        name: "Code block".into(),
        owner: None,
        hotkey: None,
        icon: Some("code-block".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:insert-callout".into(),
        name: "Insert callout".into(),
        owner: None,
        hotkey: None,
        icon: Some("comment".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:list-bullet".into(),
        name: "Bullet list".into(),
        owner: None,
        hotkey: None,
        icon: Some("list".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:list-numbered".into(),
        name: "Numbered list".into(),
        owner: None,
        hotkey: None,
        icon: Some("list-ordered".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:list-task".into(),
        name: "Task list".into(),
        owner: None,
        hotkey: None,
        icon: Some("check-circle".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:toggle-task".into(),
        name: "Toggle checkbox task".into(),
        owner: None,
        hotkey: None,
        icon: Some("check-circle".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:indent".into(),
        name: "Indent".into(),
        owner: None,
        hotkey: Some("Tab".into()),
        icon: Some("indent".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:outdent".into(),
        name: "Outdent".into(),
        owner: None,
        hotkey: Some("Shift+Tab".into()),
        icon: Some("outdent".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:insert-table".into(),
        name: "Insert table".into(),
        owner: None,
        hotkey: None,
        icon: Some("table".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:insert-image".into(),
        name: "Insert image…".into(),
        owner: None,
        hotkey: None,
        icon: Some("image".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:unused-attachments".into(),
        name: "Find unused attachments".into(),
        owner: None,
        hotkey: None,
        icon: Some("paperclip".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "note:export-md".into(),
        name: "Export note to Markdown zip".into(),
        owner: None,
        hotkey: None,
        icon: Some("download".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:attach-file".into(),
        name: "Attach file or link".into(),
        owner: None,
        hotkey: None,
        icon: Some("paperclip".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:align-left".into(),
        name: "Align left".into(),
        owner: None,
        hotkey: None,
        icon: Some("align-left".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:align-center".into(),
        name: "Align center".into(),
        owner: None,
        hotkey: None,
        icon: Some("align-center".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:align-right".into(),
        name: "Align right".into(),
        owner: None,
        hotkey: None,
        icon: Some("align-right".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:toggle-fullscreen".into(),
        name: "Toggle fullscreen".into(),
        owner: None,
        hotkey: Some("F11".into()),
        icon: Some("fullscreen".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:toggle-invisibles".into(),
        name: "Toggle non-printable characters".into(),
        owner: None,
        hotkey: None,
        icon: Some("pilcrow".into()),
        callback: Arc::new(|| {}),
    });

    // ─────────────────────────────────────────────────────────────────────────
    // School parsing (grammar markup `::s[...]`, `::p[...]`, …)
    // ─────────────────────────────────────────────────────────────────────────

    registry.register(Command {
        id: "editor:grammar-subject".into(),
        name: "Subject".into(),
        owner: None,
        hotkey: None,
        icon: Some("grammar-subject".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:grammar-predicate".into(),
        name: "Predicate".into(),
        owner: None,
        hotkey: None,
        icon: Some("grammar-predicate".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:grammar-definition".into(),
        name: "Definition".into(),
        owner: None,
        hotkey: None,
        icon: Some("grammar-definition".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:grammar-object".into(),
        name: "Object".into(),
        owner: None,
        hotkey: None,
        icon: Some("grammar-object".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:grammar-adverbial".into(),
        name: "Adverbial".into(),
        owner: None,
        hotkey: None,
        icon: Some("grammar-adverbial".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:grammar-address".into(),
        name: "Address".into(),
        owner: None,
        hotkey: None,
        icon: Some("grammar-address".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "editor:grammar-introductory".into(),
        name: "Introductory word".into(),
        owner: None,
        hotkey: None,
        icon: Some("grammar-introductory".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "graph:open".into(),
        name: "Open graph view".into(),
        owner: None,
        hotkey: Some("Ctrl+Shift+G".into()),
        icon: Some("graph".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "app:folder-hierarchy-build".into(),
        name: "Folder Hierarchy: Build hierarchy links".into(),
        owner: None,
        hotkey: None,
        icon: Some("layers".into()),
        callback: Arc::new(|| {}),
    });

    registry.register(Command {
        id: "app:folder-hierarchy-remove".into(),
        name: "Folder Hierarchy: Remove hierarchy links".into(),
        owner: None,
        hotkey: None,
        icon: Some("trash-2".into()),
        callback: Arc::new(|| {}),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builtin_commands_registration() {
        let registry = CommandRegistry::new();
        register_builtin_commands(&registry);

        let commands = registry.all();
        assert!(commands.len() >= 9);

        assert!(registry.search("save", "en").iter().any(|c| c.id == "editor:save"));
        assert!(registry.search("settings", "en").iter().any(|c| c.id == "app:open-settings"));
        assert!(registry.search("sidebar", "en").iter().any(|c| c.id == "view:toggle-left-sidebar"));
        assert!(registry.search("sidebar", "en").iter().any(|c| c.id == "view:toggle-right-sidebar"));
        assert!(registry.search("new tab", "en").iter().any(|c| c.id == "workspace:new-tab"));
        assert!(registry.search("palette", "en").iter().any(|c| c.id == "app:open-command-palette"));
        assert!(registry.search("switcher", "en").iter().any(|c| c.id == "app:open-search-dialog"));
        assert!(registry.search("pdf", "en").iter().any(|c| c.id == "app:export-pdf"));
        assert!(registry.search("bold", "en").iter().any(|c| c.id == "editor:bold"));
        assert!(registry.search("italic", "en").iter().any(|c| c.id == "editor:italic"));
        assert!(registry.search("undo", "en").iter().any(|c| c.id == "editor:undo"));
        assert!(registry.search("heading", "en").iter().any(|c| c.id == "editor:heading-1"));
        assert!(registry.search("table", "en").iter().any(|c| c.id == "editor:insert-table"));
        assert!(registry.search("invisibles", "en").iter().any(|c| c.id == "editor:toggle-invisibles"));
        assert!(registry.search("grammar", "en").iter().any(|c| c.id == "editor:grammar-subject"));
        assert!(registry.search("predicate", "en").iter().any(|c| c.id == "editor:grammar-predicate"));

        // The palette searches the interface language as well as English.
        assert!(registry.search("жирный", "ru").iter().any(|c| c.id == "editor:bold"));
        assert!(registry.search("подлежащее", "ru").iter().any(|c| c.id == "editor:grammar-subject"));
        assert!(registry.search("сказуемое", "ru").iter().any(|c| c.id == "editor:grammar-predicate"));
        assert!(registry.search("заголовок", "ru").iter().any(|c| c.id == "editor:heading-1"));
        assert!(registry.search("вкладку", "ru").iter().any(|c| c.id == "workspace:close-tab"));
        assert!(registry.search("bold", "ru").iter().any(|c| c.id == "editor:bold"));

        // Built-in commands are searchable by their palette number.
        let numbered_id = registry
            .numbers()
            .iter()
            .find(|(_, number)| **number == 14)
            .map(|(id, _)| id.clone())
            .expect("built-in command #14");
        assert!(registry.search("14", "en").iter().any(|c| c.id == numbered_id));
    }
}
