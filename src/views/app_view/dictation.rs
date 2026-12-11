use super::*;
use crate::dictation::{Chosen, DeviceNotice, DictationError, Level, Phase, Source};
use crate::document_buffer::DocumentId;
use crate::speech::Update;
use crate::views::notification::NotificationType;
use crate::workspace::{LeafId, TabId};
use std::path::PathBuf;

const LEVEL_SEGMENTS: u8 = 6;
/// Recording red shared by the stop button, the microphone indicator and the meter fill.
const DICTATION_RED: u32 = 0xf44336;
/// Paused amber of the microphone indicator.
const DICTATION_AMBER: u32 = 0xf8c537;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Target {
    leaf: LeafId,
    tab: TabId,
    doc: DocumentId,
    path: PathBuf,
    title: String,
}

#[derive(Default)]
pub struct DictationUi {
    target: Option<Target>,
    sources: Vec<Source>,
    drafts: [String; 2],
    levels: Vec<Level>,
    phase: Phase,
    preview: String,
    tick_running: bool,
}

impl DictationUi {
    /// The worker stops capture and clears its meter on pause, so the paused
    /// row drops the last frame instead of showing a level that is no longer
    /// being recorded. Loading keeps the previous frame so resuming does not
    /// blank the bar first; the row keeps its width either way because
    /// `render_dictation_levels` zero-fills from the active sources.
    fn apply_levels(&mut self, phase: Phase, incoming: Vec<Level>) {
        if matches!(phase, Phase::Listening | Phase::Paused | Phase::Off) {
            self.levels = incoming;
        }
    }
}

impl AppView {
    pub(crate) fn toggle_dictation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dictation_ui.phase != Phase::Off {
            self.dictation.stop();
            self.start_dictation_tick(cx);
            return;
        }
        if !crate::speech::supported() {
            let message = self.t("dictation.settings.unsupported");
            self.push_notification(NotificationType::Warning, None, message, Some(6000), cx);
            return;
        }
        let english = self.dictation_english();
        if !self.dictation.ready(english) {
            self.open_settings(Some(crate::views::settings_view::SettingsTab::Dictation), cx);
            return;
        }
        let (Some(doc_id), Some(tab_id)) = (self.state.active_doc_id(), self.state.active_tab_id()) else {
            return;
        };
        if !self.state.views.contains_key(&tab_id) {
            return;
        }
        let Some(doc) = self.state.documents.get(&doc_id) else {
            return;
        };
        window.focus(&self.focus_handle);
        let target = Target {
            leaf: self.state.workspace.active_leaf,
            tab: tab_id,
            doc: doc_id,
            path: doc.path.clone(),
            title: doc.title.clone(),
        };
        self.dictation_ui.target = Some(target);
        self.dictation_ui.drafts = Default::default();
        self.dictation_ui.preview.clear();
        self.start_dictation_session(cx);
        self.start_dictation_tick(cx);
        cx.notify();
    }

    fn start_dictation_session(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.dictation_ui.target.as_ref() else { return };
        let terms = self.dictation_terms(target.doc);
        let config = self.config.dictation.clone();
        let sources = Source::chosen(&config.source);
        self.dictation_ui.sources = sources.clone();
        self.dictation_ui.phase = Phase::Loading;
        let chosen = Chosen {
            microphone: config.microphone,
            playback: config.playback,
        };
        self.dictation.start(sources, chosen, terms, self.dictation_english());
        cx.notify();
    }

    pub(crate) fn toggle_dictation_pause(&mut self, cx: &mut Context<Self>) {
        match self.dictation_ui.phase {
            Phase::Paused => self.start_dictation_session(cx),
            Phase::Listening | Phase::Loading => self.dictation.pause(),
            Phase::Off => {}
        }
    }

    pub(crate) fn set_dictation_source(&mut self, key: &str, cx: &mut Context<Self>) {
        let key = Source::key(key);
        if self.config.dictation.source != key {
            self.config.dictation.source = key.to_owned();
            self.save_settings(cx);
        }
    }

    fn dictation_english(&self) -> bool {
        !crate::i18n::is_russian(&self.config.ui.language)
    }

    fn start_dictation_tick(&mut self, cx: &mut Context<Self>) {
        if self.dictation_ui.tick_running {
            return;
        }
        self.dictation_ui.tick_running = true;
        let entity = cx.weak_entity();
        let mut async_cx = cx.to_async();
        let timer = cx.background_executor().clone();
        cx.foreground_executor()
            .spawn(async move {
                loop {
                    timer.timer(Duration::from_millis(60)).await;
                    let keep_going = entity
                        .update(&mut async_cx, |this, cx| {
                            this.poll_dictation(cx);
                            this.dictation_ui.phase != Phase::Off
                        })
                        .unwrap_or(false);
                    if !keep_going {
                        break;
                    }
                }
                let _ = entity.update(&mut async_cx, |this, _| this.dictation_ui.tick_running = false);
            })
            .detach();
    }

    fn refresh_dictation_target(&mut self) {
        let Some(current) = self.dictation_ui.target.as_ref() else { return };
        if let Some(doc) = self.state.documents.get(&current.doc) {
            let path = doc.path.clone();
            let title = doc.title.clone();
            if let Some(target) = self.dictation_ui.target.as_mut() {
                target.path = path;
                target.title = title;
            }
            return;
        }
        // Re-bind if the note was reopened in another tab/document after being closed.
        let path = current.path.clone();
        if let Some(doc_id) = self.state.find_document_by_path(&path) {
            let title = self.state.documents.get(&doc_id).map(|doc| doc.title.clone());
            let location = self.find_tab_for_doc(doc_id);
            if let (Some(title), Some(target)) = (title, self.dictation_ui.target.as_mut()) {
                target.doc = doc_id;
                target.title = title;
                if let Some((leaf, tab)) = location {
                    target.leaf = leaf;
                    target.tab = tab;
                }
            }
        }
    }

    fn find_tab_for_doc(&self, doc_id: DocumentId) -> Option<(LeafId, TabId)> {
        for (leaf_id, leaf) in &self.state.leaves {
            for tab in &leaf.tabs {
                if matches!(tab.content, crate::workspace::TabContent::Document { id } if id == doc_id) {
                    return Some((*leaf_id, tab.id));
                }
            }
        }
        None
    }

    fn is_viewing_dictation_target(&self) -> bool {
        let Some(target) = self.dictation_ui.target.as_ref() else { return false };
        self.state.workspace.active_leaf == target.leaf
            && self.state.active_tab_id() == Some(target.tab)
            && self.state.active_doc_id() == Some(target.doc)
    }

    pub(crate) fn poll_dictation(&mut self, cx: &mut Context<Self>) {
        let heard = self.dictation.take();
        self.refresh_dictation_target();
        let active = self.is_viewing_dictation_target();

        let mut changed = heard.phase != self.dictation_ui.phase || heard.levels != self.dictation_ui.levels;
        if let Some(error) = &heard.error {
            let message = match error {
                DictationError::MicrophoneDenied => self.t("dictation.error.microphoneDenied"),
                DictationError::Failed(error) => self.t_fmt("dictation.error.failed", &[error]),
                DictationError::Muted => self.t("dictation.error.muted"),
            };
            self.push_notification(NotificationType::Error, None, message, Some(6000), cx);
            changed = true;
        }
        if let Some(DeviceNotice::Show(fallbacks)) = &heard.notice {
            let parts: Vec<String> = fallbacks
                .iter()
                .map(|(source, name)| match source {
                    Source::Microphone => self.t_fmt("dictation.error.microphoneFallback", &[name]),
                    Source::System => self.t("dictation.error.playbackFallback"),
                })
                .collect();
            if !parts.is_empty() {
                self.push_notification(NotificationType::Warning, None, parts.join(" "), Some(6000), cx);
                changed = true;
            }
        }

        let mut saved_doc = None;
        for (source, update) in heard.updates {
            match update {
                Update::Draft(text) => {
                    self.dictation_ui.drafts[usize::from(source == Some(Source::System))] = text;
                    if active {
                        changed = true;
                    }
                }
                Update::Final(text) => {
                    self.dictation_ui.drafts[usize::from(source == Some(Source::System))].clear();
                    if active {
                        changed = true;
                    }
                    if !text.is_empty() {
                        if let Some(doc_id) = self.dictation_append_final(source, &text) {
                            saved_doc = Some(doc_id);
                        }
                    }
                }
            }
        }
        if let Some(doc_id) = saved_doc {
            self.flush_document_now(doc_id, cx);
        }

        self.dictation_ui.phase = heard.phase;
        self.dictation_ui.apply_levels(heard.phase, heard.levels);
        self.dictation_ui.preview = if active { self.dictation_preview() } else { String::new() };
        self.sync_dictation_preview(active);

        if heard.phase == Phase::Off {
            self.dictation_ui.target = None;
            self.dictation_ui.sources.clear();
            self.dictation_ui.drafts = Default::default();
            self.dictation_ui.preview.clear();
            self.dictation_ui.levels.clear();
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn dictation_append_final(&mut self, source: Option<Source>, text: &str) -> Option<DocumentId> {
        let target = self.dictation_ui.target.as_ref()?.clone();
        let label = self.source_label(source);
        if self.state.views.get(&target.tab).is_some_and(|view| view.doc_id == target.doc)
            && self.state.documents.contains_key(&target.doc)
        {
            let piece = {
                let before = self.dictation_before_caret(&target);
                dictation_joined(&before, label.as_deref(), text)
            };
            if self.dictation_insert(&target, &piece) {
                return Some(target.doc);
            }
        }
        // Fallback when the target tab was closed during dictation: append directly on disk.
        let existing = std::fs::read_to_string(&target.path).unwrap_or_default();
        let tail_start = existing
            .char_indices()
            .rev()
            .nth(256)
            .map_or(0, |(idx, _)| idx);
        let piece = dictation_joined(&existing[tail_start..], label.as_deref(), text);
        let updated = format!("{existing}{piece}");
        if let Some(parent) = target.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(error) = std::fs::write(&target.path, updated) {
            eprintln!("[dictation] failed to write background note {}: {error}", target.path.display());
        }
        None
    }

    fn dictation_insert(&mut self, target: &Target, text: &str) -> bool {
        let is_active_doc = self.state.active_doc_id() == Some(target.doc);
        let Some(view) = self.state.views.get_mut(&target.tab) else { return false };
        let Some(doc) = self.state.documents.get_mut(&target.doc) else { return false };
        if view.doc_id != target.doc {
            return false;
        }
        // When writing into a background tab, always append at the end of the note.
        if !is_active_doc {
            let end = doc.len();
            view.cursor_offset = end;
            view.selection_anchor = None;
        }
        let (_, note_edit, edit_event) = view.insert_text(doc, text);
        self.state.dispatch_edit_event(&edit_event, &note_edit);
        if is_active_doc {
            self.need_reveal_cursor = true;
        }
        true
    }

    fn source_label(&self, source: Option<Source>) -> Option<String> {
        source.map(|source| {
            let key = match source {
                Source::Microphone => "microphone",
                Source::System => "system",
            };
            format!("**{}:** ", self.t(&format!("dictation.settings.source.{key}")))
        })
    }

    fn dictation_preview(&self) -> String {
        let Some(target) = self.dictation_ui.target.as_ref() else { return String::new() };
        let before = self.dictation_before_caret(target);
        let sources = &self.dictation_ui.sources;
        let many = sources.len() > 1;
        let mut context = before;
        let mut preview = String::new();
        for (lane, text) in self.dictation_ui.drafts.iter().enumerate().filter(|(_, text)| !text.is_empty()) {
            let label = many.then(|| {
                let key = match sources[lane] {
                    Source::Microphone => "microphone",
                    Source::System => "system",
                };
                format!("**{}:** ", self.t(&format!("dictation.settings.source.{key}")))
            });
            let piece = dictation_joined(&context, label.as_deref(), text);
            context.push_str(&piece);
            preview.push_str(&piece);
        }
        preview
    }

    fn dictation_before_caret(&self, target: &Target) -> String {
        let Some(view) = self.state.views.get(&target.tab) else { return String::new() };
        let Some(doc) = self.state.documents.get(&target.doc) else { return String::new() };
        let at = if self.state.active_doc_id() == Some(target.doc) {
            view.cursor_offset.min(doc.len())
        } else {
            doc.len()
        };
        let line = doc.line_of_byte(at);
        let start = doc.line_start_byte(line.saturating_sub(2));
        doc.slice_to_string(start..at)
    }

    fn dictation_terms(&self, doc_id: DocumentId) -> Vec<String> {
        let Some(doc) = self.state.documents.get(&doc_id) else { return Vec::new() };
        let text = doc.slice_to_string(0..doc.len().min(128 * 1024));
        let links = text.split("[[").skip(1).filter_map(|part| part.split_once("]]")).map(|(target, _)| target.split(['|', '#', '/']).next_back().unwrap_or_default());
        let mut terms: Vec<String> = Vec::new();
        for word in std::iter::once(doc.title.as_str()).chain(links).flat_map(|part| part.split(|c: char| !c.is_alphanumeric())) {
            if word.chars().count() >= 3 && !terms.iter().any(|term| term == word) {
                terms.push(word.to_owned());
            }
            if terms.len() >= 32 {
                break;
            }
        }
        terms.sort_by_key(|term| !term.chars().any(|c| c.is_ascii_alphabetic()));
        terms
    }

    pub(crate) fn finish_dictation(&mut self, cx: &mut Context<Self>) {
        if self.dictation_ui.phase == Phase::Off && self.dictation_ui.target.is_none() {
            return;
        }
        self.dictation.stop();
        self.dictation.close();
        self.poll_dictation(cx);
        self.dictation_ui.target = None;
        self.dictation_ui.sources.clear();
        self.dictation_ui.drafts = Default::default();
        self.dictation_ui.preview.clear();
        self.dictation_ui.levels.clear();
        self.dictation_ui.phase = Phase::Off;
        cx.notify();
    }

    pub(crate) fn render_dictation_controls(&self, leaf_id: Option<LeafId>, theme: &Theme, cx: &Context<Self>) -> gpui::AnyElement {
        let active_leaf = leaf_id.is_none_or(|leaf| leaf == self.state.workspace.active_leaf);
        let config = &self.config.dictation;
        let phase = self.dictation_ui.phase;
        if !active_leaf
            || !crate::speech::supported()
            || (phase == Phase::Off && (!config.show_button || self.state.active_doc_id().is_none()))
        {
            return div().into_any_element();
        }

        let icon = if phase == Phase::Off { icons::ICON_MIC } else { icons::ICON_SQUARE };
        let color = if phase == Phase::Off { theme.text_muted } else { rgb(DICTATION_RED) };
        let main = div()
            .id("btn-dictation-toggle")
            .flex()
            .items_center()
            .justify_center()
            .w(px(28.0))
            .h(px(28.0))
            .rounded_md()
            .cursor_pointer()
            .hover(|hover| hover.bg(theme.bg_hover))
            .child(icons::icon(icon, 16.0, color))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_dictation(window, cx)));

        let pause = (phase != Phase::Off).then(|| {
            let icon = if phase == Phase::Paused { icons::ICON_PLAY } else { icons::ICON_PAUSE };
            div()
                .id("btn-dictation-pause")
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.0))
                .h(px(28.0))
                .rounded_md()
                .cursor_pointer()
                .hover(|hover| hover.bg(theme.bg_hover))
                .child(icons::icon(icon, 15.0, theme.text_muted))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_dictation_pause(cx)))
        });

        let away_label = (phase != Phase::Off && !self.is_viewing_dictation_target())
            .then(|| self.dictation_ui.target.as_ref())
            .flatten()
            .map(|target| {
                let name = shorten_title(&target.title);
                let text = self.t_fmt("dictation.writingTo", &[&name]);
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .px_1p5()
                    .max_w(px(200.0))
                    .truncate()
                    .child(text)
            });

        let levels = (phase != Phase::Off).then(|| self.render_dictation_levels(theme));

        div()
            .flex()
            .items_center()
            .gap_0p5()
            .children(away_label)
            .children(levels)
            .child(main)
            .children(pause)
            .into_any_element()
    }

    fn render_dictation_levels(&self, theme: &Theme) -> gpui::Div {
        // Before the first audio frame (and while paused, when the worker
        // clears its levels) keep a zeroed meter for every active source, so
        // the control row never changes its width.
        let levels = if self.dictation_ui.levels.is_empty() {
            self.dictation_ui
                .sources
                .iter()
                .map(|&source| Level {
                    source,
                    value: 0,
                    lost: false,
                    devices: Vec::new(),
                })
                .collect()
        } else {
            self.dictation_ui.levels.clone()
        };
        let mut lanes = div().flex().items_end().gap_1();
        for level in &levels {
            let icon = match (level.source, level.lost) {
                (Source::Microphone, false) => icons::ICON_MIC,
                (Source::Microphone, true) => icons::ICON_MIC_OFF,
                (Source::System, false) => icons::ICON_SPEAKER,
                (Source::System, true) => icons::ICON_SPEAKER_OFF,
            };
            let icon_color = if level.lost {
                theme.text_muted
            } else if level.source == Source::Microphone {
                match self.dictation_ui.phase {
                    Phase::Listening => rgb(DICTATION_RED),
                    Phase::Paused => rgb(DICTATION_AMBER),
                    _ => theme.text_secondary,
                }
            } else {
                theme.text_secondary
            };
            let mut bars = div().flex().items_end().gap(px(1.0)).h(px(14.0));
            for segment in 0..LEVEL_SEGMENTS {
                let height = 3.0 + f32::from(segment) * 1.7;
                let lit = !level.lost && segment < level.value;
                bars = bars.child(
                    div()
                        .w(px(3.0))
                        .h(px(height))
                        .rounded(px(1.0))
                        .bg(if lit { rgb(DICTATION_RED) } else { theme.text_muted }),
                );
            }
            lanes = lanes.child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(3.0))
                    .child(icons::icon(icon, 12.0, icon_color))
                    .child(bars),
            );
        }
        lanes
    }

    pub(crate) fn dictation_status_text(&self) -> Option<String> {
        let phase = match self.dictation_ui.phase {
            Phase::Off => return None,
            Phase::Loading => self.t("dictation.phase.loading"),
            Phase::Listening => self.t("dictation.phase.listening"),
            Phase::Paused => self.t("dictation.phase.paused"),
        };
        let source = match self.dictation_ui.sources.as_slice() {
            [Source::Microphone] => self.t("dictation.settings.source.microphone"),
            [Source::System] => self.t("dictation.settings.source.system"),
            [_, _] => self.t("dictation.settings.source.both"),
            [] => return None,
            _ => self.t("dictation.settings.source.both"),
        };
        let mut text = format!("{phase} · {source}");
        if let Some(target) = self.dictation_ui.target.as_ref().filter(|_| !self.is_viewing_dictation_target()) {
            let name = shorten_title(&target.title);
            text.push_str(" · ");
            text.push_str(&self.t_fmt("dictation.writingTo", &[&name]));
        }
        if matches!(self.dictation_ui.phase, Phase::Listening) && !self.config.dictation.inline_preview {
            let preview = self.dictation_ui.preview.replace("**", "").replace(['\n', '\r'], " ");
            let preview = preview.trim();
            text.push_str(" — ");
            if preview.is_empty() {
                text.push_str(&self.t("dictation.phase.waiting"));
            } else {
                text.push_str(preview);
            }
        }
        Some(text)
    }

    /// The underlined draft painted in the editor, when the option is enabled.
    pub(crate) fn dictation_inline_preview(&self) -> Option<String> {
        if !self.config.dictation.inline_preview {
            return None;
        }
        if !matches!(self.dictation_ui.phase, Phase::Listening | Phase::Paused) {
            return None;
        }
        let preview = self.dictation_ui.preview.replace("**", "").replace(['\n', '\r'], " ");
        let preview = preview.trim();
        (!preview.is_empty()).then(|| preview.to_owned())
    }

    /// Publishes the draft into the target editor's visual window. The window
    /// rebuild reflows the caret line and everything below it, so the draft
    /// occupies real text columns instead of floating over the document.
    fn sync_dictation_preview(&mut self, active: bool) {
        let Some(target) = self.dictation_ui.target.as_ref() else { return };
        let preview = if active { self.dictation_inline_preview() } else { None };
        let next = match self
            .state
            .views
            .get(&target.tab)
            .zip(self.state.documents.get(&target.doc))
        {
            Some((view, doc)) => {
                let (line, col) = view.line_col(doc);
                let selected = view.selection_range(doc.len()).is_some()
                    || view.block_selection.is_some()
                    || view.table_cell_selection.is_some();
                if selected { None } else { preview.map(|text| (line, col, text)) }
            }
            // The document or tab is gone; drop the draft instead of leaving
            // it spliced into a stale view.
            None => None,
        };
        if let Some(view) = self.state.views.get_mut(&target.tab) {
            if view.dictation_preview != next {
                view.dictation_preview = next;
                view.visual_cache_dirty = true;
            }
        }
    }
}

fn shorten_title(name: &str) -> String {
    const LONGEST: usize = 28;
    match name.char_indices().nth(LONGEST) {
        Some((at, _)) => format!("{}…", name[..at].trim_end()),
        None => name.to_owned(),
    }
}

fn dictation_joined(before: &str, label: Option<&str>, text: &str) -> String {
    let line = before.rsplit('\n').next().unwrap_or_default();
    match label {
        Some(label) if !line.starts_with(label) => {
            let breaks = if before.is_empty() {
                2
            } else {
                before.chars().rev().take_while(|&c| c == '\n').count().min(2)
            };
            format!("{}{label}{text}", &"\n\n"[breaks..])
        }
        _ if before.chars().next_back().is_some_and(|c| !c.is_whitespace()) => format!(" {text}"),
        _ => text.to_owned(),
    }
}

#[cfg(test)]
#[path = "dictation_tests.rs"]
mod tests;
