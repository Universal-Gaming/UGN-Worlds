//! An approved online provider is separate from UGN identity and local preview.
//! Only public configuration/status reaches the view; credentials stay in that provider.
use super::*;
use horizon_launcher::online_files::{self, Detection};
use horizon_launcher::online_provider::{self, ConfigurationStatus};
use std::process::Stdio;

#[derive(Clone, Copy)]
pub(super) enum Placement {
    Home,
    Multiplayer,
}

impl Placement {
    fn ids(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Home => (
                "ugn-online-home",
                "ugn-online-home-join",
                "ugn-online-home-refresh",
                "ugn-online-home-account",
            ),
            Self::Multiplayer => (
                "ugn-online-multiplayer",
                "ugn-online-multiplayer-join",
                "ugn-online-multiplayer-refresh",
                "ugn-online-multiplayer-account",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Play,
    Join,
    Account,
    FinishSetup,
    Refresh,
    DetectFiles,
    BrowseFiles,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Play,
    Server(&'static str),
    Account,
    SetupAccount,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Reach {
    #[default]
    Unchecked,
    Checking,
    Online {
        players: u64,
        max: u64,
    },
    Unreachable,
}

#[derive(Clone, Default)]
pub(super) struct OnlineProviderUi {
    configuration: Option<ConfigurationStatus>,
    checking: bool,
    reach: Reach,
    opening: bool,
    running: bool,
    local_game_active: bool,
    setup_available: bool,
    setup_ready: bool,
    setup_finishing: bool,
    setup_progress: Option<String>,
    files: Option<Result<Detection, String>>,
    files_checking: bool,
    files_picking: bool,
    launch_id: u64,
    outcome: Option<Result<(), String>>,
}

impl OnlineProviderUi {
    fn idle(&self) -> bool {
        !self.opening && !self.running && !self.local_game_active && !self.checking
    }

    fn can_join(&self) -> bool {
        self.idle() && matches!(self.configuration, Some(ConfigurationStatus::Available))
    }

    fn can_setup(&self) -> bool {
        self.idle()
            && !self.files_checking
            && !self.files_picking
            && self.setup_available
            && !matches!(self.configuration, Some(ConfigurationStatus::Available))
    }

    fn can_manage_files(&self) -> bool {
        self.idle() && !self.files_checking && !self.files_picking
    }

    /// A click can only request the approved provider, never the native local-play pipeline.
    fn begin(&mut self, action: Action) -> Option<Target> {
        let target = match action {
            Action::Play if self.can_join() => Target::Play,
            Action::Join if self.can_join() => Target::Server(horizon_addresses::UGN_SERVER),
            Action::Account if self.can_join() => Target::Account,
            Action::Play | Action::Account if self.can_setup() => Target::SetupAccount,
            _ => return None,
        };
        self.opening = true;
        self.launch_id = self.launch_id.wrapping_add(1);
        self.outcome = None;
        Some(target)
    }
}

impl Launcher {
    pub(super) fn online_play_ready(&self) -> bool {
        let state = &self.online_provider;
        !state.opening
            && !state.running
            && !state.checking
            && (matches!(state.configuration, Some(ConfigurationStatus::Available))
                || (state.setup_available && !state.files_checking && !state.files_picking))
            && self.client.is_none()
            && self.starting_client.is_none()
            && !self.preparing
            && self.pending_build_import.is_none()
    }

    pub(super) fn online_provider_active(&self) -> bool {
        self.online_provider.opening || self.online_provider.running
    }

    pub(super) fn online_play_label(&self) -> &'static str {
        if self.online_provider.setup_finishing {
            tr("Preparing UGN Worlds…")
        } else if self.online_provider.opening {
            tr("Opening UGN Worlds…")
        } else if self.online_provider.running {
            tr("UGN Worlds is running")
        } else if self.online_provider.checking || self.online_provider.configuration.is_none() {
            tr("Checking online setup…")
        } else if self.online_provider.files_picking
            && !matches!(
                self.online_provider.configuration,
                Some(ConfigurationStatus::Available)
            )
        {
            tr("Choose game files folder")
        } else if self.online_provider.files_checking
            && !matches!(
                self.online_provider.configuration,
                Some(ConfigurationStatus::Available)
            )
        {
            tr("Checking game files…")
        } else if self.online_provider.can_setup() {
            if self.online_provider.setup_ready {
                tr("Finish online setup")
            } else {
                tr("Set up UGN Worlds")
            }
        } else {
            tr("Play UGN Worlds")
        }
    }

    pub(super) fn play_online(&mut self, cx: &mut Context<Self>) {
        if self.online_provider.can_setup() && self.online_provider.setup_ready {
            self.finish_online_setup(cx);
        } else {
            self.open_online_provider(Action::Play, cx);
        }
    }

    pub(super) fn online_provider_card(
        &mut self,
        placement: Placement,
        cx: &mut Context<Self>,
    ) -> Div {
        let isolated = cfg!(test) || specimen::wanted();
        self.online_provider.setup_available =
            !isolated && horizon_launcher::online_setup::available();
        self.online_provider.local_game_active =
            self.client.is_some() || self.starting_client.is_some() || self.preparing;
        if self.online_provider.configuration.is_none()
            && !self.online_provider.checking
            && !isolated
        {
            self.refresh_online_provider(cx);
        }
        if self.online_provider.files.is_none()
            && !self.online_provider.files_checking
            && !self.online_provider.files_picking
            && !isolated
        {
            self.detect_online_files(None, cx);
        }
        let controls = controls(&self.online_provider, placement, &self.theme, isolated)
            .into_iter()
            .map(|(action, control, enabled)| {
                if enabled {
                    control
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            match action {
                                Action::Play | Action::Join | Action::Account => {
                                    this.open_online_provider(action, cx)
                                }
                                Action::FinishSetup => this.finish_online_setup(cx),
                                Action::Refresh => this.refresh_online_provider(cx),
                                Action::DetectFiles => this.detect_online_files(None, cx),
                                Action::BrowseFiles => this.browse_online_files(cx),
                            }
                            cx.notify();
                        }))
                        .into_any_element()
                } else {
                    disabled(control).into_any_element()
                }
            })
            .collect();
        let local_preview = self.local_preview_selected();
        let local_ready = local_preview
            && self.selected().is_some_and(|tag| backend::is_prepared(tag))
            && !self.online_provider.local_game_active
            && !self.online_provider_active()
            && self.pending_build_import.is_none()
            && !isolated;
        card(
            &self.online_provider,
            placement,
            &self.theme,
            controls,
            isolated,
        )
        .children(local_preview.then(|| {
            let control = button(
                "ugn-local-preview",
                "Play local preview",
                Kind::Ghost,
                &self.theme,
            )
            .debug_selector(|| "ugn-local-preview".into());
            if local_ready {
                control
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.play_local_preview();
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                disabled(control).into_any_element()
            }
        }))
    }

    fn detect_online_files(
        &mut self,
        selected: Option<std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if cfg!(test) || specimen::wanted() || !self.online_provider.can_manage_files() {
            return;
        }
        self.online_provider.files_checking = true;
        let task = cx.background_executor().spawn(async move {
            match selected {
                Some(folder) => online_files::select_folder(&folder),
                None => online_files::detect(),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.online_provider.files_checking = false;
                this.online_provider.files = Some(result);
                cx.notify();
            });
        })
        .detach();
    }

    fn browse_online_files(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) || specimen::wanted() || !self.online_provider.can_manage_files() {
            return;
        }
        self.online_provider.files_picking = true;
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr("Choose game files folder").into()),
        });
        cx.spawn(async move |this, cx| {
            let result = match paths.await {
                Ok(Ok(paths)) => Ok(paths.and_then(|mut paths| paths.pop())),
                Ok(Err(_)) | Err(_) => Err(tr("The game files folder picker could not be opened. Try Detect game files or browse again.").to_string()),
            };
            let _ = this.update(cx, |this, cx| {
                this.online_provider.files_picking = false;
                match result {
                    Ok(Some(path)) => this.detect_online_files(Some(path), cx),
                    Ok(None) => {},
                    Err(error) => this.online_provider.files = Some(Err(error)),
                }
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn refresh_online_provider(&mut self, cx: &mut Context<Self>) {
        if self.online_provider.checking || cfg!(test) || specimen::wanted() {
            return;
        }
        self.online_provider.checking = true;
        self.online_provider.reach = Reach::Checking;
        let task = cx.background_executor().spawn(async move {
            // Pin verification may hash files. Both it and the public ping belong off the UI thread.
            let configuration = online_provider::configuration_status();
            let reach = match telemetry::server_players(horizon_addresses::UGN_SERVER) {
                Some(players) => Reach::Online {
                    players: players.online,
                    max: players.max,
                },
                None => Reach::Unreachable,
            };
            (configuration, reach)
        });
        cx.spawn(async move |this, cx| {
            let (configuration, reach) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.online_provider.configuration = Some(configuration);
                this.online_provider.reach = reach;
                this.online_provider.checking = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn open_online_provider(&mut self, action: Action, cx: &mut Context<Self>) {
        if cfg!(test) || specimen::wanted() {
            return;
        }
        if self.client.is_some() || self.starting_client.is_some() || self.preparing {
            self.online_provider.outcome = Some(Err(tr("Save and quit the local game before starting online play. Your current session will stay open.").into()));
            cx.notify();
            return;
        }
        let Some(target) = self.online_provider.begin(action) else {
            return;
        };
        let launch_id = self.online_provider.launch_id;
        let task = cx.background_executor().spawn(async move {
            // The backend rechecks the approved executable/import pins for every launch.
            // Never forward identity tokens, legacy sessions, local-preview flags or our logs.
            let mut command = match target {
                Target::Play => online_provider::play_command()?,
                Target::Server(server) => online_provider::command(server)?,
                Target::Account => online_provider::account_command()?,
                Target::SetupAccount => horizon_launcher::online_setup::account_command()?,
            };
            command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            command.spawn().map_err(|_| tr("The approved online provider could not be opened. Check its installation and try again.").to_string())
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let mut child = match result {
                Ok(child) => child,
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        if this.online_provider.launch_id == launch_id {
                            this.online_provider.opening = false;
                            this.online_provider.running = false;
                            this.online_provider.outcome = Some(Err(error));
                            cx.notify();
                        }
                    });
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| {
                if this.online_provider.launch_id == launch_id {
                    this.online_provider.opening = false;
                    this.online_provider.running = true;
                    this.online_provider.outcome = Some(Ok(()));
                    cx.notify();
                }
            });
            // A dedicated waiter keeps a long-lived external provider off GPUI's worker pool.
            // Only success/failure crosses the channel; provider output may contain credentials.
            let (send, receive) = async_channel::bounded(1);
            let monitor = std::thread::Builder::new()
                .name("ugn-online-provider-exit".into())
                .spawn(move || {
                    let completed = child
                        .wait()
                        .ok()
                        .map(|status| (status.success(), status.code()));
                    let _ = send.send_blocking(completed);
                });
            let completed = if monitor.is_err() {
                None
            } else {
                receive.recv().await.ok().flatten()
            };
            let error = completion_error(completed);
            let _ = this.update(cx, |this, cx| {
                if this.online_provider.launch_id == launch_id {
                    if completed.is_some() {
                        this.online_provider.running = false;
                        this.online_provider.outcome = None;
                    }
                    if target == Target::SetupAccount
                        && completed.is_some_and(|(success, _)| success)
                    {
                        this.online_provider.setup_ready = true;
                    }
                    if let Some(error) = error {
                        this.online_provider.outcome = Some(Err(error));
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn finish_online_setup(&mut self, cx: &mut Context<Self>) {
        if cfg!(test)
            || specimen::wanted()
            || !self.online_provider.can_setup()
            || !self.online_provider.setup_ready
            || self.client.is_some()
            || self.starting_client.is_some()
            || self.preparing
            || self.online_provider.files_checking
            || self.online_provider.files_picking
        {
            return;
        }
        self.online_provider.opening = true;
        self.online_provider.setup_finishing = true;
        self.online_provider.outcome = None;
        self.online_provider.setup_progress =
            Some(tr("Preparing the UGN game and your licensed resources…").into());
        let (send, receive) = async_channel::unbounded();
        let task = cx.background_executor().spawn(async move {
            horizon_launcher::online_setup::finish(|line| {
                let _ = send.try_send(line);
            })
        });
        cx.spawn(async move |this, cx| {
            while let Ok(line) = receive.recv().await {
                let _ = this.update(cx, |this, cx| {
                    this.online_provider.setup_progress = Some(line);
                    cx.notify();
                });
            }
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.online_provider.opening = false;
                this.online_provider.setup_finishing = false;
                this.online_provider.setup_progress = None;
                match result {
                    Ok(()) => {
                        this.online_provider.setup_ready = false;
                        this.online_provider.configuration = None;
                        this.online_provider.files = None;
                        this.online_provider.outcome = None;
                        this.refresh_online_provider(cx);
                    }
                    Err(error) => this.online_provider.outcome = Some(Err(error)),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn completion_error(completed: Option<(bool, Option<i32>)>) -> Option<String> {
    match completed {
        Some((true, _)) => None,
        Some((false, Some(code))) => Some(trf(
            "The online game or provider closed with exit code {code}. Retry, or use Manage online account if sign-in is requested.",
            &[("code", &code.to_string())],
        )),
        Some((false, None)) => Some(tr("The online game or provider ended without an exit code. Retry, or check its installation.").into()),
        None => Some(tr("The online provider opened, but its exit status could not be monitored.").into()),
    }
}

fn controls(
    state: &OnlineProviderUi,
    placement: Placement,
    theme: &Theme,
    isolated: bool,
) -> Vec<(Action, Stateful<Div>, bool)> {
    let (_, join_id, refresh_id, account_id) = placement.ids();
    let play_id = match placement {
        Placement::Home => "ugn-online-home-play",
        Placement::Multiplayer => "ugn-online-multiplayer-play",
    };
    let (detect_id, browse_id) = match placement {
        Placement::Home => (
            "ugn-online-home-detect-files",
            "ugn-online-home-browse-files",
        ),
        Placement::Multiplayer => (
            "ugn-online-multiplayer-detect-files",
            "ugn-online-multiplayer-browse-files",
        ),
    };
    let setup = state.setup_available
        && !matches!(state.configuration, Some(ConfigurationStatus::Available));
    let play_label = if state.setup_finishing {
        "Preparing UGN Worlds…"
    } else if state.running {
        "UGN Worlds is running"
    } else if state.opening {
        "Opening UGN Worlds…"
    } else if setup && state.setup_ready {
        "Finish online setup"
    } else if setup {
        "Set up UGN Worlds"
    } else {
        "Play UGN Worlds"
    };
    vec![
        (
            if setup && state.setup_ready {
                Action::FinishSetup
            } else {
                Action::Play
            },
            button(play_id, play_label, Kind::Primary, theme)
                .debug_selector(move || play_id.into()),
            (state.can_join() || state.can_setup()) && !isolated,
        ),
        (
            Action::Join,
            button(
                join_id,
                if state.opening {
                    "Opening online provider…"
                } else {
                    "Join UGN server"
                },
                Kind::Secondary,
                theme,
            )
            .debug_selector(move || join_id.into()),
            state.can_join() && !isolated,
        ),
        (
            Action::Account,
            button(
                account_id,
                if setup {
                    "Sign in for online play"
                } else {
                    "Manage online account"
                },
                Kind::Secondary,
                theme,
            )
            .debug_selector(move || account_id.into()),
            (state.can_join() || state.can_setup()) && !isolated,
        ),
        (
            Action::Refresh,
            button(refresh_id, "Refresh online status", Kind::Ghost, theme)
                .debug_selector(move || refresh_id.into()),
            !state.checking && !isolated,
        ),
        (
            Action::DetectFiles,
            button(detect_id, "Detect game files", Kind::Ghost, theme)
                .debug_selector(move || detect_id.into()),
            state.can_manage_files() && !isolated,
        ),
        (
            Action::BrowseFiles,
            button(browse_id, "Browse game folder…", Kind::Ghost, theme)
                .debug_selector(move || browse_id.into()),
            state.can_manage_files() && !isolated,
        ),
    ]
}

fn configuration_line(state: &OnlineProviderUi) -> String {
    if state.local_game_active {
        return tr("Save and quit the local game before starting online play. Your current session will stay open.").into();
    }
    if state.running {
        return tr("The approved online provider is running. Continue in its window.").into();
    }
    if let Some(progress) = &state.setup_progress {
        return progress.clone();
    }
    if state.setup_ready && state.setup_available {
        return tr("After completing sign-in in the provider, choose Finish online setup. Compatible files already on this PC are reused; missing licensed resources can be downloaded for your account.").into();
    }
    match (&state.configuration, state.checking) {
        (None, _) => tr("Checking the approved online provider…").into(),
        (_, true) => tr("Rechecking the approved online provider…").into(),
        (Some(ConfigurationStatus::NotConfigured), false) => tr("The approved online provider is not configured. Complete its setup to play online.").into(),
        (Some(ConfigurationStatus::Available), false) => tr("The unchanged Horizon provider is configured. It handles Minecraft: Java Edition sign-in and the server connection.").into(),
        (Some(ConfigurationStatus::Invalid(error)), false) => error.clone(),
    }
}

fn card(
    state: &OnlineProviderUi,
    placement: Placement,
    theme: &Theme,
    controls: Vec<AnyElement>,
    isolated: bool,
) -> Div {
    let (id, _, _, _) = placement.ids();
    let result_id = match placement {
        Placement::Home => "ugn-online-home-result",
        Placement::Multiplayer => "ugn-online-multiplayer-result",
    };
    let reach = match state.reach {
        Reach::Unchecked => tr("Server status has not been checked.").to_string(),
        Reach::Checking => tr("Checking the UGN server…").to_string(),
        Reach::Online { players, max } => trf(
            "UGN server reachable: {players} of {max} players",
            &[("players", &players.to_string()), ("max", &max.to_string())],
        ),
        Reach::Unreachable => tr(
            "The UGN server did not answer its status ping. You can retry or open the provider.",
        )
        .to_string(),
    };
    let outcome = state.outcome.as_ref().map(|result| match result {
        Ok(()) => div()
            .debug_selector(move || result_id.into())
            .text_color(theme.success)
            .child(tr(
                "Approved provider opened. Complete game sign-in and the server connection there.",
            )),
        Err(error) => div()
            .debug_selector(move || result_id.into())
            .text_color(theme.danger)
            .child(error.clone()),
    });
    div().debug_selector(move || id.into())
        .flex().flex_col().w_full().min_w_0().gap(px(8.)).p(px(16.))
        .rounded(px(12.)).bg(theme.surface).border_1().border_color(theme.rule)
        .font_family(horizon_theme::glass::FONT).text_size(px(13.)).line_height(px(19.)).text_color(theme.ink_soft)
        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(theme.accent).child(tr("UGN server — online compatibility")))
        .child(div().font_weight(FontWeight::MEDIUM).text_color(theme.ink).child(horizon_addresses::UGN_SERVER))
        .child(configuration_line(state))
        .child(files_status(state, placement, theme))
        .child(reach)
        .child(div().text_size(px(12.)).text_color(theme.muted).child(tr("Online compatibility uses the unchanged Horizon provider and its Minecraft: Java Edition account. UGN Microsoft identity and local preview do not grant online access.")))
        .child(div().flex().flex_wrap().items_center().gap(px(8.)).children(controls))
        .children(outcome)
        .when(isolated, |card| card.child(tr("Online provider actions are disabled in this isolated preview.")))
}

fn files_status(state: &OnlineProviderUi, placement: Placement, theme: &Theme) -> Div {
    let id = match placement {
        Placement::Home => "ugn-online-home-files-status",
        Placement::Multiplayer => "ugn-online-multiplayer-files-status",
    };
    let message = if state.files_picking {
        tr("Choose the folder containing your game files.").to_string()
    } else if state.files_checking {
        tr("Checking existing game files without changing their source folders…").to_string()
    } else {
        match &state.files {
            Some(Ok(files)) => files.message(),
            Some(Err(error)) => error.clone(),
            None => tr("Detect compatible game files on this PC, or browse to their folder.")
                .to_string(),
        }
    };
    div()
        .debug_selector(move || id.into())
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(4.))
        .text_color(
            if !state.files_checking
                && !state.files_picking
                && matches!(state.files.as_ref(), Some(Err(_)))
            {
                theme.danger
            } else {
                theme.ink_soft
            },
        )
        .child(message)
        .children(
            state
                .files
                .as_ref()
                .and_then(|result| result.as_ref().ok())
                .map(|files| {
                    div().text_size(px(12.)).text_color(theme.muted).child(trf(
                        "Compatible file sources found: {count}",
                        &[("count", &files.candidates.len().to_string())],
                    ))
                }),
        )
        .children(
            state
                .files
                .as_ref()
                .and_then(|result| result.as_ref().ok())
                .and_then(Detection::folder)
                .map(|folder| {
                    div()
                        .id("ugn-detected-files-folder")
                        .min_w_0()
                        .truncate()
                        .tooltip(crate::glass_ui::tip(folder.display().to_string()))
                        .text_size(px(12.))
                        .text_color(theme.muted)
                        .child(folder.display().to_string())
                }),
        )
        .child(div().text_size(px(12.)).text_color(theme.muted).child(tr(
            "Finding game files does not sign you in or grant game ownership.",
        )))
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    use gpui::{Render, TestAppContext, WindowAppearance};

    struct Fixture {
        state: OnlineProviderUi,
        targets_requested: Vec<Target>,
        width: f32,
    }

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = theme::from_settings(&Settings::default(), WindowAppearance::Dark);
            let controls = controls(&self.state, Placement::Home, &theme, false)
                .into_iter()
                .map(|(action, control, enabled)| {
                    if !enabled {
                        return disabled(control).into_any_element();
                    }
                    control
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            match action {
                                Action::Play | Action::Join | Action::Account => {
                                    if let Some(target) = this.state.begin(action) {
                                        this.targets_requested.push(target);
                                    }
                                }
                                Action::Refresh => this.state.checking = true,
                                Action::FinishSetup => {}
                                Action::DetectFiles => this.state.files_checking = true,
                                Action::BrowseFiles => this.state.files_picking = true,
                            }
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();
            div().w(px(self.width)).child(card(
                &self.state,
                Placement::Home,
                &theme,
                controls,
                false,
            ))
        }
    }

    #[gpui::test]
    async fn detects_or_browses_files_without_granting_online_access_and_keeps_ready_play_available(
        cx: &mut TestAppContext,
    ) {
        let (view, window) = cx.add_window_view(|_, _| Fixture {
            state: OnlineProviderUi {
                configuration: Some(ConfigurationStatus::NotConfigured),
                setup_available: true,
                ..Default::default()
            },
            targets_requested: Vec::new(),
            width: 340.,
        });
        window.run_until_parked();
        let detect = window.debug_bounds("ugn-online-home-detect-files").unwrap();
        window.simulate_click(detect.center(), Default::default());
        window.run_until_parked();
        view.read_with(window, |state, _| {
            assert!(state.state.files_checking);
            assert!(!state.state.can_setup());
            assert!(!state.state.can_join());
            assert!(state.targets_requested.is_empty());
        });
        view.update(window, |state, cx| {
            state.state.files_checking = false;
            cx.notify();
        });
        window.run_until_parked();
        let browse = window.debug_bounds("ugn-online-home-browse-files").unwrap();
        window.simulate_click(browse.center(), Default::default());
        window.run_until_parked();
        view.read_with(window, |state, _| {
            assert!(state.state.files_picking);
            assert!(!state.state.can_setup());
            assert!(!state.state.can_join());
        });
        view.update(window, |state, cx| {
            state.state.files_picking = false;
            state.state.files_checking = true;
            state.state.configuration = Some(ConfigurationStatus::Available);
            cx.notify();
        });
        window.run_until_parked();
        let play = window.debug_bounds("ugn-online-home-play").unwrap();
        window.simulate_click(play.center(), Default::default());
        window.run_until_parked();
        view.read_with(window, |state, _| {
            assert_eq!(state.targets_requested, [Target::Play]);
            assert!(state.state.files_checking);
            assert!(!state.state.can_manage_files());
        });
        let panel = window.debug_bounds("ugn-online-home").unwrap();
        for id in [
            "ugn-online-home-detect-files",
            "ugn-online-home-browse-files",
        ] {
            let control = window.debug_bounds(id).unwrap();
            assert!(control.left() >= panel.left() && control.right() <= panel.right());
        }
    }

    #[gpui::test]
    async fn play_title_button_uses_normal_provider_and_running_local_game_blocks_online_actions(
        cx: &mut TestAppContext,
    ) {
        let (view, window) = cx.add_window_view(|_, _| Fixture {
            state: OnlineProviderUi {
                configuration: Some(ConfigurationStatus::Available),
                local_game_active: true,
                ..Default::default()
            },
            targets_requested: Vec::new(),
            width: 420.,
        });
        window.run_until_parked();
        for id in ["ugn-online-home-play", "ugn-online-home-join"] {
            let bounds = window.debug_bounds(id).unwrap();
            window.simulate_click(bounds.center(), Default::default());
            window.run_until_parked();
        }
        view.read_with(window, |state, _| {
            assert!(state.targets_requested.is_empty())
        });
        view.update(window, |state, cx| {
            state.state.local_game_active = false;
            cx.notify();
        });
        window.run_until_parked();
        let bounds = window.debug_bounds("ugn-online-home-play").unwrap();
        window.simulate_click(bounds.center(), Default::default());
        window.run_until_parked();
        view.read_with(window, |state, _| {
            assert_eq!(state.targets_requested, [Target::Play])
        });
    }

    #[gpui::test]
    async fn first_run_play_opens_provider_sign_in_and_cannot_join_before_setup(
        cx: &mut TestAppContext,
    ) {
        let (view, window) = cx.add_window_view(|_, _| Fixture {
            state: OnlineProviderUi {
                configuration: Some(ConfigurationStatus::NotConfigured),
                setup_available: true,
                ..Default::default()
            },
            targets_requested: Vec::new(),
            width: 420.,
        });
        window.run_until_parked();
        let join = window.debug_bounds("ugn-online-home-join").unwrap();
        window.simulate_click(join.center(), Default::default());
        window.run_until_parked();
        view.read_with(window, |state, _| {
            assert!(state.targets_requested.is_empty())
        });
        let play = window.debug_bounds("ugn-online-home-play").unwrap();
        window.simulate_click(play.center(), Default::default());
        window.run_until_parked();
        view.read_with(window, |state, _| {
            assert_eq!(state.targets_requested, [Target::SetupAccount])
        });
    }

    #[test]
    fn nonzero_exit_reports_only_the_code_without_claiming_an_authentication_failure() {
        assert!(completion_error(Some((true, Some(0)))).is_none());
        let failure = completion_error(Some((false, Some(101)))).unwrap();
        assert!(failure.contains("101"));
        assert!(!failure.contains("renew sign-in"));
        assert!(completion_error(None).is_some());
    }

    #[gpui::test]
    async fn join_button_uses_approved_provider_route_and_blocks_duplicate_launches(
        cx: &mut TestAppContext,
    ) {
        let (view, window) = cx.add_window_view(|_, _| Fixture {
            state: OnlineProviderUi {
                configuration: Some(ConfigurationStatus::Available),
                ..Default::default()
            },
            targets_requested: Vec::new(),
            width: 360.,
        });
        window.run_until_parked();
        let bounds = window.debug_bounds("ugn-online-home-join").unwrap();
        window.simulate_click(bounds.center(), Default::default());
        window.run_until_parked();
        window.simulate_click(bounds.center(), Default::default());
        window.run_until_parked();
        view.read_with(window, |state, _| {
            assert_eq!(
                state.targets_requested,
                [Target::Server(horizon_addresses::UGN_SERVER)]
            );
            assert!(state.state.opening);
        });
    }

    #[gpui::test]
    async fn controller_activation_reaches_the_same_approved_provider_button(
        cx: &mut TestAppContext,
    ) {
        let (view, window) = cx.add_window_view(|_, _| Fixture {
            state: OnlineProviderUi {
                configuration: Some(ConfigurationStatus::Available),
                ..Default::default()
            },
            targets_requested: Vec::new(),
            width: 420.,
        });
        window.update(|window, _| window.activate_window());
        window.run_until_parked();
        // A controller first focuses the nearest reachable control, then activates it.
        window.update(|window, _| pad_nav::ask(pad_nav::Want::Activate, window));
        // GPUI's test platform has no automatic frame loop. The D-pad captures
        // controls during one drawn frame and answers on the following frame.
        for _ in 0..2 {
            window.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.draw(cx).clear(cx);
            });
            window.run_until_parked();
        }
        window.update(|window, cx| assert!(window.focused(cx).is_some()));
        window.run_until_parked();
        window.update(|window, _| pad_nav::ask(pad_nav::Want::Activate, window));
        for _ in 0..2 {
            window.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.draw(cx).clear(cx);
            });
            window.run_until_parked();
        }
        window.run_until_parked();
        view.read_with(window, |state, _| {
            assert_eq!(state.targets_requested, [Target::Play]);
        });
    }

    #[gpui::test]
    async fn missing_provider_cannot_launch_and_error_controls_fit_narrow_card(
        cx: &mut TestAppContext,
    ) {
        let (view, window) = cx.add_window_view(|_, _| Fixture {
            state: OnlineProviderUi {
                configuration: Some(ConfigurationStatus::NotConfigured),
                ..Default::default()
            },
            targets_requested: Vec::new(),
            width: 320.,
        });
        window.run_until_parked();
        let bounds = window.debug_bounds("ugn-online-home-join").unwrap();
        window.simulate_click(bounds.center(), Default::default());
        window.run_until_parked();
        view.read_with(window, |state, _| {
            assert!(state.targets_requested.is_empty())
        });
        view.update(window, |state, cx| {
            state.state.configuration = Some(ConfigurationStatus::Invalid(
                "Isolated provider pin validation failed".into(),
            ));
            state.state.outcome = Some(Err("Isolated provider process failed to open".into()));
            cx.notify();
        });
        window.run_until_parked();
        assert!(window.debug_bounds("ugn-online-home-result").is_some());
        let panel = window.debug_bounds("ugn-online-home").unwrap();
        for id in [
            "ugn-online-home-join",
            "ugn-online-home-account",
            "ugn-online-home-refresh",
        ] {
            let control = window.debug_bounds(id).unwrap();
            assert!(control.left() >= panel.left() && control.right() <= panel.right());
        }
        assert_eq!(panel.size.width, px(320.));
    }

    #[gpui::test]
    async fn manage_account_is_separate_and_running_provider_blocks_both_actions(
        cx: &mut TestAppContext,
    ) {
        let (view, window) = cx.add_window_view(|_, _| Fixture {
            state: OnlineProviderUi {
                configuration: Some(ConfigurationStatus::Available),
                running: true,
                ..Default::default()
            },
            targets_requested: Vec::new(),
            width: 420.,
        });
        window.run_until_parked();
        for id in ["ugn-online-home-join", "ugn-online-home-account"] {
            let bounds = window.debug_bounds(id).unwrap();
            window.simulate_click(bounds.center(), Default::default());
            window.run_until_parked();
        }
        view.read_with(window, |state, _| {
            assert!(state.targets_requested.is_empty())
        });
        view.update(window, |state, cx| {
            state.state.running = false;
            cx.notify();
        });
        window.run_until_parked();
        let account = window.debug_bounds("ugn-online-home-account").unwrap();
        window.simulate_click(account.center(), Default::default());
        window.run_until_parked();
        view.read_with(window, |state, _| {
            assert_eq!(state.targets_requested, [Target::Account])
        });
    }
}
