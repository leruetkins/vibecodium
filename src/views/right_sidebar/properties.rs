//! Properties panel of the right sidebar: the active note's frontmatter block.

use gpui::{div, prelude::*, px, Context, IntoElement, Window};

use crate::theme::Theme;
use crate::views::app_view::AppView;
use crate::views::properties_panel::PROPERTIES_SIDEBAR_LID_TAG;

use super::RIGHT_SCROLL_PADDING;

impl AppView {
    /// Renders the active note's frontmatter properties in the right sidebar.
    ///
    /// Reuses the editor's properties panel, so rows, edit sessions and menus
    /// are the same; the inline block steps aside while this panel is open.
    pub(super) fn render_right_sidebar_properties(
        &self,
        theme: &Theme,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut list = div()
            .id("right-sidebar-properties-scroll")
            .track_scroll(&self.right_sidebar_scroll_handle)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            // The block itself starts right after the card's 4px padding; the
            // inset for the header and add-property buttons comes from the
            // panel's own left padding below, so they are not flush with the
            // block's edge.
            .pt(px(4.0))
            .pr(px(RIGHT_SCROLL_PADDING));

        match self.state.active_document() {
            Some(doc) => {
                list = list.child(self.render_properties_panel(
                    doc,
                    PROPERTIES_SIDEBAR_LID_TAG,
                    8.0,
                    0.0,
                    8.0,
                    true,
                    theme,
                    window,
                    cx,
                ));
            }
            None => {
                list = list.child(
                    div()
                        .px_2p5()
                        .py_1()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(self.t("app.properties.no_note")),
                );
            }
        }

        self.wrap_right_sidebar_panel(
            "right-sidebar-properties",
            "right-sidebar-properties-scrollbar",
            String::new(),
            None,
            None,
            list.into_any_element(),
            theme,
            cx,
        )
    }
}
