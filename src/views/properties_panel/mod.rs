//! Obsidian-style YAML frontmatter Properties block (`Свойства`).

mod render;
pub(crate) mod tags;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AppContext, Bounds, ClipboardItem, Context, Entity, KeyDownEvent, Pixels, Subscription,
    Window,
};

use crate::blink_manager::BlinkManager;
use crate::document_buffer::{DocumentBuffer, DocumentId};
use crate::markdown::{
    build_frontmatter_edit, parse_frontmatter_from_doc, parse_yaml_lines, serialize_frontmatter,
    short_note_name, FrontmatterBlock, NoteProperty, PropertyType, PropertyValue,
};
use crate::search::wiki::VaultTargets;
use crate::views::app_view::link_picker::{
    collect_link_picker_entries, format_link_target, LinkKind, LinkPickerItem,
    LINK_PICKER_MAX_ROWS, LINK_PICKER_WIDTH,
};
use crate::views::app_view::AppView;
use crate::views::tab_list::{TabEntry, TabListEvent, TabListPopup, ROW_HEIGHT};
use crate::views::text_input::TextInput;

const TAG_PICKER_WIDTH: f32 = 260.0;
const KEY_PICKER_WIDTH: f32 = 220.0;

/// Element-id tag of the properties block rendered inside the right sidebar.
///
/// Leaf panels use the low 64 bits of their leaf id; this sentinel keeps the
/// sidebar instance (and its measured height) out of every leaf's namespace.
pub(crate) const PROPERTIES_SIDEBAR_LID_TAG: u64 = u64::MAX;

/// Height of the left-aligned `Properties >` entry point that replaces the block
/// in the note while the properties live in the right sidebar. Read by the renderer
/// and by the editor's vertical-grid estimate, so both stay in sync.
pub(crate) const PROPERTIES_HINT_H: f32 = 32.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropertyEditTarget {
    NewPropertyKey,
    KeyName { prop_idx: usize },
    ScalarValue { prop_idx: usize },
    ListAddItem { prop_idx: usize },
}

pub struct PropertyEditSession {
    pub doc_id: DocumentId,
    pub target: PropertyEditTarget,
    pub prop_type: PropertyType,
    pub type_explicit: bool,
    pub input: TextInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyMenuTarget {
    Existing { doc_id: DocumentId, prop_idx: usize },
    NewProperty { doc_id: DocumentId },
}

#[derive(Debug, Clone)]
pub struct PropertyMenuState {
    pub target: PropertyMenuTarget,
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub type_submenu_open: bool,
}

pub(crate) enum PropertySuggestKind {
    Links {
        current_folder: String,
        items: Vec<LinkPickerItem>,
    },
    Tags {
        tags: Vec<String>,
    },
    NewPropertyKey {
        items: Vec<(String, PropertyType)>,
    },
}

pub(crate) struct PropertySuggestState {
    pub doc_id: DocumentId,
    pub prop_idx: Option<usize>,
    pub kind: PropertySuggestKind,
    pub popup: Entity<TabListPopup>,
    pub _subscription: Subscription,
    pub anchor_pos: (f32, f32),
}

/// Identifies the properties-panel link whose tooltip is showing, so a stale
/// hover-out from a neighbouring pill cannot clear the current tooltip.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct PropertyLinkTooltipKey {
    pub doc_id: DocumentId,
    pub prop_idx: usize,
    pub item_idx: Option<usize>,
}

/// Cursor-anchored tooltip with the resolved path of a hovered link.
pub(crate) struct PropertyLinkTooltipState {
    pub key: PropertyLinkTooltipKey,
    pub text: String,
    pub x: f32,
    pub y: f32,
}

pub struct PropertiesUiState {
    pub doc_cache: RefCell<Option<(DocumentId, u64, Option<FrontmatterBlock>)>>,
    pub(crate) targets_cache: RefCell<Option<(u64, VaultTargets)>>,
    pub panel_heights: RefCell<HashMap<u64, f32>>,
    pub row_bounds: RefCell<HashMap<(DocumentId, usize), Bounds<Pixels>>>,
    pub new_row_bounds: RefCell<Option<Bounds<Pixels>>>,
    pub live_input_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub live_caret_x: Rc<Cell<f32>>,
    pub collapsed_docs: HashSet<DocumentId>,
    pub editing: Option<PropertyEditSession>,
    pub menu: Option<PropertyMenuState>,
    pub(crate) suggest: Option<PropertySuggestState>,
    pub(crate) link_tooltip: Option<PropertyLinkTooltipState>,
    pub blink: BlinkManager,
}

impl Default for PropertiesUiState {
    fn default() -> Self {
        Self {
            doc_cache: RefCell::new(None),
            targets_cache: RefCell::new(None),
            panel_heights: RefCell::new(HashMap::new()),
            row_bounds: RefCell::new(HashMap::new()),
            new_row_bounds: RefCell::new(None),
            live_input_bounds: Rc::new(Cell::new(None)),
            live_caret_x: Rc::new(Cell::new(0.0)),
            collapsed_docs: HashSet::new(),
            editing: None,
            menu: None,
            suggest: None,
            link_tooltip: None,
            blink: BlinkManager::new(),
        }
    }
}

/// Resolves a properties-panel link target to the full vault-relative path
/// shown in its hover tooltip. Falls back to the cleaned target when the vault
/// index does not know it.
fn resolve_property_link_display(
    targets: Option<&VaultTargets>,
    source_rel: &str,
    target: &str,
) -> String {
    // Links may be percent-encoded and carry a `#heading` fragment; the vault
    // index only knows plain paths.
    let decoded = crate::markdown::percent_decode(target);
    let cleaned = crate::markdown::clean_link_url(&decoded);
    let path_part = cleaned.split('#').next().unwrap_or(cleaned.as_str());
    if let Some(resolved) = targets.and_then(|targets| targets.resolve(source_rel, path_part)) {
        return resolved;
    }
    if cleaned.is_empty() {
        target.trim_start_matches("./").to_string()
    } else {
        cleaned
    }
}

fn infer_type_for_new_key(key: &str, selected: PropertyType, type_explicit: bool) -> PropertyType {
    if type_explicit {
        return selected;
    }
    let lower = key.trim().to_lowercase();
    if lower == "tags" || lower == "tag" {
        PropertyType::Tags
    } else if lower == "aliases" || lower == "alias" {
        PropertyType::Aliases
    } else if lower == "cssclasses"
        || lower == "cssclass"
        || (selected == PropertyType::Text
            && matches!(lower.as_str(), "ссылки" | "ссылка" | "links" | "link"))
    {
        PropertyType::Multitext
    } else {
        selected
    }
}

fn default_date_text(kind: PropertyType) -> Option<String> {
    let now =
        time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    match kind {
        PropertyType::Date => Some(format!(
            "{:04}-{:02}-{:02}",
            now.year(),
            now.month() as u8,
            now.day()
        )),
        PropertyType::Datetime => Some(format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}",
            now.year(),
            now.month() as u8,
            now.day(),
            now.hour(),
            now.minute()
        )),
        _ => None,
    }
}

pub(crate) fn unique_property_key(existing: &[NoteProperty], requested: &str) -> String {
    let base = requested.trim();
    if !existing.iter().any(|p| p.key.eq_ignore_ascii_case(base)) {
        return base.to_string();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base} {n}");
        if !existing
            .iter()
            .any(|p| p.key.eq_ignore_ascii_case(&candidate))
        {
            return candidate;
        }
        n += 1;
    }
}

pub(crate) fn apply_add_list_item(prop: &mut NoteProperty, raw_item: &str) -> bool {
    let mut item = raw_item.trim().to_string();
    if prop.prop_type == PropertyType::Tags {
        item = item.trim_start_matches('#').trim().to_string();
    }
    if item.is_empty() {
        return false;
    }
    match &mut prop.value {
        PropertyValue::List(items) => {
            if !items.iter().any(|existing| existing == &item) {
                items.push(item);
                true
            } else {
                false
            }
        }
        _ => {
            prop.prop_type = if prop.prop_type.is_list() {
                prop.prop_type
            } else {
                PropertyType::Multitext
            };
            prop.value = PropertyValue::List(vec![item]);
            true
        }
    }
}

impl AppView {
    pub(crate) fn properties_blink_ref(this: &mut Self) -> &mut BlinkManager {
        &mut this.properties_state.blink
    }

    pub(crate) fn cached_frontmatter(&self, doc: &DocumentBuffer) -> Option<FrontmatterBlock> {
        let mut cache = self.properties_state.doc_cache.borrow_mut();
        if let Some((cached_id, cached_ver, ref block)) = *cache {
            if cached_id == doc.id && cached_ver == doc.version {
                return block.clone();
            }
        }
        let parsed = parse_frontmatter_from_doc(doc);
        *cache = Some((doc.id, doc.version, parsed.clone()));
        parsed
    }

    pub(crate) fn wiki_target_exists_cached(&self, target: &str) -> bool {
        let rev = self.state.wiki_index.revision();
        let mut cache = self.properties_state.targets_cache.borrow_mut();
        let needs_refresh = match &*cache {
            Some((cached_rev, _)) => *cached_rev != rev,
            None => true,
        };
        if needs_refresh {
            let targets = self.state.wiki_index.vault_targets();
            *cache = Some((rev, targets));
        }
        let source_rel = self
            .state
            .active_document()
            .zip(self.state.workspace_path.as_deref())
            .and_then(|(doc, root)| doc.path.strip_prefix(root).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        if let Some((_, ref targets)) = *cache {
            if targets.resolve(&source_rel, target).is_some() {
                return true;
            }
        }
        self.link_target_exists(target)
    }

    /// Resolved vault-relative path of a link target, shown in the hover
    /// tooltip of properties-panel links. Falls back to the cleaned target when
    /// it cannot be resolved.
    pub(crate) fn property_wiki_link_path(&self, target: &str) -> String {
        let rev = self.state.wiki_index.revision();
        let mut cache = self.properties_state.targets_cache.borrow_mut();
        let needs_refresh = match &*cache {
            Some((cached_rev, _)) => *cached_rev != rev,
            None => true,
        };
        if needs_refresh {
            let targets = self.state.wiki_index.vault_targets();
            *cache = Some((rev, targets));
        }
        let source_rel = self
            .state
            .active_document()
            .zip(self.state.workspace_path.as_deref())
            .and_then(|(doc, root)| doc.path.strip_prefix(root).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        match cache.as_ref() {
            Some((_, targets)) => {
                resolve_property_link_display(Some(targets), &source_rel, target)
            }
            None => resolve_property_link_display(None, &source_rel, target),
        }
    }

    pub(crate) fn properties_panel_height_for_leaf(
        &self,
        leaf_id: Option<crate::workspace::LeafId>,
    ) -> f32 {
        if self.source_mode {
            return 0.0;
        }
        let leaf_doc_id = leaf_id
            .and_then(|lid| self.state.leaves.get(&lid))
            .and_then(|leaf| leaf.active_tab())
            .and_then(|tab| match &tab.content {
                crate::workspace::TabContent::Document { id } => Some(*id),
                _ => None,
            });
        let has_properties = leaf_doc_id
            .and_then(|id| self.state.documents.get(&id))
            .is_some_and(|doc| {
                self.cached_frontmatter(doc)
                    .is_some_and(|block| !block.properties.is_empty())
            });
        let sidebar_mode = self.config.editor.properties_position.is_sidebar();
        let props_in_sidebar =
            leaf_doc_id.is_some_and(|id| self.properties_panel_in_sidebar(id));
        // Sidebar mode keeps the entry point in the note even while the panel is
        // open, and a temporary move does the same — but only while the note has
        // properties to show; otherwise the row is not rendered at all.
        if has_properties && (sidebar_mode || props_in_sidebar) {
            return PROPERTIES_HINT_H;
        }
        if sidebar_mode || props_in_sidebar {
            return 0.0;
        }
        let lid_tag: u64 = leaf_id
            .map(|l| (l.0.as_u128() & 0xFFFF_FFFF_FFFF_FFFF) as u64)
            .unwrap_or(0);
        self.properties_state
            .panel_heights
            .borrow()
            .get(&lid_tag)
            .copied()
            .unwrap_or(0.0)
    }

    /// Whether the right sidebar currently renders this document's properties.
    ///
    /// The editor hides its inline properties block in that case, so the same
    /// frontmatter is not drawn twice.
    pub(crate) fn properties_panel_in_sidebar(&self, doc_id: DocumentId) -> bool {
        !self.right_sidebar_collapsed
            && self.outline.open
            && self.outline.panel == crate::views::right_sidebar::RightSidebarPanel::Properties
            && self.state.active_document().is_some_and(|doc| doc.id == doc_id)
    }

    pub fn close_property_menu(&mut self, cx: &mut Context<Self>) {
        if self.properties_state.menu.take().is_some() {
            cx.notify();
        }
    }

    pub fn close_property_suggest(&mut self, cx: &mut Context<Self>) {
        if self.properties_state.suggest.take().is_some() {
            cx.notify();
        }
    }

    pub fn toggle_properties_collapsed(&mut self, doc_id: DocumentId, cx: &mut Context<Self>) {
        if self.properties_state.collapsed_docs.contains(&doc_id) {
            self.properties_state.collapsed_docs.remove(&doc_id);
        } else {
            self.properties_state.collapsed_docs.insert(doc_id);
            if self
                .properties_state
                .editing
                .as_ref()
                .is_some_and(|e| {
                    e.doc_id == doc_id && e.target != PropertyEditTarget::NewPropertyKey
                })
            {
                self.properties_state.editing = None;
            }
            self.properties_state.suggest = None;
        }
        self.properties_state.menu = None;
        cx.notify();
    }

    fn apply_properties_to_active_doc(
        &mut self,
        expected_doc_id: DocumentId,
        properties: &[NoteProperty],
        cx: &mut Context<Self>,
    ) {
        let Some((view, doc)) = self.state.active_view_and_doc_mut() else {
            return;
        };
        if doc.id != expected_doc_id {
            return;
        }
        let had_frontmatter = parse_frontmatter_from_doc(doc).is_some();
        let (range, replacement) = build_frontmatter_edit(doc, properties);
        if range.is_empty() && replacement.is_empty() {
            return;
        }
        let range_start = range.start;
        let range_end = range.end;
        let repl_len = replacement.len();
        let old_cursor = view.cursor_offset.min(doc.len());
        let new_cursor = if old_cursor >= range_end {
            old_cursor - (range_end - range_start) + repl_len
        } else if !had_frontmatter && !self.source_mode {
            repl_len
        } else {
            old_cursor.min(range_start + repl_len)
        };
        let (_, note_edit, edit_event) = view.replace_range(doc, range, replacement, new_cursor);
        view.visual_cache_dirty = true;
        self.state.dispatch_edit_event(&edit_event, &note_edit);
        self.properties_state.doc_cache.borrow_mut().take();
        self.schedule_auto_save(cx);
        cx.notify();
    }

    fn mutate_active_properties(
        &mut self,
        expected_doc_id: DocumentId,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Vec<NoteProperty>) -> bool,
    ) {
        let Some(doc) = self.state.active_document() else {
            return;
        };
        if doc.id != expected_doc_id {
            return;
        }
        let mut props = self
            .cached_frontmatter(doc)
            .map(|b| b.properties)
            .unwrap_or_default();
        if !f(&mut props) {
            return;
        }
        self.apply_properties_to_active_doc(expected_doc_id, &props, cx);
    }

    fn reset_suggest_anchor(&mut self) {
        self.properties_state.live_input_bounds.set(None);
        self.properties_state.live_caret_x.set(0.0);
    }

    fn activate_property_blink(&mut self, cx: &mut Context<Self>) {
        self.properties_state
            .blink
            .enable_view(Self::properties_blink_ref, cx);
        self.properties_state
            .blink
            .pause_and_show_view(Self::properties_blink_ref, cx);
    }

    pub fn start_adding_property(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.state.active_document() else {
            return;
        };
        let doc_id = doc.id;
        self.properties_state.collapsed_docs.remove(&doc_id);
        self.properties_state.menu = None;
        self.properties_state.suggest = None;
        self.reset_suggest_anchor();

        let focus = cx.focus_handle();
        let input = TextInput::new(focus.clone());
        self.activate_property_blink(cx);
        window.focus(&focus);

        self.properties_state.editing = Some(PropertyEditSession {
            doc_id,
            target: PropertyEditTarget::NewPropertyKey,
            prop_type: PropertyType::Text,
            type_explicit: false,
            input,
        });
        self.open_new_property_key_suggest(doc_id, window, cx);
        cx.notify();
    }

    fn build_property_suggest_entries(
        &self,
        doc_id: DocumentId,
        prop_idx: usize,
        prop_type: PropertyType,
        folder_filter: &str,
    ) -> (PropertySuggestKind, Vec<TabEntry>, f32, String) {
        if prop_type == PropertyType::Tags {
            let existing: HashSet<String> = self
                .state
                .active_document()
                .filter(|d| d.id == doc_id)
                .and_then(|d| self.cached_frontmatter(d))
                .and_then(|b| b.properties.get(prop_idx).cloned())
                .map(|p| match p.value {
                    PropertyValue::List(items) => items
                        .into_iter()
                        .map(|t| t.trim_start_matches('#').to_lowercase())
                        .collect(),
                    _ => HashSet::new(),
                })
                .unwrap_or_default();

            let tags: Vec<String> =
                tags::collect_vault_tags(&self.state.file_tree, &self.state.documents)
                    .into_iter()
                    .filter(|t| !existing.contains(&t.to_lowercase()))
                    .collect();
            let entries: Vec<TabEntry> = tags
                .iter()
                .enumerate()
                .map(|(id, tag)| TabEntry {
                    id,
                    title: tag.clone().into(),
                    subtitle: None,
                    icon: crate::icons::ICON_TAGS,
                    font_family: None,
                    dot_color: None,
                    trailing_icon: None,
                })
                .collect();
            return (
                PropertySuggestKind::Tags { tags },
                entries,
                TAG_PICKER_WIDTH,
                self.t("app.properties.add_tag_entry"),
            );
        }

        let workspace_root = self.state.vault.as_ref().map(|v| v.root.as_path());
        let up_label = self.t("editor.link_picker.all_folders");
        let folder_badge = self.t("editor.link_picker.folder");
        let (items, entries) = collect_link_picker_entries(
            &self.state.file_tree,
            workspace_root,
            folder_filter,
            &up_label,
            &folder_badge,
        );
        (
            PropertySuggestKind::Links {
                current_folder: folder_filter.to_string(),
                items,
            },
            entries,
            LINK_PICKER_WIDTH,
            self.t("app.properties.add_value_entry"),
        )
    }

    fn install_property_suggest_popup(
        &mut self,
        doc_id: DocumentId,
        prop_idx: Option<usize>,
        kind: PropertySuggestKind,
        entries: Vec<TabEntry>,
        width: f32,
        custom_label: Option<String>,
        show_icons: bool,
        anchor_pos: (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let no_matches = self.t("editor.link_picker.no_matches");
        let theme = self.theme.clone();
        let popup = cx.new(|cx| {
            let mut p = TabListPopup::new(
                entries,
                None,
                theme,
                None,
                Some(gpui::px(ROW_HEIGHT * LINK_PICKER_MAX_ROWS as f32)),
                Some(50.0),
                cx,
            )
            .with_width(gpui::px(width))
            .with_external_filter()
            .with_no_matches_label(no_matches);
            if let Some(label) = custom_label {
                p = p.with_custom_entry(label);
            }
            if !show_icons {
                p = p.without_icons();
            }
            p
        });

        let subscription = cx.subscribe_in(
            &popup,
            window,
            |this, _popup, event: &TabListEvent, window, cx| match event {
                TabListEvent::Activate(id) => {
                    this.apply_property_suggest_choice(*id, window, cx);
                }
                TabListEvent::Dismiss => {
                    let inside_active = this
                        .properties_state
                        .suggest
                        .as_ref()
                        .and_then(|s| match s.prop_idx {
                            Some(idx) => this
                                .properties_state
                                .row_bounds
                                .borrow()
                                .get(&(s.doc_id, idx))
                                .copied(),
                            None => *this.properties_state.new_row_bounds.borrow(),
                        })
                        .is_some_and(|b| b.contains(&window.mouse_position()));
                    if !inside_active {
                        this.properties_state.suggest = None;
                        this.commit_active_property_edit(cx);
                        cx.notify();
                    }
                }
                TabListEvent::FoldTabs
                | TabListEvent::BookmarkTabs
                | TabListEvent::CloseAllTabs => {}
            },
        );

        self.properties_state.suggest = Some(PropertySuggestState {
            doc_id,
            prop_idx,
            kind,
            popup,
            _subscription: subscription,
            anchor_pos,
        });
    }

    fn open_new_property_key_suggest(
        &mut self,
        doc_id: DocumentId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let exclude: HashSet<String> = self
            .state
            .active_document()
            .filter(|d| d.id == doc_id)
            .and_then(|d| self.cached_frontmatter(d))
            .map(|b| {
                b.properties
                    .into_iter()
                    .map(|p| p.key.to_lowercase())
                    .collect()
            })
            .unwrap_or_default();

        let workspace_root = self.state.vault.as_ref().map(|v| v.root.as_path());
        let items = tags::collect_vault_properties(
            &self.state.file_tree,
            &self.state.documents,
            workspace_root,
            &exclude,
        );
        let entries: Vec<TabEntry> = items
            .iter()
            .enumerate()
            .map(|(id, (key, kind))| TabEntry {
                id,
                title: key.clone().into(),
                subtitle: None,
                icon: kind.icon_path(),
                font_family: None,
                dot_color: None,
                trailing_icon: None,
            })
            .collect();

        let anchor_pos = (*self.properties_state.new_row_bounds.borrow())
            .map(|b| (f32::from(b.origin.x), f32::from(b.origin.y + b.size.height) + 4.0))
            .unwrap_or_else(|| {
                let p = window.mouse_position();
                (f32::from(p.x), f32::from(p.y) + 16.0)
            });

        self.install_property_suggest_popup(
            doc_id,
            None,
            PropertySuggestKind::NewPropertyKey { items },
            entries,
            KEY_PICKER_WIDTH,
            None,
            true,
            anchor_pos,
            window,
            cx,
        );
    }

    fn open_property_suggest(
        &mut self,
        doc_id: DocumentId,
        prop_idx: usize,
        prop_type: PropertyType,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !prop_type.is_list() {
            self.properties_state.suggest = None;
            return;
        }
        let anchor_pos = self
            .properties_state
            .row_bounds
            .borrow()
            .get(&(doc_id, prop_idx))
            .map(|b| (f32::from(b.origin.x), f32::from(b.origin.y + b.size.height) + 4.0))
            .unwrap_or_else(|| {
                let p = window.mouse_position();
                (f32::from(p.x), f32::from(p.y) + 16.0)
            });

        let (kind, entries, width, custom_label) =
            self.build_property_suggest_entries(doc_id, prop_idx, prop_type, "");
        self.install_property_suggest_popup(
            doc_id,
            Some(prop_idx),
            kind,
            entries,
            width,
            Some(custom_label),
            prop_type != PropertyType::Tags,
            anchor_pos,
            window,
            cx,
        );
    }

    fn format_property_note_link(
        &self,
        doc_id: DocumentId,
        prop_idx: usize,
        rel_path: &str,
    ) -> String {
        let uses_wikilinks = self
            .state
            .active_document()
            .filter(|d| d.id == doc_id)
            .and_then(|d| self.cached_frontmatter(d))
            .and_then(|b| b.properties.get(prop_idx).cloned())
            .is_some_and(|prop| match prop.value {
                PropertyValue::List(items) => items.iter().any(|s| s.trim().starts_with("[[")),
                _ => false,
            });
        if uses_wikilinks {
            let target = format_link_target(LinkKind::Wiki, rel_path, false);
            return format!("[[{target}]]");
        }
        let source_rel = self
            .state
            .active_document()
            .filter(|d| d.id == doc_id)
            .zip(self.state.workspace_path.as_deref())
            .and_then(|(doc, root)| doc.path.strip_prefix(root).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let target = if source_rel.is_empty() {
            rel_path.to_string()
        } else {
            crate::search::wiki::relative_link_between(&source_rel, rel_path, true)
        };
        let label = short_note_name(rel_path);
        format!("[{label}]({target})")
    }

    fn begin_editing_created_property(
        &mut self,
        doc_id: DocumentId,
        created_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_list_and_check = self
            .state
            .active_document()
            .filter(|d| d.id == doc_id)
            .and_then(|doc| self.cached_frontmatter(doc))
            .and_then(|b| {
                b.properties
                    .get(created_idx)
                    .map(|p| (p.prop_type.is_list(), p.prop_type == PropertyType::Checkbox))
            })
            .unwrap_or((false, false));
        if is_list_and_check.1 {
            window.focus(&self.focus_handle);
            cx.notify();
        } else {
            let next_target = if is_list_and_check.0 {
                PropertyEditTarget::ListAddItem {
                    prop_idx: created_idx,
                }
            } else {
                PropertyEditTarget::ScalarValue {
                    prop_idx: created_idx,
                }
            };
            self.start_editing_property(doc_id, next_target, window, cx);
        }
    }

    pub(crate) fn apply_property_suggest_choice(
        &mut self,
        choice_idx: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        enum ChoiceAction {
            FolderDrill(DocumentId, usize, String),
            AddItem(DocumentId, usize, PropertyType, String),
            CreateProperty(DocumentId, String, PropertyType),
        }

        let action = {
            let Some(suggest) = self.properties_state.suggest.as_ref() else {
                return;
            };
            let doc_id = suggest.doc_id;
            let editing_snap = self
                .properties_state
                .editing
                .as_ref()
                .map(|s| (s.input.text.clone(), s.prop_type, s.type_explicit));
            let typed = editing_snap
                .as_ref()
                .map(|(t, _, _)| t.clone())
                .unwrap_or_default();

            match &suggest.kind {
                PropertySuggestKind::NewPropertyKey { items } => {
                    let Some((chosen_key, chosen_type)) = items.get(choice_idx) else {
                        return;
                    };
                    let final_type = match editing_snap {
                        Some((_, explicit_type, true)) => explicit_type,
                        _ => *chosen_type,
                    };
                    ChoiceAction::CreateProperty(doc_id, chosen_key.clone(), final_type)
                }
                PropertySuggestKind::Tags { tags } => {
                    let Some(prop_idx) = suggest.prop_idx else {
                        return;
                    };
                    let chosen_tag = tags.get(choice_idx).cloned().unwrap_or(typed);
                    ChoiceAction::AddItem(doc_id, prop_idx, PropertyType::Tags, chosen_tag)
                }
                PropertySuggestKind::Links { items, .. } => {
                    let Some(prop_idx) = suggest.prop_idx else {
                        return;
                    };
                    if let Some(item) = items.get(choice_idx) {
                        match item {
                            LinkPickerItem::FolderFilter { folder_rel } => {
                                ChoiceAction::FolderDrill(doc_id, prop_idx, folder_rel.clone())
                            }
                            LinkPickerItem::File { rel_path } => {
                                let formatted =
                                    self.format_property_note_link(doc_id, prop_idx, rel_path);
                                ChoiceAction::AddItem(
                                    doc_id,
                                    prop_idx,
                                    PropertyType::Multitext,
                                    formatted,
                                )
                            }
                        }
                    } else {
                        ChoiceAction::AddItem(doc_id, prop_idx, PropertyType::Multitext, typed)
                    }
                }
            }
        };

        match action {
            ChoiceAction::CreateProperty(doc_id, key_name, prop_type) => {
                self.properties_state.suggest = None;
                self.properties_state.editing = None;
                self.properties_state.blink.disable_view(cx);
                self.reset_suggest_anchor();
                let mut created_idx = 0usize;
                self.mutate_active_properties(doc_id, cx, |props| {
                    let key = unique_property_key(props, &key_name);
                    created_idx = props.len();
                    props.push(NoteProperty {
                        key,
                        prop_type,
                        value: prop_type.default_value(),
                    });
                    true
                });
                self.begin_editing_created_property(doc_id, created_idx, window, cx);
            }
            ChoiceAction::FolderDrill(doc_id, prop_idx, folder_rel) => {
                let (new_kind, entries, _, _) = self.build_property_suggest_entries(
                    doc_id,
                    prop_idx,
                    PropertyType::Multitext,
                    &folder_rel,
                );
                if let Some(suggest) = self.properties_state.suggest.as_mut() {
                    suggest.kind = new_kind;
                    let popup = suggest.popup.clone();
                    popup.update(cx, |p, cx| {
                        p.set_entries(entries, None, true, cx);
                    });
                }
                if let Some(session) = self.properties_state.editing.as_mut() {
                    session.input.clear();
                    session.input.focus(window);
                }
                self.properties_state
                    .blink
                    .pause_and_show_view(Self::properties_blink_ref, cx);
                cx.notify();
            }
            ChoiceAction::AddItem(doc_id, prop_idx, prop_type, value) => {
                let trimmed = value.trim().to_string();
                if !trimmed.is_empty() {
                    self.mutate_active_properties(doc_id, cx, |props| {
                        let Some(prop) = props.get_mut(prop_idx) else {
                            return false;
                        };
                        apply_add_list_item(prop, &trimmed)
                    });
                }
                if let Some(session) = self.properties_state.editing.as_mut() {
                    session.input.clear();
                    session.input.focus(window);
                }
                self.properties_state
                    .blink
                    .pause_and_show_view(Self::properties_blink_ref, cx);
                // Refresh popup entries (e.g. remove newly added tag, clear query filter)
                let folder = match self.properties_state.suggest.as_ref().map(|s| &s.kind) {
                    Some(PropertySuggestKind::Links { current_folder, .. }) => {
                        current_folder.clone()
                    }
                    _ => String::new(),
                };
                let (new_kind, entries, _, _) =
                    self.build_property_suggest_entries(doc_id, prop_idx, prop_type, &folder);
                if let Some(suggest) = self.properties_state.suggest.as_mut() {
                    suggest.kind = new_kind;
                    let popup = suggest.popup.clone();
                    popup.update(cx, |p, cx| {
                        p.set_entries(entries, None, true, cx);
                    });
                }
                cx.notify();
            }
        }
    }

    pub fn start_editing_property(
        &mut self,
        doc_id: DocumentId,
        target: PropertyEditTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let same_list_add = self.properties_state.editing.as_ref().is_some_and(|s| {
            s.doc_id == doc_id
                && s.target == target
                && matches!(target, PropertyEditTarget::ListAddItem { .. })
        });
        if same_list_add {
            if let Some(session) = self.properties_state.editing.as_mut() {
                session.input.focus(window);
                let prop_type = session.prop_type;
                if let PropertyEditTarget::ListAddItem { prop_idx } = target {
                    if self.properties_state.suggest.is_none() {
                        self.open_property_suggest(doc_id, prop_idx, prop_type, window, cx);
                    }
                }
            }
            self.activate_property_blink(cx);
            cx.notify();
            return;
        }

        if self.properties_state.editing.is_some() {
            self.commit_active_property_edit(cx);
        }
        let Some(doc) = self.state.active_document() else {
            return;
        };
        if doc.id != doc_id {
            return;
        }
        let Some(block) = self.cached_frontmatter(doc) else {
            return;
        };

        let (initial_text, prop_type) = match &target {
            PropertyEditTarget::KeyName { prop_idx } => {
                let Some(prop) = block.properties.get(*prop_idx) else {
                    return;
                };
                (prop.key.clone(), prop.prop_type)
            }
            PropertyEditTarget::ScalarValue { prop_idx } => {
                let Some(prop) = block.properties.get(*prop_idx) else {
                    return;
                };
                let text = match &prop.value {
                    PropertyValue::Text(s) => s.clone(),
                    PropertyValue::Empty => default_date_text(prop.prop_type).unwrap_or_default(),
                    PropertyValue::Bool(b) => b.to_string(),
                    PropertyValue::List(items) => items.join(", "),
                };
                (text, prop.prop_type)
            }
            PropertyEditTarget::ListAddItem { prop_idx } => {
                let Some(prop) = block.properties.get(*prop_idx) else {
                    return;
                };
                (String::new(), prop.prop_type)
            }
            PropertyEditTarget::NewPropertyKey => (String::new(), PropertyType::Text),
        };

        self.properties_state.menu = None;
        self.reset_suggest_anchor();
        let focus = cx.focus_handle();
        let mut input = TextInput::new(focus.clone());
        input.set_text(initial_text);
        if matches!(target, PropertyEditTarget::KeyName { .. }) {
            input.select_all();
        }
        self.activate_property_blink(cx);
        window.focus(&focus);

        let list_prop_idx = match &target {
            PropertyEditTarget::ListAddItem { prop_idx } => Some(*prop_idx),
            _ => None,
        };

        self.properties_state.editing = Some(PropertyEditSession {
            doc_id,
            target,
            prop_type,
            type_explicit: false,
            input,
        });

        if let Some(prop_idx) = list_prop_idx {
            self.open_property_suggest(doc_id, prop_idx, prop_type, window, cx);
        } else {
            self.properties_state.suggest = None;
        }
        cx.notify();
    }

    pub fn cancel_property_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_edit = self.properties_state.editing.take().is_some();
        let had_suggest = self.properties_state.suggest.take().is_some();
        self.properties_state.blink.disable_view(cx);
        self.reset_suggest_anchor();
        if had_edit || had_suggest {
            window.focus(&self.focus_handle);
            cx.notify();
        }
    }

    pub fn commit_active_property_edit(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<(DocumentId, PropertyEditTarget, usize)> {
        self.properties_state.suggest = None;
        self.properties_state.blink.disable_view(cx);
        self.reset_suggest_anchor();
        let session = self.properties_state.editing.take()?;
        let doc_id = session.doc_id;
        let raw_text = session.input.text.clone();
        match &session.target {
            PropertyEditTarget::NewPropertyKey => {
                let trimmed = raw_text.trim();
                if trimmed.is_empty() {
                    cx.notify();
                    return None;
                }
                let mut created_idx = 0usize;
                let mut created_type =
                    infer_type_for_new_key(trimmed, session.prop_type, session.type_explicit);
                self.mutate_active_properties(doc_id, cx, |props| {
                    let key = unique_property_key(props, trimmed);
                    created_type =
                        infer_type_for_new_key(&key, session.prop_type, session.type_explicit);
                    created_idx = props.len();
                    props.push(NoteProperty {
                        key,
                        prop_type: created_type,
                        value: created_type.default_value(),
                    });
                    true
                });
                Some((doc_id, PropertyEditTarget::NewPropertyKey, created_idx))
            }
            PropertyEditTarget::KeyName { prop_idx } => {
                let idx = *prop_idx;
                let trimmed = raw_text.trim();
                if trimmed.is_empty() {
                    cx.notify();
                    return None;
                }
                self.mutate_active_properties(doc_id, cx, |props| {
                    let Some(existing) = props.get(idx) else {
                        return false;
                    };
                    if existing.key == trimmed {
                        return false;
                    }
                    let duplicate = props
                        .iter()
                        .enumerate()
                        .any(|(i, p)| i != idx && p.key.eq_ignore_ascii_case(trimmed));
                    if duplicate {
                        return false;
                    }
                    let new_type = infer_type_for_new_key(
                        trimmed,
                        props[idx].prop_type,
                        props[idx].prop_type != PropertyType::Text,
                    );
                    let prev_val = props[idx].value.clone();
                    props[idx].key = trimmed.to_string();
                    if new_type != props[idx].prop_type {
                        props[idx].prop_type = new_type;
                        props[idx].value = new_type.convert_value(prev_val);
                    }
                    true
                });
                Some((doc_id, PropertyEditTarget::KeyName { prop_idx: idx }, idx))
            }
            PropertyEditTarget::ScalarValue { prop_idx } => {
                let idx = *prop_idx;
                self.mutate_active_properties(doc_id, cx, |props| {
                    let Some(prop) = props.get_mut(idx) else {
                        return false;
                    };
                    let new_val = if raw_text.trim().is_empty() {
                        PropertyValue::Empty
                    } else {
                        PropertyValue::Text(raw_text.trim().to_string())
                    };
                    if prop.value == new_val {
                        return false;
                    }
                    prop.value = new_val;
                    true
                });
                Some((doc_id, PropertyEditTarget::ScalarValue { prop_idx: idx }, idx))
            }
            PropertyEditTarget::ListAddItem { prop_idx } => {
                let idx = *prop_idx;
                self.mutate_active_properties(doc_id, cx, |props| {
                    let Some(prop) = props.get_mut(idx) else {
                        return false;
                    };
                    apply_add_list_item(prop, &raw_text)
                });
                Some((doc_id, PropertyEditTarget::ListAddItem { prop_idx: idx }, idx))
            }
        }
    }

    pub fn remove_property_list_item(
        &mut self,
        doc_id: DocumentId,
        prop_idx: usize,
        item_idx: usize,
        cx: &mut Context<Self>,
    ) {
        self.mutate_active_properties(doc_id, cx, |props| {
            let Some(prop) = props.get_mut(prop_idx) else {
                return false;
            };
            if let PropertyValue::List(items) = &mut prop.value {
                if item_idx < items.len() {
                    items.remove(item_idx);
                    return true;
                }
            }
            false
        });
    }

    pub fn toggle_checkbox_property(
        &mut self,
        doc_id: DocumentId,
        prop_idx: usize,
        cx: &mut Context<Self>,
    ) {
        self.mutate_active_properties(doc_id, cx, |props| {
            let Some(prop) = props.get_mut(prop_idx) else {
                return false;
            };
            let current = matches!(prop.value, PropertyValue::Bool(true));
            prop.prop_type = PropertyType::Checkbox;
            prop.value = PropertyValue::Bool(!current);
            true
        });
    }

    pub fn toggle_property_menu(
        &mut self,
        target: PropertyMenuTarget,
        anchor_x: f32,
        anchor_y: f32,
        cx: &mut Context<Self>,
    ) {
        self.properties_state.suggest = None;
        let already_open = self
            .properties_state
            .menu
            .as_ref()
            .is_some_and(|m| m.target == target);
        if already_open {
            self.properties_state.menu = None;
        } else {
            self.properties_state.menu = Some(PropertyMenuState {
                target,
                anchor_x,
                anchor_y,
                type_submenu_open: false,
            });
        }
        cx.notify();
    }

    pub fn set_property_menu_submenu(&mut self, open: bool, cx: &mut Context<Self>) {
        if let Some(menu) = self.properties_state.menu.as_mut() {
            if menu.type_submenu_open != open {
                menu.type_submenu_open = open;
                cx.notify();
            }
        }
    }

    pub fn select_menu_property_type(
        &mut self,
        new_type: PropertyType,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.properties_state.menu.as_ref().map(|m| m.target) else {
            return;
        };
        match target {
            PropertyMenuTarget::Existing { doc_id, prop_idx } => {
                self.change_property_type(doc_id, prop_idx, new_type, cx);
            }
            PropertyMenuTarget::NewProperty { doc_id } => {
                self.properties_state.menu = None;
                if let Some(session) = self.properties_state.editing.as_mut() {
                    if session.doc_id == doc_id
                        && session.target == PropertyEditTarget::NewPropertyKey
                    {
                        session.prop_type = new_type;
                        session.type_explicit = true;
                        session.input.focus(window);
                    }
                }
                self.activate_property_blink(cx);
                cx.notify();
            }
        }
    }

    pub fn copy_property_from_menu(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.properties_state.menu.as_ref().map(|m| m.target) else {
            return;
        };
        let snippet = match target {
            PropertyMenuTarget::Existing { doc_id, prop_idx } => self
                .state
                .active_document()
                .filter(|d| d.id == doc_id)
                .and_then(|d| self.cached_frontmatter(d))
                .and_then(|b| b.properties.get(prop_idx).cloned())
                .map(|prop| {
                    let full = serialize_frontmatter(std::slice::from_ref(&prop));
                    full.strip_prefix("---\n")
                        .unwrap_or(&full)
                        .strip_suffix("\n---")
                        .unwrap_or(&full)
                        .trim_end()
                        .to_string()
                }),
            PropertyMenuTarget::NewProperty { doc_id } => self
                .properties_state
                .editing
                .as_ref()
                .filter(|s| s.doc_id == doc_id && s.target == PropertyEditTarget::NewPropertyKey)
                .map(|s| s.input.text.trim().to_string())
                .filter(|t| !t.is_empty())
                .map(|key| format!("{key}:")),
        };
        if let Some(text) = snippet {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        self.properties_state.menu = None;
        cx.notify();
    }

    pub fn cut_property_from_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.properties_state.menu.as_ref().map(|m| m.target) else {
            return;
        };
        self.copy_property_from_menu(cx);
        match target {
            PropertyMenuTarget::Existing { doc_id, prop_idx } => {
                self.delete_property(doc_id, prop_idx, cx);
            }
            PropertyMenuTarget::NewProperty { .. } => {
                self.cancel_property_edit(window, cx);
            }
        }
    }

    pub fn delete_from_property_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.properties_state.menu.as_ref().map(|m| m.target) else {
            return;
        };
        match target {
            PropertyMenuTarget::Existing { doc_id, prop_idx } => {
                self.delete_property(doc_id, prop_idx, cx);
            }
            PropertyMenuTarget::NewProperty { .. } => {
                self.properties_state.menu = None;
                self.cancel_property_edit(window, cx);
            }
        }
    }

    pub fn paste_property_from_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.properties_state.menu.take().map(|m| m.target) else {
            return;
        };
        let Some(raw) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            cx.notify();
            return;
        };
        let mut raw_lines: Vec<&str> = raw.lines().collect();
        if raw_lines.first().is_some_and(|l| l.trim() == "---") {
            raw_lines.remove(0);
            if raw_lines.last().is_some_and(|l| l.trim() == "---") {
                raw_lines.pop();
            }
        }
        let parsed = parse_yaml_lines(&raw_lines);
        if !parsed.is_empty() {
            let (doc_id, insert_after) = match target {
                PropertyMenuTarget::Existing { doc_id, prop_idx } => (doc_id, Some(prop_idx + 1)),
                PropertyMenuTarget::NewProperty { doc_id } => {
                    self.cancel_property_edit(window, cx);
                    (doc_id, None)
                }
            };
            self.mutate_active_properties(doc_id, cx, |props| {
                let mut pos = insert_after.unwrap_or(props.len()).min(props.len());
                for mut p in parsed {
                    p.key = unique_property_key(props, &p.key);
                    props.insert(pos, p);
                    pos += 1;
                }
                true
            });
        } else if let PropertyMenuTarget::NewProperty { doc_id } = target {
            let line: String = raw
                .chars()
                .filter(|c| !c.is_control() && *c != '\n' && *c != '\r')
                .collect();
            if !line.trim().is_empty() {
                if let Some(session) = self.properties_state.editing.as_mut() {
                    if session.doc_id == doc_id
                        && session.target == PropertyEditTarget::NewPropertyKey
                    {
                        session.input.set_text(line.trim().to_string());
                        session.input.focus(window);
                    }
                }
                self.activate_property_blink(cx);
            }
        }
        cx.notify();
    }

    pub fn change_property_type(
        &mut self,
        doc_id: DocumentId,
        prop_idx: usize,
        new_type: PropertyType,
        cx: &mut Context<Self>,
    ) {
        self.properties_state.menu = None;
        self.properties_state.suggest = None;
        self.properties_state.editing = None;
        self.properties_state.blink.disable_view(cx);
        self.reset_suggest_anchor();
        self.mutate_active_properties(doc_id, cx, |props| {
            let Some(prop) = props.get_mut(prop_idx) else {
                return false;
            };
            if prop.prop_type == new_type {
                return false;
            }
            let prev = std::mem::replace(&mut prop.value, PropertyValue::Empty);
            prop.prop_type = new_type;
            prop.value = new_type.convert_value(prev);
            true
        });
    }

    pub fn delete_property(&mut self, doc_id: DocumentId, prop_idx: usize, cx: &mut Context<Self>) {
        self.properties_state.menu = None;
        self.properties_state.suggest = None;
        self.properties_state.editing = None;
        self.properties_state.blink.disable_view(cx);
        self.reset_suggest_anchor();
        self.mutate_active_properties(doc_id, cx, |props| {
            if prop_idx < props.len() {
                props.remove(prop_idx);
                true
            } else {
                false
            }
        });
    }

    pub(crate) fn hidden_frontmatter_body_start(&self) -> Option<usize> {
        if self.source_mode {
            return None;
        }
        let doc = self.state.active_document()?;
        let fm_end = crate::markdown::frontmatter_end_line_from_doc(doc)?;
        let lines = doc.line_index.lines();
        if fm_end + 1 < lines {
            Some(doc.line_start_byte(fm_end + 1))
        } else {
            Some(doc.len())
        }
    }

    pub(crate) fn clamp_cursor_past_hidden_frontmatter(&mut self) {
        let Some(body_start) = self.hidden_frontmatter_body_start() else {
            return;
        };
        if let Some(view) = self.state.active_view_mut() {
            if view.cursor_offset < body_start {
                view.cursor_offset = body_start;
                view.selection_anchor = None;
            }
        }
    }

    pub fn open_property_wiki_link(
        &mut self,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The link may open in another pane, leaving the tooltip pointing at a
        // row that is no longer under the cursor.
        self.properties_state.link_tooltip = None;
        self.handle_link_click(target, window, cx);
    }

    pub(crate) fn handle_property_input_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            self.cancel_property_edit(window, cx);
            return;
        }

        if (key == "up" || key == "down") && self.properties_state.suggest.is_some() {
            let delta = if key == "down" { 1 } else { -1 };
            if let Some(suggest) = self.properties_state.suggest.as_ref() {
                let popup = suggest.popup.clone();
                popup.update(cx, |p, cx| p.step_selection(delta, cx));
            }
            return;
        }

        if key == "enter" || key == "tab" {
            if key == "enter" {
                let active_choice = self
                    .properties_state
                    .suggest
                    .as_ref()
                    .and_then(|s| s.popup.read(cx).selected_activation_id());
                if let Some(choice_id) = active_choice {
                    self.apply_property_suggest_choice(choice_id, window, cx);
                    return;
                }
            }

            let was_list_add = self
                .properties_state
                .editing
                .as_ref()
                .and_then(|s| match s.target {
                    PropertyEditTarget::ListAddItem { prop_idx } => {
                        Some((s.doc_id, prop_idx, !s.input.is_empty()))
                    }
                    _ => None,
                });
            let was_new_key = self
                .properties_state
                .editing
                .as_ref()
                .is_some_and(|s| s.target == PropertyEditTarget::NewPropertyKey);

            if let Some((doc_id, prop_idx, non_empty)) = was_list_add {
                if !non_empty {
                    self.properties_state.editing = None;
                    self.properties_state.suggest = None;
                    self.properties_state.blink.disable_view(cx);
                    self.reset_suggest_anchor();
                    window.focus(&self.focus_handle);
                    cx.notify();
                    return;
                }
                self.commit_active_property_edit(cx);
                if key == "enter" {
                    self.start_editing_property(
                        doc_id,
                        PropertyEditTarget::ListAddItem { prop_idx },
                        window,
                        cx,
                    );
                } else {
                    window.focus(&self.focus_handle);
                }
                return;
            }

            if let Some((doc_id, _, created_idx)) = self.commit_active_property_edit(cx) {
                if was_new_key {
                    self.begin_editing_created_property(doc_id, created_idx, window, cx);
                    return;
                }
            }
            window.focus(&self.focus_handle);
            cx.notify();
            return;
        }

        // Backspace on empty list-add input removes the last pill (matching Obsidian).
        if key == "backspace" {
            let empty_list_add =
                self.properties_state
                    .editing
                    .as_ref()
                    .and_then(|s| match s.target {
                        PropertyEditTarget::ListAddItem { prop_idx } if s.input.is_empty() => {
                            Some((s.doc_id, prop_idx, s.prop_type))
                        }
                        _ => None,
                    });
            if let Some((doc_id, prop_idx, prop_type)) = empty_list_add {
                let removed = self.mutate_active_properties_bool(doc_id, cx, |props| {
                    let Some(prop) = props.get_mut(prop_idx) else {
                        return false;
                    };
                    if let PropertyValue::List(items) = &mut prop.value {
                        return items.pop().is_some();
                    }
                    false
                });
                if removed && prop_type == PropertyType::Tags {
                    let (new_kind, entries, _, _) =
                        self.build_property_suggest_entries(doc_id, prop_idx, prop_type, "");
                    if let Some(suggest) = self.properties_state.suggest.as_mut() {
                        suggest.kind = new_kind;
                        let popup = suggest.popup.clone();
                        popup.update(cx, |p, cx| p.set_entries(entries, None, true, cx));
                    }
                }
                return;
            }
        }

        let updated_query = {
            let Some(session) = self.properties_state.editing.as_mut() else {
                return;
            };
            if !session.input.handle_key_down(event, cx) {
                return;
            }
            Some(session.input.text.clone())
        };
        self.properties_state
            .blink
            .pause_and_show_view(Self::properties_blink_ref, cx);
        if let Some(query) = updated_query {
            if let Some(suggest) = self.properties_state.suggest.as_ref() {
                let popup = suggest.popup.clone();
                popup.update(cx, |p, cx| p.set_filter_query(&query, cx));
            }
        }
        cx.notify();
    }

    fn mutate_active_properties_bool(
        &mut self,
        expected_doc_id: DocumentId,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Vec<NoteProperty>) -> bool,
    ) -> bool {
        let Some(doc) = self.state.active_document() else {
            return false;
        };
        if doc.id != expected_doc_id {
            return false;
        }
        let mut props = self
            .cached_frontmatter(doc)
            .map(|b| b.properties)
            .unwrap_or_default();
        if !f(&mut props) {
            return false;
        }
        self.apply_properties_to_active_doc(expected_doc_id, &props, cx);
        true
    }
}
