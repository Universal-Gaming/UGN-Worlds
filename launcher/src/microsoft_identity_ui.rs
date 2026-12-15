//! UGN account identity, independently of game ownership and inherited game accounts.
//! Only the backend's public status reaches the view; no credential is passed to GPUI.
use super::*;
use horizon_launcher::microsoft_identity::{Failure, Profile, Status};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    SignIn,
    Cancel,
    SignOut,
}

/// Automated windows/captures never read the player's real Credential Manager or open a browser.
pub(super) fn background_enabled() -> bool {
    !cfg!(test) && !specimen::wanted() && std::env::var_os("HORIZON_NO_KEYCHAIN").is_none()
}

impl Launcher {
    pub(crate) fn legacy_accounts_disclosure(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let label = if self.legacy_accounts_expanded {
            tr("Hide Minecraft compatibility accounts")
        } else {
            tr("Minecraft compatibility accounts")
        };
        button(
            "legacy-accounts-disclosure",
            label.to_string(),
            Kind::Ghost,
            &self.theme,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.legacy_accounts_expanded = !this.legacy_accounts_expanded;
            cx.notify();
        }))
    }

    /// Account navigation must not start an inherited game-account refresh.
    pub(crate) fn open_microsoft_identity(&mut self, cx: &mut Context<Self>) {
        self.go_identity_settings();
        self.settings_query.set(String::new());
        self.settings_pane.scroll_to_top_of_item(2);
        if !matches!(
            self.microsoft_identity_status,
            Status::SignedIn(_) | Status::Checking | Status::WaitingForBrowser
        ) {
            self.microsoft_identity_action(Action::SignIn, cx);
        }
        cx.notify();
    }

    pub(crate) fn microsoft_identity_shortcut(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let control = if let Status::SignedIn(profile) = &self.microsoft_identity_status {
            let name = account_name(profile);
            button("ugn-identity-open", name.clone(), Kind::Secondary, &t)
                .max_w(px(220.))
                .overflow_hidden()
                .tooltip(glass_ui::tip(name))
        } else {
            keyboard(microsoft::sign_in_button("ugn-identity-open", &t), &t)
        };
        control.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.open_microsoft_identity(cx);
        }))
    }

    pub(crate) fn update_microsoft_identity(&mut self, cx: &mut Context<Self>) {
        if !background_enabled() {
            return;
        }
        self.microsoft_identity.tick();
        let status = self.microsoft_identity.status();
        if status != self.microsoft_identity_status {
            let return_from_browser =
                completed_browser_sign_in(&self.microsoft_identity_status, &status);
            self.microsoft_identity_status = status;
            if return_from_browser {
                // Only the interactive browser completion asks Windows for foreground focus.
                // Startup restore and background token renewal must never interrupt the user.
                cx.activate(true);
            }
            cx.notify();
        }
    }

    fn microsoft_identity_action(&mut self, action: Action, cx: &mut Context<Self>) {
        if !background_enabled() {
            return;
        }
        match action {
            Action::SignIn => self.microsoft_identity.sign_in(),
            Action::Cancel => self.microsoft_identity.cancel(),
            Action::SignOut => self.microsoft_identity.sign_out(),
        }
        self.microsoft_identity_status = self.microsoft_identity.status();
        cx.notify();
    }

    pub(crate) fn microsoft_identity_card(&mut self, cx: &mut Context<Self>) -> Div {
        let isolated = !background_enabled();
        let controls = controls(&self.microsoft_identity_status, &self.theme)
            .into_iter()
            .map(|(action, control)| {
                if isolated {
                    disabled(control).into_any_element()
                } else {
                    control
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.microsoft_identity_action(action, cx);
                        }))
                        .into_any_element()
                }
            })
            .collect();
        card(
            &self.microsoft_identity_status,
            &self.theme,
            controls,
            isolated,
        )
    }
}

fn completed_browser_sign_in(previous: &Status, next: &Status) -> bool {
    matches!(previous, Status::WaitingForBrowser) && matches!(next, Status::SignedIn(_))
}

#[cfg(test)]
mod focus_tests {
    use super::*;

    #[test]
    fn only_successful_interactive_browser_sign_in_requests_foreground_focus() {
        let signed_in = Status::SignedIn(Profile {
            subject: "isolated-test-subject".into(),
            name: None,
            email: None,
            username: None,
        });
        assert!(completed_browser_sign_in(
            &Status::WaitingForBrowser,
            &signed_in
        ));
        assert!(!completed_browser_sign_in(&Status::Checking, &signed_in));
        assert!(!completed_browser_sign_in(&Status::SignedOut, &signed_in));
        assert!(!completed_browser_sign_in(
            &Status::WaitingForBrowser,
            &Status::Cancelled
        ));
        assert!(!completed_browser_sign_in(
            &Status::WaitingForBrowser,
            &Status::Error(Failure::Network)
        ));
    }
}

/// The same registered controls are used by the real window and no-network UI fixtures.
fn controls(status: &Status, t: &Theme) -> Vec<(Action, Stateful<Div>)> {
    let cancel = || {
        (
            Action::Cancel,
            button("ugn-identity-cancel", "Cancel", Kind::Secondary, t)
                .debug_selector(|| "ugn-identity-cancel".into()),
        )
    };
    let sign_out = || {
        (
            Action::SignOut,
            button("ugn-identity-sign-out", "Sign out", Kind::Secondary, t)
                .debug_selector(|| "ugn-identity-sign-out".into()),
        )
    };
    match status {
        Status::Checking | Status::WaitingForBrowser => vec![cancel()],
        Status::SignedIn(_) => vec![sign_out()],
        _ => {
            let mut result = vec![(
                Action::SignIn,
                keyboard(microsoft::sign_in_button("ugn-identity-sign-in", t), t)
                    .debug_selector(|| "ugn-identity-sign-in".into()),
            )];
            if !matches!(status, Status::SignedOut) {
                result.push(sign_out());
            }
            result
        }
    }
}

fn heading(status: &Status) -> String {
    tr(match status {
        Status::SignedOut => "Sign in to UGN Worlds",
        Status::Checking => "Updating your Microsoft sign-in…",
        Status::WaitingForBrowser => "Finish signing in in your browser",
        Status::SignedIn(_) => "Signed in with Microsoft",
        Status::Cancelled => "Sign-in canceled",
        Status::ReauthenticationRequired => "Sign in again",
        Status::Error(_) => "Microsoft sign-in needs attention",
    })
    .to_string()
}

fn note(status: &Status) -> String {
    tr(match status {
        Status::SignedOut => "Use a personal Microsoft account. Your password stays in Microsoft's page in your default browser.",
        Status::Checking => "Please wait while UGN Worlds securely updates your sign-in.",
        Status::WaitingForBrowser => "Complete Microsoft's sign-in page, then return to this launcher. You can cancel without completing sign-in.",
        Status::SignedIn(_) => "Your Microsoft identity is connected to this launcher.",
        Status::Cancelled => "You can start sign-in again whenever you're ready.",
        Status::ReauthenticationRequired => "Your Microsoft session expired or access was revoked. Sign in again to reconnect your identity.",
        Status::Error(Failure::Network) => "Microsoft sign-in couldn't connect. Check your internet connection and try again.",
        Status::Error(Failure::Configuration) => "Microsoft sign-in isn't configured correctly for this launcher. Check the Microsoft application registration instructions.",
        Status::Error(Failure::SecureStorage) => "Secure sign-in storage isn't available. Check Windows Credential Manager and try again.",
        Status::Error(Failure::InvalidResponse) => "Microsoft returned a response that UGN Worlds couldn't verify. Start sign-in again.",
        Status::Error(Failure::Timeout) => "Sign-in timed out. Start again when you're ready.",
        Status::Error(Failure::Browser) => "Your default browser couldn't be opened. Check your browser settings, then try again.",
        Status::Error(Failure::Busy) => "Another account operation is running. Wait a moment, or cancel it before trying again.",
    })
    .to_string()
}

pub(super) fn account_name(profile: &Profile) -> String {
    [&profile.name, &profile.username, &profile.email]
        .into_iter()
        .flatten()
        .find(|value| !value.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| tr("Microsoft account").to_string())
}

fn card(status: &Status, t: &Theme, controls: Vec<AnyElement>, isolated: bool) -> Div {
    let state_color = match status {
        Status::SignedIn(_) => t.success,
        Status::Error(_) | Status::ReauthenticationRequired => t.warn,
        _ => t.accent,
    };
    let mut profile = div().flex().flex_col().min_w_0().gap(px(6.));
    if let Status::SignedIn(person) = status {
        let display_name = account_name(person);
        profile = profile.child(
            div()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(22.))
                .text_color(t.ink)
                .child(display_name.clone()),
        );
        if let Some(email) = person
            .email
            .as_ref()
            .filter(|email| email.as_str() != display_name.as_str())
        {
            profile = profile.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(t.ink_soft)
                    .child(email.clone()),
            );
        }
        if let Some(username) = person.username.as_ref().filter(|name| {
            person.email.as_ref() != Some(*name) && name.as_str() != display_name.as_str()
        }) {
            profile = profile.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(t.ink_soft)
                    .child(username.clone()),
            );
        }
    }
    div()
        .debug_selector(|| "ugn-identity-card".into())
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .gap(px(14.))
        .p(px(24.))
        .rounded(px(16.))
        .bg(t.surface)
        .border_1()
        .border_color(t.rule)
        .font_family(horizon_theme::glass::FONT)
        .text_size(px(14.))
        .line_height(px(21.))
        .text_color(t.ink_soft)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(microsoft::logo(24.))
                .child(
                    div()
                        .text_color(t.accent)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("UGN Worlds account")),
                ),
        )
        .child(
            div()
                .text_color(state_color)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(18.))
                .line_height(px(25.))
                .child(heading(status)),
        )
        .child(profile)
        .child(div().child(note(status)))
        .child(
            div()
                .debug_selector(|| "ugn-identity-actions".into())
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.))
                .children(controls),
        )
        .when(isolated, |card| {
            card.child(
                div()
                    .text_color(t.muted)
                    .child(tr("Microsoft sign-in is disabled in this isolated preview.")),
            )
        })
        .child(
            div().text_color(t.muted).child(tr(
                "Microsoft sign-in connects your identity. Access to UGN Worlds online services and owned content is not enabled in this preview.",
            )),
        )
        .child(
            div().text_size(px(12.)).text_color(t.muted).child(tr(
                "Sign out clears your saved UGN Worlds identity credentials. It doesn't sign you out of Microsoft in your browser.",
            )),
        )
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    use gpui::{Render, TestAppContext, WindowAppearance};

    struct AccountFixture {
        status: Status,
        actions: Vec<Action>,
        width: f32,
    }

    impl Render for AccountFixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let t = theme::from_settings(&Settings::default(), WindowAppearance::Dark);
            let controls = controls(&self.status, &t)
                .into_iter()
                .map(|(action, control)| {
                    control
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.actions.push(action);
                            this.status = match action {
                                Action::SignIn => Status::WaitingForBrowser,
                                Action::Cancel => Status::Cancelled,
                                Action::SignOut => Status::SignedOut,
                            };
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();
            div()
                .w(px(self.width))
                .child(card(&self.status, &t, controls, false))
        }
    }

    #[gpui::test]
    async fn native_account_controls_route_sign_in_cancel_and_local_sign_out(
        cx: &mut TestAppContext,
    ) {
        let (view, window) = cx.add_window_view(|_, _| AccountFixture {
            status: Status::SignedOut,
            actions: Vec::new(),
            width: 420.,
        });
        window.run_until_parked();
        let sign_in = window.debug_bounds("ugn-identity-sign-in").unwrap();
        window.simulate_click(sign_in.center(), Default::default());
        window.run_until_parked();
        assert!(window.debug_bounds("ugn-identity-sign-in").is_none());
        let cancel = window.debug_bounds("ugn-identity-cancel").unwrap();
        window.simulate_click(cancel.center(), Default::default());
        window.run_until_parked();
        let sign_out = window.debug_bounds("ugn-identity-sign-out").unwrap();
        window.simulate_click(sign_out.center(), Default::default());
        window.run_until_parked();
        assert!(window.debug_bounds("ugn-identity-sign-in").is_some());
        assert!(window.debug_bounds("ugn-identity-sign-out").is_none());
        view.read_with(window, |state, _| {
            assert_eq!(
                state.actions,
                [Action::SignIn, Action::Cancel, Action::SignOut]
            );
            assert_eq!(state.status, Status::SignedOut);
        });
    }

    #[gpui::test]
    async fn profile_and_error_controls_fit_a_narrow_account_panel(cx: &mut TestAppContext) {
        let (view, window) = cx.add_window_view(|_, _| AccountFixture {
            status: Status::SignedIn(Profile {
                subject: "test-subject".into(),
                name: Some("A long account display name for an isolated UI fixture".into()),
                email: Some("long.account.address@example.invalid".into()),
                username: None,
            }),
            actions: Vec::new(),
            width: 340.,
        });
        window.run_until_parked();
        let panel = window.debug_bounds("ugn-identity-card").unwrap();
        let sign_out = window.debug_bounds("ugn-identity-sign-out").unwrap();
        assert_eq!(panel.size.width, px(340.));
        assert!(sign_out.left() >= panel.left() && sign_out.right() <= panel.right());
        view.update(window, |state, cx| {
            state.status = Status::Error(Failure::Network);
            cx.notify();
        });
        window.run_until_parked();
        let sign_in = window.debug_bounds("ugn-identity-sign-in").unwrap();
        let sign_out = window.debug_bounds("ugn-identity-sign-out").unwrap();
        assert!(sign_in.right() <= panel.right() && sign_out.right() <= panel.right());
        assert!(
            sign_out.top() >= sign_in.bottom() || sign_out.left() >= sign_in.right(),
            "account actions must remain separate when the panel is narrow"
        );
    }
}
