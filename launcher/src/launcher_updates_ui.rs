//! UGN's own release notices; updating always starts with the player's choice.
use super::*;
use horizon_launcher::launcher_updates::{self, Release, UpdateStatus};

#[derive(Clone, Default)]
enum CheckState {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Release),
    Failed(String),
}

#[derive(Clone, Default)]
pub(super) struct LauncherUpdatesUi {
    state: CheckState,
    dismissed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Check,
    Update,
    NotNow,
    Review,
}

impl LauncherUpdatesUi {
    fn begin_check(&mut self) -> bool {
        if matches!(self.state, CheckState::Checking) {
            return false;
        }
        self.state = CheckState::Checking;
        self.dismissed = false;
        true
    }

    fn finish_check(&mut self, result: Result<UpdateStatus, String>) {
        self.state = match result {
            Ok(UpdateStatus::UpToDate) => CheckState::Current,
            Ok(UpdateStatus::Available(release)) => CheckState::Available(release),
            Err(message) => CheckState::Failed(message),
        };
    }

    /// Returning a URL is possible only for an explicit Update on validated metadata.
    fn choose(&mut self, action: Action) -> Option<String> {
        if let CheckState::Available(release) = &self.state {
            match action {
                Action::Update if !self.dismissed => {
                    self.dismissed = true;
                    return Some(release.download_url().to_string());
                }
                Action::NotNow => self.dismissed = true,
                Action::Review => self.dismissed = false,
                Action::Check | Action::Update => {}
            }
        }
        None
    }
}

impl Launcher {
    pub(super) fn check_ugn_launcher_update(&mut self, cx: &mut Context<Self>) {
        // Automatic checks have a startup-only opt-out. A manual check remains available.
        // Neither path uses the disabled upstream executable-replacement mechanism.
        if cfg!(test) || specimen::wanted() || !self.launcher_updates.begin_check() {
            return;
        }
        let task = cx
            .background_executor()
            .spawn(async { launcher_updates::check() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.launcher_updates.finish_check(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn ugn_launcher_update_bar(&self, cx: &mut Context<Self>) -> Div {
        let controls = controls(&self.launcher_updates, &self.theme)
            .into_iter()
            .map(|(action, control)| {
                control
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if action == Action::Check {
                            this.check_ugn_launcher_update(cx);
                        } else if let Some(url) = this.launcher_updates.choose(action) {
                            cx.open_url(&url);
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        bar(&self.launcher_updates, &self.theme, controls)
    }
}

fn controls(state: &LauncherUpdatesUi, theme: &Theme) -> Vec<(Action, Stateful<Div>)> {
    let check = || {
        (
            Action::Check,
            button(
                "ugn-launcher-check-update",
                if matches!(state.state, CheckState::Failed(_)) {
                    "Retry update check"
                } else {
                    "Check for updates"
                },
                Kind::Ghost,
                theme,
            )
            .debug_selector(|| "ugn-launcher-check-update".into()),
        )
    };
    match &state.state {
        CheckState::Checking => Vec::new(),
        CheckState::Available(_) if !state.dismissed => vec![
            (
                Action::Update,
                button(
                    "ugn-launcher-update",
                    "Update launcher",
                    Kind::Primary,
                    theme,
                )
                .debug_selector(|| "ugn-launcher-update".into()),
            ),
            (
                Action::NotNow,
                button("ugn-launcher-update-later", "Not now", Kind::Ghost, theme)
                    .debug_selector(|| "ugn-launcher-update-later".into()),
            ),
        ],
        CheckState::Available(_) => vec![
            (
                Action::Review,
                button(
                    "ugn-launcher-review-update",
                    "Review update",
                    Kind::Secondary,
                    theme,
                )
                .debug_selector(|| "ugn-launcher-review-update".into()),
            ),
            check(),
        ],
        _ => vec![check()],
    }
}

fn bar(state: &LauncherUpdatesUi, theme: &Theme, controls: Vec<AnyElement>) -> Div {
    let message = match &state.state {
        CheckState::Idle => trf(
            "UGN Worlds Launcher {version}",
            &[("version", launcher_updates::CURRENT_VERSION)],
        ),
        CheckState::Checking => tr("Checking for launcher updates…").to_string(),
        CheckState::Current => trf(
            "Up to date · {version}",
            &[("version", launcher_updates::CURRENT_VERSION)],
        ),
        CheckState::Available(release) => trf(
            "Launcher update available · {version}",
            &[("version", release.version())],
        ),
        CheckState::Failed(_) => tr("Unable to check for launcher updates").to_string(),
    };
    let expanded = matches!(state.state, CheckState::Available(_)) && !state.dismissed;
    let line = div()
        .id("ugn-launcher-update-status")
        .min_w_0()
        .text_size(px(12.))
        .text_color(if expanded { theme.ink } else { theme.muted })
        .child(message)
        .when_some(
            match &state.state {
                CheckState::Failed(error) => Some(error.clone()),
                _ => None,
            },
            |line, error| line.tooltip(glass_ui::tip(error)),
        );
    div()
        .debug_selector(|| "ugn-launcher-updates".into())
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .flex_none()
        .px(px(18.))
        .py(px(6.))
        .bg(theme.side)
        .border_b_1()
        .border_color(theme.rule)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(line)
                .child(div().flex().flex_wrap().min_w_0().items_center().gap(px(8.)).children(controls)),
        )
        .when(expanded, |bar| {
            bar.child(
                div()
                    .debug_selector(|| "ugn-launcher-update-question".into())
                    .mt(px(4.))
                    .text_size(px(12.))
                    .text_color(theme.muted)
                    .child(tr("Download the new Windows installer now? Save your game and close the launcher before running it.")),
            )
        })
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    use gpui::{TestAppContext, WindowAppearance};

    const NEXT_DOWNLOAD: &str = "https://github.com/Universal-Gaming/UGN-Launcher/releases/download/ugn-worlds-preview-10-20261215/UGN-Worlds-Setup-Windows-x64.exe";

    fn available() -> Result<UpdateStatus, String> {
        launcher_updates::check_metadata(
            &serde_json::to_vec(&serde_json::json!({
                "schema_version": 1,
                "version": "0.1.0-preview.10",
                "platform": "windows-x64",
                "filename": "UGN-Worlds-Setup-Windows-x64.exe",
                "download_url": NEXT_DOWNLOAD,
                "release_url": "https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-preview-10-20261215",
                "sha256": "08fa7f4ea995adb8b062b0cf1d444c91ad2e90cf727cf37e5c9c64bb2dff7b1f",
                "bytes": 328958759,
                "source_revision": "4a81cd698ff475186f13dabb8084fc5839ec8035",
                "source_url": "https://github.com/Universal-Gaming/UGN-Worlds/tree/4a81cd698ff475186f13dabb8084fc5839ec8035",
                "source_download_url": "https://github.com/Universal-Gaming/UGN-Launcher/releases/download/ugn-worlds-preview-10-20261215/UGN-Worlds-Source-4a81cd698f.zip",
                "unsigned": true
            }))
            .unwrap(),
        )
    }

    struct Fixture {
        state: LauncherUpdatesUi,
        urls: Vec<String>,
        plays: usize,
    }

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = theme::from_settings(&Settings::default(), WindowAppearance::Dark);
            let controls = controls(&self.state, &theme)
                .into_iter()
                .map(|(action, control)| {
                    control
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if action == Action::Check {
                                this.state.begin_check();
                            } else if let Some(url) = this.state.choose(action) {
                                this.urls.push(url);
                            }
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();
            div()
                .w(px(320.))
                .flex()
                .flex_col()
                .child(bar(&self.state, &theme, controls))
                .child(
                    button("test-play", "Play", Kind::Primary, &theme)
                        .debug_selector(|| "test-play".into())
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.plays += 1;
                            cx.notify();
                        })),
                )
        }
    }

    #[gpui::test]
    async fn startup_offer_requires_choice_and_can_be_deferred_then_reviewed(
        cx: &mut TestAppContext,
    ) {
        let (view, window) = cx.add_window_view(|_, _| {
            let mut state = LauncherUpdatesUi::default();
            assert!(state.begin_check());
            assert!(!state.begin_check());
            state.finish_check(available());
            Fixture {
                state,
                urls: Vec::new(),
                plays: 0,
            }
        });
        window.run_until_parked();
        assert!(window
            .debug_bounds("ugn-launcher-update-question")
            .is_some());
        view.read_with(window, |state, _| assert!(state.urls.is_empty()));
        let panel = window.debug_bounds("ugn-launcher-updates").unwrap();
        for id in ["ugn-launcher-update", "ugn-launcher-update-later"] {
            let control = window.debug_bounds(id).unwrap();
            assert!(control.left() >= panel.left() && control.right() <= panel.right());
        }
        let later = window.debug_bounds("ugn-launcher-update-later").unwrap();
        window.simulate_click(later.center(), Default::default());
        window.run_until_parked();
        assert!(window.debug_bounds("ugn-launcher-update").is_none());
        view.read_with(window, |state, _| assert!(state.urls.is_empty()));
        let review = window.debug_bounds("ugn-launcher-review-update").unwrap();
        window.simulate_click(review.center(), Default::default());
        window.run_until_parked();
        let update = window.debug_bounds("ugn-launcher-update").unwrap();
        window.simulate_click(update.center(), Default::default());
        window.run_until_parked();
        view.read_with(window, |state, _| assert_eq!(state.urls, [NEXT_DOWNLOAD]));
    }

    #[gpui::test]
    async fn current_and_offline_statuses_keep_play_available_and_retry_never_opens_a_url(
        cx: &mut TestAppContext,
    ) {
        let (view, window) = cx.add_window_view(|_, _| {
            let mut state = LauncherUpdatesUi::default();
            state.finish_check(Ok(UpdateStatus::UpToDate));
            Fixture {
                state,
                urls: Vec::new(),
                plays: 0,
            }
        });
        window.run_until_parked();
        assert!(window.debug_bounds("ugn-launcher-update").is_none());
        view.update(window, |this, cx| {
            this.state
                .finish_check(Err("Isolated network unavailable".into()));
            cx.notify();
        });
        window.run_until_parked();
        let retry = window.debug_bounds("ugn-launcher-check-update").unwrap();
        window.simulate_click(retry.center(), Default::default());
        window.run_until_parked();
        let play = window.debug_bounds("test-play").unwrap();
        window.simulate_click(play.center(), Default::default());
        window.run_until_parked();
        view.read_with(window, |this, _| {
            assert!(matches!(this.state.state, CheckState::Checking));
            assert!(this.urls.is_empty());
            assert_eq!(this.plays, 1);
        });
    }
}
