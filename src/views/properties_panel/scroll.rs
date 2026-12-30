//! Inline properties scroll geometry and pin state.

use gpui::Context;

use crate::document_buffer::DocumentId;
use crate::views::app_view::AppView;

use super::PROPERTIES_HINT_H;

/// Height of a collapsed inline properties block: header row (26) plus the
/// panel's bottom padding (10). Matches the collapsed layout in render.rs.
const PROPERTIES_COLLAPSED_H: f32 = 36.0;

impl AppView {
    fn properties_leaf_doc_id(
        &self,
        leaf_id: Option<crate::workspace::LeafId>,
    ) -> Option<DocumentId> {
        leaf_id
            .and_then(|lid| self.state.leaves.get(&lid))
            .and_then(|leaf| leaf.active_tab())
            .and_then(|tab| match &tab.content {
                crate::workspace::TabContent::Document { id } => Some(*id),
                _ => None,
            })
    }

    fn properties_leaf_lid_tag(leaf_id: Option<crate::workspace::LeafId>) -> u64 {
        leaf_id
            .map(|l| (l.0.as_u128() & 0xFFFF_FFFF_FFFF_FFFF) as u64)
            .unwrap_or(0)
    }

    fn properties_leaf_has_block(&self, leaf_id: Option<crate::workspace::LeafId>) -> bool {
        self.properties_leaf_doc_id(leaf_id)
            .and_then(|id| self.state.documents.get(&id))
            .is_some_and(|doc| self.cached_frontmatter(doc).is_some())
    }

    fn properties_leaf_is_collapsed(&self, leaf_id: Option<crate::workspace::LeafId>) -> bool {
        self.properties_state.properties_collapsed && self.properties_leaf_has_block(leaf_id)
    }

    fn properties_panel_measured_height(&self, leaf_id: Option<crate::workspace::LeafId>) -> f32 {
        let lid_tag = Self::properties_leaf_lid_tag(leaf_id);
        self.properties_state
            .panel_heights
            .borrow()
            .get(&lid_tag)
            .copied()
            .unwrap_or(0.0)
    }

    /// Whether the inline properties block is part of the editor's scroll
    /// content (i.e. not moved to the sidebar and not pinned at the top).
    pub(crate) fn properties_inline_scroll_enabled(
        &self,
        leaf_id: Option<crate::workspace::LeafId>,
    ) -> bool {
        if self.source_mode {
            return false;
        }
        let Some(doc_id) = self.properties_leaf_doc_id(leaf_id) else {
            return false;
        };
        if self.config.editor.properties_position.is_sidebar() {
            return false;
        }
        if self.properties_panel_in_sidebar(doc_id) {
            return false;
        }
        !self.properties_state.properties_pinned
    }

    /// Drops cached inline properties heights for `leaf_id` so the next note
    /// loaded into that pane waits for its own measured height before centering.
    pub(crate) fn clear_properties_heights_for_leaf(
        &self,
        leaf_id: Option<crate::workspace::LeafId>,
    ) {
        let lid_tag = Self::properties_leaf_lid_tag(leaf_id);
        self.properties_state.panel_heights.borrow_mut().remove(&lid_tag);
        self.properties_state
            .expanded_panel_heights
            .borrow_mut()
            .remove(&lid_tag);
    }

    /// Single-line height estimate for an expanded inline properties block
    /// before `height_measurer` runs during prepaint, so the first frame of a
    /// newly opened note never renders its leading body lines underneath the
    /// properties overlay.
    fn estimate_inline_properties_height(
        &self,
        leaf_id: Option<crate::workspace::LeafId>,
    ) -> f32 {
        let count = self
            .properties_leaf_doc_id(leaf_id)
            .and_then(|id| self.state.documents.get(&id))
            .and_then(|doc| self.cached_frontmatter(doc))
            .map_or(0, |block| block.properties.len());
        if count == 0 {
            return 0.0;
        }
        // Matches `render_properties_panel`: header (26) + gap (3) +
        // N rows (26 min_h + 2 border) + N row gaps (2) + add button (26) + pb (10).
        65.0 + count as f32 * 30.0
    }

    /// True while an expanded inline properties block with properties is part of
    /// the scroll content for `leaf_id` and its height has not yet been measured.
    pub(crate) fn properties_inline_prefix_pending(
        &self,
        leaf_id: Option<crate::workspace::LeafId>,
    ) -> bool {
        if !self.properties_inline_scroll_enabled(leaf_id)
            || self.properties_leaf_is_collapsed(leaf_id)
        {
            return false;
        }
        let has_props = self
            .properties_leaf_doc_id(leaf_id)
            .and_then(|id| self.state.documents.get(&id))
            .is_some_and(|doc| {
                self.cached_frontmatter(doc)
                    .is_some_and(|block| !block.properties.is_empty())
            });
        has_props && self.properties_scroll_prefix_for_leaf(leaf_id) <= 0.0
    }

    /// Height of the properties block drawn as the leading part of the
    /// editor's scroll content. Zero when properties are pinned or live in
    /// the right sidebar.
    pub(crate) fn properties_scroll_prefix_for_leaf(
        &self,
        leaf_id: Option<crate::workspace::LeafId>,
    ) -> f32 {
        if !self.properties_inline_scroll_enabled(leaf_id) {
            return 0.0;
        }
        if self.properties_leaf_is_collapsed(leaf_id) {
            return PROPERTIES_COLLAPSED_H;
        }
        let lid_tag = Self::properties_leaf_lid_tag(leaf_id);
        self.properties_state
            .expanded_panel_heights
            .borrow()
            .get(&lid_tag)
            .copied()
            .or_else(|| {
                self.properties_leaf_doc_id(leaf_id).and_then(|doc_id| {
                    self.properties_state
                        .doc_expanded_panel_heights
                        .borrow()
                        .get(&doc_id)
                        .copied()
                })
            })
            .or_else(|| {
                let measured = self.properties_panel_measured_height(leaf_id);
                (measured > 0.0).then_some(measured)
            })
            .unwrap_or_else(|| self.estimate_inline_properties_height(leaf_id))
    }

    /// Height of the properties block rendered outside the editor scroll:
    /// either the pinned inline block or the sidebar entry-point hint.
    pub(crate) fn properties_panel_height_for_leaf(
        &self,
        leaf_id: Option<crate::workspace::LeafId>,
    ) -> f32 {
        if self.source_mode {
            return 0.0;
        }
        let leaf_doc_id = self.properties_leaf_doc_id(leaf_id);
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
        if leaf_doc_id.is_none() || self.properties_state.properties_pinned {
            if self.properties_leaf_is_collapsed(leaf_id) {
                return PROPERTIES_COLLAPSED_H;
            }
            return self.properties_panel_measured_height(leaf_id);
        }
        0.0
    }

    /// Pins or unpins the inline properties block. Pinned properties stay
    /// above the scrolling note; unpinned ones scroll together with it.
    pub fn toggle_properties_pinned(&mut self, doc_id: DocumentId, cx: &mut Context<Self>) {
        let active = self
            .state
            .active_document()
            .is_some_and(|doc| doc.id == doc_id);
        let leaf_id = Some(self.state.workspace.active_leaf);
        let old_prefix = if active {
            f64::from(self.properties_scroll_prefix_for_leaf(leaf_id))
        } else {
            0.0
        };

        self.properties_state.properties_pinned = !self.properties_state.properties_pinned;

        if active {
            let new_prefix = f64::from(self.properties_scroll_prefix_for_leaf(leaf_id));
            if (new_prefix - old_prefix).abs() > 0.5 {
                let scroll = self.current_scroll_top_f64();
                let target = if new_prefix < old_prefix {
                    // Pinning removes the leading block from the content:
                    // keep the document rows where they were.
                    (scroll - (old_prefix - new_prefix)).max(0.0)
                } else if scroll > 0.5 {
                    // Unpinning while scrolled preserves the document rows;
                    // at the very top the block simply appears in place.
                    scroll + (new_prefix - old_prefix)
                } else {
                    scroll
                };
                self.set_editor_scroll_top_f64(target);
            }
        }

        self.properties_state.menu = None;
        cx.notify();
    }
}
