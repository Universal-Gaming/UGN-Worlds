use super::*;
use openidconnect::core::{
    CoreGenderClaim, CoreJweContentEncryptionAlgorithm, CoreRsaPrivateSigningKey,
};
use openidconnect::{
    AccessToken, AdditionalClaims, Audience, EndUserEmail, EndUserName, EndUserUsername, IdToken,
    IdTokenClaims, IssuerUrl, LocalizedClaim, PrivateSigningKey, StandardClaims, SubjectIdentifier,
};
use rsa::pkcs1::EncodeRsaPrivateKey;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener as Listener, TcpStream as Stream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;

// Signing material is generated at test runtime. No private key/JWT fixture is
// checked in, and no test opens Microsoft's real endpoints or the user's browser.
fn signing_key() -> &'static CoreRsaPrivateSigningKey {
    static KEY: OnceLock<CoreRsaPrivateSigningKey> = OnceLock::new();
    KEY.get_or_init(|| {
        let key = rsa::RsaPrivateKey::new(&mut rand::rngs::OsRng, 2048)
            .expect("generate ephemeral test key");
        let pem = key
            .to_pkcs1_pem(Default::default())
            .expect("encode ephemeral key");
        CoreRsaPrivateSigningKey::from_pem(&pem, None).expect("read ephemeral key")
    })
}

#[derive(Default)]
struct Vault {
    values: Mutex<HashMap<String, String>>,
    fail_write: AtomicBool,
    fail_delete: AtomicBool,
    delayed_write: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
}
impl SecretStore for Vault {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.values.lock().unwrap().get(key).cloned())
    }
    fn set(&self, key: &str, secret: &str) -> Result<(), String> {
        if let Some((entered, release)) = self.delayed_write.lock().unwrap().take() {
            entered.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        if self.fail_write.load(Ordering::SeqCst) {
            return Err("synthetic vault write failure".into());
        }
        self.values
            .lock()
            .unwrap()
            .insert(key.into(), secret.into());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<(), String> {
        if self.fail_delete.load(Ordering::SeqCst) {
            return Err("synthetic vault delete failure".into());
        }
        self.values.lock().unwrap().remove(key);
        Ok(())
    }
    fn persistent(&self) -> bool {
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Happy,
    WrongNonce,
    MissingNonce,
    WrongAudience,
    WrongIssuer,
    Expired,
    FutureNotBefore,
    BadSignature,
    RefreshNoNonce,
    RefreshWrongNonce,
    RefreshWrongSubject,
    InvalidGrant,
    Network,
}

#[derive(Clone)]
struct Authorization {
    nonce: String,
    state: String,
    challenge: String,
    redirect: String,
    scopes: Vec<String>,
}
struct ProviderState {
    authorization: Mutex<Option<Authorization>>,
    mode: Mutex<Mode>,
    refreshes: AtomicUsize,
    pkce_valid: AtomicBool,
    no_client_secret: AtomicBool,
    paths: Mutex<Vec<String>>,
}
struct Fixture {
    config: Config,
    state: Arc<ProviderState>,
    store: Arc<Vault>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Fixture {
    fn new() -> Self {
        let _ = signing_key();
        let listener = Listener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let config = Config {
            metadata: format!("{base}/metadata"),
            issuer: base.clone(),
            authorize: format!("{base}/authorize"),
            token: format!("{base}/token"),
            jwks: format!("{base}/keys"),
            client_id: "ugn-worlds-test-client".into(),
            cache_key: format!(
                "ugn-worlds.microsoft-identity.qa.{}",
                CsrfToken::new_random().secret()
            ),
            login_timeout: Duration::from_secs(5),
            lock_file: None,
        };
        let state = Arc::new(ProviderState {
            authorization: Mutex::new(None),
            mode: Mutex::new(Mode::Happy),
            refreshes: AtomicUsize::new(0),
            pkce_valid: AtomicBool::new(false),
            no_client_secret: AtomicBool::new(false),
            paths: Mutex::new(Vec::new()),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let (worker_state, worker_stop, worker_config) =
            (state.clone(), stop.clone(), config.clone());
        let thread = std::thread::spawn(move || {
            while !worker_stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => serve(&mut stream, &worker_config, &worker_state),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2))
                    }
                    Err(_) => return,
                }
            }
        });
        Self {
            config,
            state,
            store: Arc::new(Vault::default()),
            stop,
            thread: Some(thread),
        }
    }
    fn manager(&self, automatic: bool) -> (IdentityManager, mpsc::Receiver<Authorization>) {
        self.with_store(automatic, self.store.clone())
    }
    fn with_store(
        &self,
        automatic: bool,
        store: Arc<dyn SecretStore>,
    ) -> (IdentityManager, mpsc::Receiver<Authorization>) {
        let (send, receive) = mpsc::channel();
        let state = self.state.clone();
        let browser = Arc::new(move |url: &str| {
            let url = reqwest::Url::parse(url).map_err(|_| Failure::Browser)?;
            let parameters: HashMap<_, _> = url
                .query_pairs()
                .map(|(key, value)| (key.into_owned(), value.into_owned()))
                .collect();
            let authorization = Authorization {
                nonce: parameters["nonce"].clone(),
                state: parameters["state"].clone(),
                challenge: parameters["code_challenge"].clone(),
                redirect: parameters["redirect_uri"].clone(),
                scopes: parameters["scope"]
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect(),
            };
            if parameters.get("code_challenge_method").map(String::as_str) != Some("S256")
                || parameters.get("response_type").map(String::as_str) != Some("code")
                || parameters.get("response_mode").map(String::as_str) != Some("query")
            {
                return Err(Failure::Browser);
            }
            *state.authorization.lock().unwrap() = Some(authorization.clone());
            let _ = send.send(authorization.clone());
            if automatic {
                std::thread::spawn(move || {
                    let _ = deliver(&authorization, &authorization.state);
                });
            }
            Ok(())
        });
        (
            IdentityManager::configured(self.config.clone(), store, browser),
            receive,
        )
    }
    fn mode(&self, value: Mode) {
        *self.state.mode.lock().unwrap() = value;
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

fn serve(stream: &mut Stream, config: &Config, state: &ProviderState) {
    // Windows accepted sockets inherit this fixture listener's nonblocking flag.
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let Some((path, body)) = read_request(stream) else {
        return;
    };
    state.paths.lock().unwrap().push(path.clone());
    if path == "/metadata" {
        respond(
            stream,
            200,
            &serde_json::json!({"issuer":config.issuer,"authorization_endpoint":config.authorize,"token_endpoint":config.token,"jwks_uri":config.jwks,"response_types_supported":["code"],"subject_types_supported":["public"],"id_token_signing_alg_values_supported":["RS256"]}),
        );
    } else if path == "/keys" {
        respond(
            stream,
            200,
            &serde_json::json!({"keys":[signing_key().as_verification_key()]}),
        );
    } else if path == "/token" {
        let parameters: HashMap<_, _> = openidconnect::url::form_urlencoded::parse(&body)
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        state.no_client_secret.store(
            !parameters.contains_key("client_secret")
                && parameters.get("client_id") == Some(&config.client_id),
            Ordering::SeqCst,
        );
        let refresh = parameters
            .get("grant_type")
            .is_some_and(|grant| grant == "refresh_token");
        if *state.mode.lock().unwrap() == Mode::Network {
            return;
        }
        if refresh && *state.mode.lock().unwrap() == Mode::InvalidGrant {
            respond(
                stream,
                400,
                &serde_json::json!({"error":"invalid_grant","error_description":"synthetic test denial"}),
            );
            return;
        }
        if !refresh {
            let authorization = state.authorization.lock().unwrap();
            let expected = authorization.as_ref().unwrap();
            let challenge = parameters.get("code_verifier").map(|verifier| {
                base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .encode(Sha256::digest(verifier.as_bytes()))
            });
            let valid = challenge.as_ref() == Some(&expected.challenge)
                && parameters.get("redirect_uri") == Some(&expected.redirect)
                && parameters.get("code").map(String::as_str) == Some("synthetic-test-code");
            state.pkce_valid.store(valid, Ordering::SeqCst);
            if !valid {
                respond(stream, 400, &serde_json::json!({"error":"invalid_grant"}));
                return;
            }
        } else {
            state.refreshes.fetch_add(1, Ordering::SeqCst);
        }
        respond(stream, 200, &token(config, state, refresh));
    } else {
        respond(
            stream,
            404,
            &serde_json::json!({"error":"unknown_test_endpoint"}),
        );
    }
}

fn read_request(stream: &mut Stream) -> Option<(String, Vec<u8>)> {
    let mut bytes = Vec::new();
    let (header_end, length) = loop {
        let mut chunk = [0; 1024];
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 || bytes.len() + read > HEADER_LIMIT {
            return None;
        }
        bytes.extend_from_slice(&chunk[..read]);
        if let Some(position) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            let header = std::str::from_utf8(&bytes[..position]).ok()?;
            let length = header
                .lines()
                .find_map(|line| {
                    line.split_once(':')
                        .filter(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            break (position + 4, length);
        }
    };
    while bytes.len() < header_end + length {
        let mut chunk = [0; 1024];
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
    let header = std::str::from_utf8(&bytes[..header_end]).ok()?;
    Some((
        header.lines().next()?.split(' ').nth(1)?.into(),
        bytes[header_end..header_end + length].to_vec(),
    ))
}
fn respond(stream: &mut Stream, status: u16, body: &serde_json::Value) {
    let body = serde_json::to_vec(body).unwrap();
    let header = format!("HTTP/1.1 {status} Response\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(&body);
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ExtraClaims {
    #[serde(skip_serializing_if = "Option::is_none")]
    nbf: Option<i64>,
}
impl AdditionalClaims for ExtraClaims {}
type SignedToken = IdToken<
    ExtraClaims,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJwsSigningAlgorithm,
>;
fn token(config: &Config, state: &ProviderState, refresh: bool) -> serde_json::Value {
    let mode = *state.mode.lock().unwrap();
    let authorization = state.authorization.lock().unwrap().clone().unwrap();
    let nonce = match mode {
        Mode::MissingNonce => None,
        Mode::RefreshNoNonce if refresh => None,
        Mode::WrongNonce => Some("wrong-test-nonce".into()),
        Mode::RefreshWrongNonce if refresh => Some("wrong-refresh-test-nonce".into()),
        _ => Some(authorization.nonce),
    };
    let audience = if mode == Mode::WrongAudience {
        "wrong-test-audience"
    } else {
        &config.client_id
    };
    let issuer = if mode == Mode::WrongIssuer {
        format!("{}/wrong", config.issuer)
    } else {
        config.issuer.clone()
    };
    let subject = if refresh && mode == Mode::RefreshWrongSubject {
        "different-subject-test-only"
    } else {
        "subject-test-only"
    };
    let expires = chrono::Utc::now()
        + chrono::Duration::seconds(if mode == Mode::Expired { -120 } else { 3600 });
    let standard = StandardClaims::new(SubjectIdentifier::new(subject.into()))
        .set_name(Some(LocalizedClaim::from(EndUserName::new(
            "UGN Test Player".into(),
        ))))
        .set_email(Some(EndUserEmail::new(
            "identity-test@example.invalid".into(),
        )))
        .set_preferred_username(Some(EndUserUsername::new("UGN test identity".into())));
    let claims = IdTokenClaims::new(
        IssuerUrl::new(issuer).unwrap(),
        vec![Audience::new(audience.into())],
        expires,
        chrono::Utc::now(),
        standard,
        ExtraClaims {
            nbf: (mode == Mode::FutureNotBefore).then(|| chrono::Utc::now().timestamp() + 3600),
        },
    )
    .set_nonce(nonce.map(Nonce::new));
    let access = AccessToken::new("synthetic-access-token-test-only".into());
    let mut id = SignedToken::new(
        claims,
        signing_key(),
        CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
        Some(&access),
        None,
    )
    .unwrap()
    .to_string();
    if mode == Mode::BadSignature {
        let index = id.rfind('.').unwrap() + 1;
        let replace = if id.as_bytes()[index] == b'A' {
            "B"
        } else {
            "A"
        };
        id.replace_range(index..index + 1, replace);
    }
    serde_json::json!({"access_token":access.secret(),"id_token":id,"refresh_token":format!("synthetic-refresh-token-{}-test-only",state.refreshes.load(Ordering::SeqCst)),"token_type":"Bearer","expires_in":3600,"scope":"openid profile email offline_access"})
}

fn deliver(authorization: &Authorization, state: &str) -> String {
    let mut url = reqwest::Url::parse(&authorization.redirect).unwrap();
    url.query_pairs_mut()
        .append_pair("code", "synthetic-test-code")
        .append_pair("state", state);
    send_callback(&url, "GET", None)
}
fn send_callback(url: &reqwest::Url, method: &str, override_host: Option<&str>) -> String {
    let mut stream = Stream::connect((std::net::Ipv4Addr::LOCALHOST, url.port().unwrap())).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let host = override_host
        .map(str::to_owned)
        .unwrap_or_else(|| format!("localhost:{}", url.port().unwrap()));
    let query = url
        .query()
        .map(|query| format!("?{query}"))
        .unwrap_or_default();
    let request = format!("{method} {}{query} HTTP/1.1\r\nHost: {host}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",url.path());
    stream.write_all(request.as_bytes()).unwrap();
    let mut reply = String::new();
    let _ = stream.read_to_string(&mut reply);
    reply
}
fn wait(manager: &IdentityManager, expected: impl Fn(&Status) -> bool) -> Status {
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        let status = manager.status();
        if expected(&status) {
            return status;
        }
        assert!(
            Instant::now() < until,
            "identity status did not reach expected outcome: {status:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn signed_in(manager: &IdentityManager) -> Profile {
    match wait(manager, |status| {
        matches!(
            status,
            Status::SignedIn(_) | Status::Error(_) | Status::ReauthenticationRequired
        )
    }) {
        Status::SignedIn(profile) => profile,
        other => panic!("identity sign-in failed: {other:?}"),
    }
}
fn cache(store: &dyn SecretStore, key: &str) -> Credential {
    let raw = Zeroizing::new(store.get(key).unwrap().expect("test cache exists"));
    serde_json::from_str(&raw).unwrap_or_else(|_| panic!("test cache malformed"))
}

#[test]
fn pkce_matches_the_independent_rfc7636_vector() {
    let verifier =
        openidconnect::PkceCodeVerifier::new("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".into());
    assert_eq!(
        PkceCodeChallenge::from_code_verifier_sha256(&verifier).as_str(),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

#[test]
fn real_oidc_pkce_sign_in_protects_cache_and_restores_with_rotated_refresh() {
    let fixture = Fixture::new();
    let (manager, authorize) = fixture.manager(true);
    manager.sign_in();
    let request = authorize.recv_timeout(Duration::from_secs(5)).unwrap();
    let profile = signed_in(&manager);
    assert_eq!(profile.subject, "subject-test-only");
    assert_eq!(profile.name.as_deref(), Some("UGN Test Player"));
    let mut scopes = request.scopes;
    scopes.sort();
    assert_eq!(scopes, vec!["email", "offline_access", "openid", "profile"]);
    assert!(fixture.state.pkce_valid.load(Ordering::SeqCst));
    assert!(fixture.state.no_client_secret.load(Ordering::SeqCst));
    let original = cache(fixture.store.as_ref(), &fixture.config.cache_key);
    fixture.mode(Mode::RefreshNoNonce);
    let (restarted, _) = fixture.manager(false);
    restarted.restore();
    assert_eq!(signed_in(&restarted), profile);
    let renewed = cache(fixture.store.as_ref(), &fixture.config.cache_key);
    assert!(
        renewed.refresh_token != original.refresh_token,
        "refresh token must rotate"
    );
    assert!(renewed.commit_id != original.commit_id);
    assert!(fixture.state.paths.lock().unwrap().iter().all(|path| [
        "/metadata",
        "/keys",
        "/token"
    ]
    .contains(&path.as_str())));
    restarted.sign_out();
    wait(&restarted, |status| *status == Status::SignedOut);
    assert!(fixture
        .store
        .get(&fixture.config.cache_key)
        .unwrap()
        .is_none());
}

#[test]
fn signature_nonce_audience_issuer_time_and_missing_nonce_fail_closed() {
    for mode in [
        Mode::WrongNonce,
        Mode::MissingNonce,
        Mode::WrongAudience,
        Mode::WrongIssuer,
        Mode::Expired,
        Mode::FutureNotBefore,
        Mode::BadSignature,
    ] {
        let fixture = Fixture::new();
        fixture.mode(mode);
        let (manager, _) = fixture.manager(true);
        manager.sign_in();
        assert_eq!(
            wait(&manager, |status| matches!(status, Status::Error(_))),
            Status::Error(Failure::InvalidResponse)
        );
        assert!(fixture
            .store
            .get(&fixture.config.cache_key)
            .unwrap()
            .is_none());
    }
}

#[test]
fn mismatched_and_duplicate_state_wrong_method_host_and_path_cannot_finish_login() {
    let fixture = Fixture::new();
    let (manager, authorize) = fixture.manager(false);
    manager.sign_in();
    let request = authorize.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(deliver(&request, "wrong-state").starts_with("HTTP/1.1 400"));
    let mut url = reqwest::Url::parse(&request.redirect).unwrap();
    url.query_pairs_mut()
        .append_pair("code", "synthetic-test-code")
        .append_pair("state", &request.state)
        .append_pair("state", &request.state);
    assert!(send_callback(&url, "GET", None).starts_with("HTTP/1.1 400"));
    url.set_query(None);
    url.query_pairs_mut()
        .append_pair("code", "synthetic-test-code")
        .append_pair("state", &request.state);
    assert!(send_callback(&url, "POST", None).starts_with("HTTP/1.1 400"));
    assert!(send_callback(&url, "GET", Some("evil.invalid")).starts_with("HTTP/1.1 400"));
    url.set_path("/wrong-path");
    assert!(send_callback(&url, "GET", None).starts_with("HTTP/1.1 400"));
    assert_eq!(manager.status(), Status::WaitingForBrowser);
    assert!(deliver(&request, &request.state).starts_with("HTTP/1.1 200"));
    signed_in(&manager);
}

#[test]
fn cancellation_closes_the_real_listener_and_does_not_cache_credentials() {
    let fixture = Fixture::new();
    let (manager, authorize) = fixture.manager(false);
    manager.sign_in();
    let request = authorize.recv_timeout(Duration::from_secs(5)).unwrap();
    let port = reqwest::Url::parse(&request.redirect)
        .unwrap()
        .port()
        .unwrap();
    manager.cancel();
    assert_eq!(manager.status(), Status::Cancelled);
    let until = Instant::now() + Duration::from_secs(2);
    while Stream::connect((std::net::Ipv4Addr::LOCALHOST, port)).is_ok() {
        assert!(Instant::now() < until, "canceled listener remained open");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(fixture
        .store
        .get(&fixture.config.cache_key)
        .unwrap()
        .is_none());
}

#[test]
fn cancel_closes_listener_even_if_the_os_browser_handler_has_not_returned() {
    let fixture = Fixture::new();
    let (opened, opening) = mpsc::channel();
    let (release, blocked) = mpsc::channel();
    let blocked = Mutex::new(blocked);
    let browser = Arc::new(move |url: &str| {
        opened.send(url.to_owned()).unwrap();
        blocked
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        Ok(())
    });
    let manager =
        IdentityManager::configured(fixture.config.clone(), fixture.store.clone(), browser);
    manager.sign_in();
    let url = reqwest::Url::parse(&opening.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap();
    let redirect = url
        .query_pairs()
        .find(|(key, _)| key == "redirect_uri")
        .unwrap()
        .1
        .into_owned();
    let port = reqwest::Url::parse(&redirect).unwrap().port().unwrap();
    manager.cancel();
    let until = Instant::now() + Duration::from_secs(2);
    while Stream::connect((std::net::Ipv4Addr::LOCALHOST, port)).is_ok() {
        assert!(
            Instant::now() < until,
            "blocked browser handler retained canceled listener"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    release.send(()).unwrap();
    assert_eq!(manager.status(), Status::Cancelled);
    assert!(fixture
        .store
        .get(&fixture.config.cache_key)
        .unwrap()
        .is_none());
}

#[test]
fn refresh_commit_cannot_resurrect_a_session_deleted_or_rotated_by_another_manager() {
    let fixture = Fixture::new();
    let (manager, _) = fixture.manager(true);
    manager.sign_in();
    let profile = signed_in(&manager);
    let prior = cache(fixture.store.as_ref(), &fixture.config.cache_key);
    let (generation, cancel) = manager.begin(Status::Checking);
    let credential = Credential {
        version: 1,
        refresh_token: "synthetic-late-refresh-test-only".into(),
        subject: profile.subject.clone(),
        nonce: prior.nonce.clone(),
        commit_id: cancel.id,
    };
    let late = Verified {
        profile,
        credential,
        refresh_after: Duration::from_secs(60),
        prior_commit: Some(prior.commit_id.clone()),
    };
    let (other, _) = fixture.manager(false);
    other.sign_out();
    wait(&other, |status| *status == Status::SignedOut);
    assert!(matches!(
        commit(&manager.inner, generation, &late),
        Err(WorkError::SessionChanged)
    ));
    assert!(fixture
        .store
        .get(&fixture.config.cache_key)
        .unwrap()
        .is_none());
}

#[test]
fn login_timeout_cancels_listener_without_interactive_credentials() {
    let fixture = Fixture::new();
    let (mut manager, authorize) = fixture.manager(false);
    Arc::get_mut(&mut manager.inner)
        .unwrap()
        .config
        .login_timeout = Duration::from_millis(50);
    manager.sign_in();
    let request = authorize.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        wait(&manager, |status| matches!(status, Status::Error(_))),
        Status::Error(Failure::Timeout)
    );
    assert!(Stream::connect((
        std::net::Ipv4Addr::LOCALHOST,
        reqwest::Url::parse(&request.redirect)
            .unwrap()
            .port()
            .unwrap()
    ))
    .is_err());
}

#[test]
fn expired_refresh_requires_sign_in_and_wrong_refresh_subject_or_nonce_is_rejected() {
    for mode in [
        Mode::InvalidGrant,
        Mode::RefreshWrongNonce,
        Mode::RefreshWrongSubject,
    ] {
        let fixture = Fixture::new();
        let (manager, _) = fixture.manager(true);
        manager.sign_in();
        signed_in(&manager);
        fixture.mode(mode);
        manager.restore();
        let outcome = wait(&manager, |status| {
            matches!(status, Status::Error(_) | Status::ReauthenticationRequired)
        });
        if mode == Mode::InvalidGrant {
            assert_eq!(outcome, Status::ReauthenticationRequired);
            assert!(fixture
                .store
                .get(&fixture.config.cache_key)
                .unwrap()
                .is_none());
        } else {
            assert_eq!(outcome, Status::Error(Failure::InvalidResponse));
        }
    }
}

#[test]
fn malformed_cache_network_and_secure_storage_failures_do_not_publish_a_profile() {
    let fixture = Fixture::new();
    fixture
        .store
        .set(&fixture.config.cache_key, "not-json-test-only")
        .unwrap();
    let (manager, _) = fixture.manager(true);
    manager.restore();
    assert_eq!(
        wait(&manager, |status| *status
            == Status::ReauthenticationRequired),
        Status::ReauthenticationRequired
    );
    fixture.store.fail_write.store(true, Ordering::SeqCst);
    manager.sign_in();
    assert_eq!(
        wait(&manager, |status| matches!(status, Status::Error(_))),
        Status::Error(Failure::SecureStorage)
    );
    fixture.store.fail_write.store(false, Ordering::SeqCst);
    fixture.mode(Mode::Network);
    manager.sign_in();
    assert_eq!(
        wait(&manager, |status| matches!(status, Status::Error(_))),
        Status::Error(Failure::Network)
    );
    assert!(fixture
        .store
        .get(&fixture.config.cache_key)
        .unwrap()
        .is_none());
}

#[test]
fn sign_out_waits_for_real_vault_write_then_removes_late_credentials() {
    let fixture = Fixture::new();
    let (entered, writing) = mpsc::channel();
    let (release, blocked) = mpsc::channel();
    *fixture.store.delayed_write.lock().unwrap() = Some((entered, blocked));
    let (manager, _) = fixture.manager(true);
    manager.sign_in();
    writing.recv_timeout(Duration::from_secs(8)).unwrap();
    manager.sign_out();
    assert_eq!(manager.status(), Status::Checking);
    release.send(()).unwrap();
    wait(&manager, |status| *status == Status::SignedOut);
    assert!(fixture
        .store
        .get(&fixture.config.cache_key)
        .unwrap()
        .is_none());
}

#[test]
fn canceled_post_commit_publication_is_removed_without_erasing_a_new_session() {
    let fixture = Fixture::new();
    let (manager, _) = fixture.manager(true);
    manager.sign_in();
    signed_in(&manager);
    // Reproduce the gap after vault commit but before worker publishes its profile.
    let (generation, cancel) = manager.begin(Status::Checking);
    let mut credential = cache(fixture.store.as_ref(), &fixture.config.cache_key);
    credential.commit_id = cancel.id.clone();
    let verified = Verified {
        profile: Profile {
            subject: credential.subject.clone(),
            name: None,
            email: None,
            username: None,
        },
        credential,
        refresh_after: Duration::from_secs(60),
        prior_commit: None,
    };
    assert!(commit(&manager.inner, generation, &verified).is_ok());
    manager.cancel();
    let until = Instant::now() + Duration::from_secs(2);
    while fixture
        .store
        .get(&fixture.config.cache_key)
        .unwrap()
        .is_some()
    {
        assert!(
            Instant::now() < until,
            "canceled committed identity remained cached"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut fresh = Credential {
        version: 1,
        refresh_token: "synthetic-newer-refresh-test-only".into(),
        subject: "new-subject-test-only".into(),
        nonce: "new-nonce-test-only".into(),
        commit_id: "new-commit-test-only".into(),
    };
    fixture
        .store
        .set(
            &fixture.config.cache_key,
            &serde_json::to_string(&fresh).unwrap(),
        )
        .unwrap();
    remove_if(&manager.inner, &cancel.id).unwrap();
    assert!(fixture
        .store
        .get(&fixture.config.cache_key)
        .unwrap()
        .is_some());
    fresh.refresh_token.zeroize();
}

#[test]
fn obsolete_sign_out_does_not_delete_newer_credentials_and_delete_failures_are_visible() {
    let fixture = Fixture::new();
    let (manager, _) = fixture.manager(true);
    manager.sign_in();
    signed_in(&manager);
    let vault = manager.inner.vault.lock().unwrap();
    manager.sign_out();
    manager.cancel();
    manager.begin(Status::Checking);
    drop(vault);
    std::thread::sleep(Duration::from_millis(50));
    assert!(fixture
        .store
        .get(&fixture.config.cache_key)
        .unwrap()
        .is_some());
    fixture.store.fail_delete.store(true, Ordering::SeqCst);
    manager.sign_out();
    assert_eq!(
        wait(&manager, |status| matches!(status, Status::Error(_))),
        Status::Error(Failure::SecureStorage)
    );
    assert!(fixture
        .store
        .get(&fixture.config.cache_key)
        .unwrap()
        .is_some());
}

#[cfg(windows)]
#[test]
fn windows_credential_manager_roundtrip_restore_and_sign_out() {
    struct QaStore;
    impl SecretStore for QaStore {
        fn get(&self, key: &str) -> Result<Option<String>, String> {
            crate::account::SystemStore.get(key)
        }
        fn set(&self, key: &str, secret: &str) -> Result<(), String> {
            crate::account::SystemStore.set(key, secret)
        }
        fn delete(&self, key: &str) -> Result<(), String> {
            windows_delete(key)
        }
        fn persistent(&self) -> bool {
            true
        }
    }
    struct Cleanup(String);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = windows_delete(&self.0);
        }
    }
    let fixture = Fixture::new();
    let _cleanup = Cleanup(fixture.config.cache_key.clone());
    let store: Arc<dyn SecretStore> = Arc::new(QaStore);
    // Exercise actual protected orphan cleanup too: absent root is insufficient
    // evidence for a successful sign-out after a previous partial OS failure.
    for part in [1, 3] {
        store
            .set(
                &format!("{}.{part}", fixture.config.cache_key),
                "synthetic-orphan-qa-fragment-test-only",
            )
            .unwrap();
    }
    let (repair, _) = fixture.with_store(false, store.clone());
    repair.restore();
    wait(&repair, |status| *status == Status::SignedOut);
    for part in [1, 3] {
        assert!(store
            .get(&format!("{}.{part}", fixture.config.cache_key))
            .unwrap()
            .is_none());
    }
    let (manager, _) = fixture.with_store(true, store.clone());
    manager.sign_in();
    let profile = signed_in(&manager);
    assert!(store.get(&fixture.config.cache_key).unwrap().is_some());
    let (restarted, _) = fixture.with_store(false, store.clone());
    restarted.restore();
    assert_eq!(signed_in(&restarted), profile);
    restarted.sign_out();
    wait(&restarted, |status| *status == Status::SignedOut);
    assert!(store.get(&fixture.config.cache_key).unwrap().is_none());
}

#[test]
fn orphaned_credential_pieces_and_partial_delete_retry_are_fully_removed() {
    let key = "ugn-worlds.microsoft-identity.qa.synthetic-pieces-test-only";
    let other = "unrelated-account-test-only";
    let mut pieces = HashMap::from([
        (format!("{key}.1"), "one"),
        (format!("{key}.3"), "three"),
        (other.into(), "unrelated"),
    ]);
    let failed = erase_managed_parts(key, |part| {
        if part == format!("{key}.1") {
            return Err("synthetic delete refusal".into());
        }
        pieces.remove(part);
        Ok(())
    });
    assert!(failed.is_err());
    assert!(pieces.contains_key(&format!("{key}.1")));
    assert!(!pieces.contains_key(&format!("{key}.3")));
    assert!(erase_managed_parts(key, |part| {
        pieces.remove(part);
        Ok(())
    })
    .is_ok());
    assert_eq!(pieces.len(), 1);
    assert!(pieces.contains_key(other));
}
