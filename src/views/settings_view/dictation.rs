use super::*;
use crate::dictation::{Chosen, DownloadError, Progress, Source};
use crate::speech::Tier;
use crate::views::tab_list::{TabEntry, TabListEvent, TabListPopup, ROW_HEIGHT};

/// Which dictation setting the shared picker is editing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictationSelect {
    Model,
    Source,
    Microphone,
    Playback,
}

impl DictationSelect {
    fn id(self) -> &'static str {
        match self {
            Self::Model => "dictation-model-select",
            Self::Source => "dictation-source-select",
            Self::Microphone => "dictation-microphone-select",
            Self::Playback => "dictation-playback-select",
        }
    }

    fn popup_id(self) -> &'static str {
        match self {
            Self::Model => "dictation-model-popup",
            Self::Source => "dictation-source-popup",
            Self::Microphone => "dictation-microphone-popup",
            Self::Playback => "dictation-playback-popup",
        }
    }
}

impl SettingsView {
    pub(super) fn render_dictation_tab(&self, cx: &Context<Self>) -> gpui::Div {
        let config = &self.config;
        let english = !crate::i18n::is_russian(&config.ui.language);
        let tier = Tier::from_key(&config.dictation.model);
        let installed = self.dictation.installed(english);
        let progress = self.dictation.progress();
        let target = self.sync_bytes(tier.installed_bytes(english));
        let disk = self.sync_bytes(self.dictation.disk());

        let description = match &progress {
            Progress::Running { done, total } => {
                let percent = done.saturating_mul(100) / total.max(&1);
                self.t_fmt(
                    "dictation.settings.downloading",
                    &[&percent.to_string(), &self.sync_bytes(*done), &self.sync_bytes(*total)],
                )
            }
            Progress::Failed(error) => self.dictation_error(error),
            Progress::Idle => match installed {
                None => self.t_fmt("dictation.settings.notInstalled", &[&target]),
                Some(current) if current == tier => {
                    let installed = self.t_fmt("dictation.settings.installed", &[&disk]);
                    let start = self.t_fmt("dictation.settings.start", &["Ctrl+Shift+D"]);
                    format!("{installed} {start}")
                }
                Some(_) => self.t_fmt("dictation.settings.other", &[&disk, &target]),
            },
        };

        let mut buttons: Vec<gpui::AnyElement> = Vec::new();
        match &progress {
            Progress::Running { .. } => buttons.push(self.sync_button(
                "dictation-cancel",
                self.t("common.cancel"),
                false,
            ).on_click(cx.listener(|this, _, _, cx| {
                this.dictation.cancel();
                cx.notify();
            })).into_any_element()),
            Progress::Failed(_) => buttons.push(self.sync_button(
                "dictation-retry",
                self.t("dictation.settings.retry"),
                true,
            ).on_click(cx.listener(move |this, _, _, cx| {
                this.dictation.download(tier, english);
                cx.notify();
            })).into_any_element()),
            Progress::Idle => match installed {
                None => buttons.push(self.sync_button(
                    "dictation-download",
                    self.t("dictation.settings.download"),
                    true,
                ).on_click(cx.listener(move |this, _, _, cx| {
                    this.dictation.download(tier, english);
                    cx.notify();
                })).into_any_element()),
                Some(current) if current == tier => buttons.push(self.sync_button(
                    "dictation-remove",
                    self.t("dictation.settings.remove"),
                    false,
                ).on_click(cx.listener(|this, _, _, cx| {
                    if let Err(error) = this.dictation.remove() {
                        eprintln!("[dictation] models were not removed: {error}");
                    }
                    cx.notify();
                })).into_any_element()),
                Some(_) => {
                    buttons.push(self.sync_button(
                        "dictation-apply",
                        self.t("dictation.settings.apply"),
                        true,
                    ).on_click(cx.listener(move |this, _, _, cx| {
                        this.dictation.download(tier, english);
                        cx.notify();
                    })).into_any_element());
                    buttons.push(self.sync_button(
                        "dictation-remove",
                        self.t("dictation.settings.remove"),
                        false,
                    ).on_click(cx.listener(|this, _, _, cx| {
                        if let Err(error) = this.dictation.remove() {
                            eprintln!("[dictation] models were not removed: {error}");
                        }
                        cx.notify();
                    })).into_any_element());
                }
            },
        }

        let actions = div().flex().items_center().gap_2().children(buttons);
        let mut rows = vec![
            self.render_setting_row_with_id(
                Some("dictation.model"),
                &self.t("dictation.settings.model"),
                Some(&self.t("dictation.settings.modelHint")),
                self.render_dictation_select(
                    DictationSelect::Model,
                    self.t(&format!("dictation.settings.tier.{}", tier.key())),
                    cx,
                ),
                cx,
            ),
            self.render_setting_row_with_id(
                None,
                &self.t("dictation.settings.models"),
                Some(&description),
                actions,
                cx,
            ),
            self.render_setting_row_with_id(
                Some("dictation.source"),
                &self.t("dictation.settings.source.label"),
                Some(&self.t("dictation.settings.sourceHint")),
                self.render_dictation_select(
                    DictationSelect::Source,
                    self.t(&format!(
                        "dictation.settings.source.{}",
                        Source::key(&config.dictation.source)
                    )),
                    cx,
                ),
                cx,
            ),
            self.render_setting_row_with_id(
                Some("dictation.microphone"),
                &self.t("dictation.settings.microphone"),
                Some(&self.t("dictation.settings.microphoneHint")),
                self.render_dictation_select(
                    DictationSelect::Microphone,
                    self.dictation_device_label(true),
                    cx,
                ),
                cx,
            ),
        ];
        if Source::PICKS_OUTPUT {
            rows.push(self.render_setting_row_with_id(
                Some("dictation.playback"),
                &self.t("dictation.settings.playback"),
                Some(&self.t("dictation.settings.playbackHint")),
                self.render_dictation_select(
                    DictationSelect::Playback,
                    self.dictation_device_label(false),
                    cx,
                ),
                cx,
            ));
        }
        rows.extend([
            self.render_setting_row_with_id(
                Some("dictation.showButton"),
                &self.t("dictation.settings.showButton"),
                Some(&self.t("dictation.settings.showButtonHint")),
                self.render_toggle_switch(config.dictation.show_button)
                    .id("dictation-show-button")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.config.dictation.show_button = !this.config.dictation.show_button;
                        this.save_settings(cx);
                    })),
                cx,
            ),
            self.render_setting_row_with_id(
                Some("dictation.inlinePreview"),
                &self.t("dictation.settings.inlinePreview"),
                Some(&self.t("dictation.settings.inlinePreviewHint")),
                self.render_toggle_switch(config.dictation.inline_preview)
                    .id("dictation-inline-preview")
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.config.dictation.inline_preview = !this.config.dictation.inline_preview;
                        this.save_settings(cx);
                    })),
                cx,
            ),
        ]);

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(self.render_settings_card(&self.t("dictation.settings.title"), rows))
    }

    fn dictation_device_label(&self, microphone: bool) -> String {
        let devices = self.dictation.audio_devices();
        let (list, selected, default_key) = if microphone {
            (&devices.inputs, &self.config.dictation.microphone, "dictation.settings.systemDefault")
        } else {
            (&devices.outputs, &self.config.dictation.playback, "dictation.settings.allOutputs")
        };
        list.iter()
            .find(|device| &device.id == selected)
            .map(|device| device.name.clone())
            .unwrap_or_else(|| self.t(default_key))
    }

    fn dictation_error(&self, error: &DownloadError) -> String {
        match error {
            DownloadError::Unsupported => self.t("dictation.settings.unsupported"),
            DownloadError::Network(message) => self.t_fmt("dictation.settings.network", &[message]),
            DownloadError::Corrupt(url) => self.t_fmt("dictation.settings.corrupt", &[url]),
            DownloadError::Disk(message) => self.t_fmt("dictation.settings.disk", &[message]),
            DownloadError::Thread(message) => self.t_fmt("dictation.settings.thread", &[message]),
        }
    }

    fn render_dictation_select(
        &self,
        field: DictationSelect,
        label: String,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let popup = self
            .dictation_popup
            .as_ref()
            .filter(|(open, _)| *open == field)
            .map(|(_, popup)| popup.clone());
        div()
            .relative()
            .child(
                div()
                    .id(field.id())
                    .cursor_pointer()
                    .child(self.render_select_pill(&label))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this
                            .dictation_popup
                            .as_ref()
                            .is_some_and(|(open, _)| *open == field)
                        {
                            this.close_dictation_popup(cx);
                        } else {
                            this.open_dictation_popup(field, window, cx);
                        }
                    })),
            )
            .when_some(popup, |parent, popup| {
                parent.child(
                    gpui::deferred(
                        div()
                            .id(field.popup_id())
                            .absolute()
                            .top_full()
                            .right_0()
                            .mt_1()
                            .child(popup),
                    ),
                )
            })
    }

    pub(super) fn open_dictation_popup(
        &mut self,
        field: DictationSelect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = match field {
            DictationSelect::Model => Tier::ALL
                .iter()
                .map(|tier| TabEntry {
                    id: Tier::ALL.iter().position(|item| item == tier).unwrap_or(0),
                    title: SharedString::from(self.t(&format!("dictation.settings.tier.{}", tier.key()))),
                    subtitle: None,
                    icon: icons::ICON_MIC,
                    font_family: None,
                    dot_color: None,
                    trailing_icon: None,
                })
                .collect::<Vec<_>>(),
            DictationSelect::Source => Source::CHOICES
                .iter()
                .enumerate()
                .map(|(id, key)| TabEntry {
                    id,
                    title: SharedString::from(self.t(&format!("dictation.settings.source.{key}"))),
                    subtitle: None,
                    icon: match *key {
                        "system" => icons::ICON_SPEAKER,
                        "both" => icons::ICON_LAYERS,
                        _ => icons::ICON_MIC,
                    },
                    font_family: None,
                    dot_color: None,
                    trailing_icon: None,
                })
                .collect::<Vec<_>>(),
            DictationSelect::Microphone => std::iter::once(TabEntry {
                id: 0,
                title: SharedString::from(self.t("dictation.settings.systemDefault")),
                subtitle: None,
                icon: icons::ICON_MIC,
                font_family: None,
                dot_color: None,
                trailing_icon: None,
            })
            .chain(self.dictation.audio_devices().inputs.into_iter().enumerate().map(|(id, device)| TabEntry {
                id: id + 1,
                title: SharedString::from(device.name),
                subtitle: None,
                icon: icons::ICON_MIC,
                font_family: None,
                dot_color: None,
                trailing_icon: None,
            }))
            .collect::<Vec<_>>(),
            DictationSelect::Playback => std::iter::once(TabEntry {
                id: 0,
                title: SharedString::from(self.t("dictation.settings.allOutputs")),
                subtitle: None,
                icon: icons::ICON_SPEAKER,
                font_family: None,
                dot_color: None,
                trailing_icon: None,
            })
            .chain(self.dictation.audio_devices().outputs.into_iter().enumerate().map(|(id, device)| TabEntry {
                id: id + 1,
                title: SharedString::from(device.name),
                subtitle: None,
                icon: icons::ICON_SPEAKER,
                font_family: None,
                dot_color: None,
                trailing_icon: None,
            }))
            .collect::<Vec<_>>(),
        };
        let active = match field {
            DictationSelect::Model => Tier::ALL
                .iter()
                .position(|tier| *tier == Tier::from_key(&self.config.dictation.model))
                .unwrap_or(0),
            DictationSelect::Source => Source::CHOICES
                .iter()
                .position(|key| *key == Source::key(&self.config.dictation.source))
                .unwrap_or(0),
            DictationSelect::Microphone => self
                .dictation
                .audio_devices()
                .inputs
                .iter()
                .position(|device| device.id == self.config.dictation.microphone)
                .map_or(0, |at| at + 1),
            DictationSelect::Playback => self
                .dictation
                .audio_devices()
                .outputs
                .iter()
                .position(|device| device.id == self.config.dictation.playback)
                .map_or(0, |at| at + 1),
        };
        let theme = self.theme.clone();
        let popup = cx.new(|cx| {
            TabListPopup::new(
                entries,
                Some(active),
                theme,
                None,
                Some(px(ROW_HEIGHT * 10.0)),
                Some(50.0),
                cx,
            )
        });
        let subscription = cx.subscribe_in(
            &popup,
            window,
            move |this, _popup, event: &TabListEvent, _window, cx| {
                match event {
                    TabListEvent::Activate(id) => {
                        match field {
                            DictationSelect::Model => {
                                if let Some(tier) = Tier::ALL.get(*id) {
                                    this.config.dictation.model = tier.key().to_owned();
                                }
                            }
                            DictationSelect::Source => {
                                if let Some(key) = Source::CHOICES.get(*id) {
                                    this.config.dictation.source = (*key).to_owned();
                                }
                            }
                            DictationSelect::Microphone => {
                                this.config.dictation.microphone = if *id == 0 {
                                    String::new()
                                } else {
                                    this.dictation
                                        .audio_devices()
                                        .inputs
                                        .get(*id - 1)
                                        .map(|device| device.id.clone())
                                        .unwrap_or_default()
                                };
                                this.dictation.choose(Chosen {
                                    microphone: this.config.dictation.microphone.clone(),
                                    playback: this.config.dictation.playback.clone(),
                                });
                            }
                            DictationSelect::Playback => {
                                this.config.dictation.playback = if *id == 0 {
                                    String::new()
                                } else {
                                    this.dictation
                                        .audio_devices()
                                        .outputs
                                        .get(*id - 1)
                                        .map(|device| device.id.clone())
                                        .unwrap_or_default()
                                };
                                this.dictation.choose(Chosen {
                                    microphone: this.config.dictation.microphone.clone(),
                                    playback: this.config.dictation.playback.clone(),
                                });
                            }
                        }
                        this.save_settings(cx);
                        this.close_dictation_popup(cx);
                    }
                    TabListEvent::Dismiss => this.close_dictation_popup(cx),
                    TabListEvent::FoldTabs
                    | TabListEvent::BookmarkTabs
                    | TabListEvent::CloseAllTabs => {}
                }
            },
        );

        window.focus(&popup.read(cx).focus_handle());
        self.dictation_popup = Some((field, popup));
        self.dictation_popup_subscription = Some(subscription);
        cx.notify();
    }

    pub(super) fn close_dictation_popup(&mut self, cx: &mut Context<Self>) {
        if self.dictation_popup.take().is_none() {
            return;
        }
        self.dictation_popup_subscription = None;
        cx.notify();
    }
}

impl Drop for SettingsView {
    fn drop(&mut self) {
        self.dictation.watch(false);
    }
}
