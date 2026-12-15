//! Independent UGN Worlds identity. This module never supplies a Minecraft account,
//! an ownership decision, or a game-service credential. Secrets never leave workers.
use crate::account::SecretStore;
use base64::Engine as _;
use openidconnect::core::{
    CoreAuthenticationFlow, CoreClient, CoreJsonWebKeySet, CoreJwsSigningAlgorithm,
    CoreProviderMetadata, CoreTokenResponse,
};
use openidconnect::{
    AccessTokenHash, AuthType, AuthorizationCode, ClientId, CsrfToken, EndpointMaybeSet,
    EndpointNotSet, EndpointSet, HttpRequest, HttpResponse, Nonce, NonceVerifier,
    OAuth2TokenResponse, PkceCodeChallenge, RedirectUrl, RefreshToken, RequestTokenError, Scope,
    TokenResponse,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use zeroize::{Zeroize, Zeroizing};

pub const CLIENT_ID: &str = "0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2";
const CACHE_KEY: &str = "ugn-worlds.microsoft-identity.v1";
const CALLBACK_PATH: &str = "/ugn-worlds/microsoft/callback";
const METADATA: &str =
    "https://login.microsoftonline.com/consumers/v2.0/.well-known/openid-configuration";
const ISSUER: &str = "https://login.microsoftonline.com/9188040d-6c67-4c5b-b112-36a304b66dad/v2.0";
const AUTHORIZE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
const TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const JWKS: &str = "https://login.microsoftonline.com/consumers/discovery/v2.0/keys";
const HTTP_LIMIT: usize = 1024 * 1024;
const HEADER_LIMIT: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub subject: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub username: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Network,
    Configuration,
    SecureStorage,
    InvalidResponse,
    Timeout,
    Browser,
    Busy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    SignedOut,
    Checking,
    WaitingForBrowser,
    SignedIn(Profile),
    Cancelled,
    ReauthenticationRequired,
    Error(Failure),
}

#[derive(Clone)]
pub struct IdentityManager {
    inner: Arc<Inner>,
}

type Browser = dyn Fn(&str) -> Result<(), Failure> + Send + Sync;

struct Inner {
    state: Mutex<View>,
    // Held over actual vault reads/writes, not merely over a bounded wrapper's
    // scheduling. In-flight commits cannot race past a successful sign-out.
    vault: Arc<Mutex<()>>,
    store: Arc<dyn SecretStore>,
    browser: Arc<Browser>,
    config: Config,
}

struct View {
    generation: u64,
    status: Status,
    cancel: Option<Cancel>,
    refresh_at: Option<Instant>,
}

#[derive(Clone)]
struct Config {
    metadata: String,
    issuer: String,
    authorize: String,
    token: String,
    jwks: String,
    client_id: String,
    cache_key: String,
    login_timeout: Duration,
    lock_file: Option<std::path::PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            metadata: METADATA.into(),
            issuer: ISSUER.into(),
            authorize: AUTHORIZE.into(),
            token: TOKEN.into(),
            jwks: JWKS.into(),
            client_id: CLIENT_ID.into(),
            cache_key: CACHE_KEY.into(),
            login_timeout: Duration::from_secs(300),
            lock_file: dirs::data_local_dir()
                .map(|path| path.join("UGN Studios/UGN Worlds/microsoft-identity.lock")),
        }
    }
}

#[derive(Clone)]
struct Cancel {
    signal: watch::Sender<bool>,
    id: String,
}
impl Cancel {
    fn new() -> Self {
        Self {
            signal: watch::channel(false).0,
            id: CsrfToken::new_random().secret().clone(),
        }
    }
    fn stop(&self) {
        self.signal.send_replace(true);
    }
    fn stopped(&self) -> bool {
        *self.signal.borrow()
    }
    async fn wait(&self) {
        let mut receiver = self.signal.subscribe();
        loop {
            if *receiver.borrow() {
                return;
            }
            if receiver.changed().await.is_err() {
                return;
            }
        }
    }
}

// Intentionally no Debug: neither cache credentials nor protocol responses are
// suitable for logs, errors, UI messages, command lines, or a game launch.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Credential {
    version: u8,
    refresh_token: String,
    subject: String,
    nonce: String,
    commit_id: String,
}
impl Drop for Credential {
    fn drop(&mut self) {
        self.refresh_token.zeroize();
        self.nonce.zeroize();
    }
}

struct Verified {
    profile: Profile,
    credential: Credential,
    refresh_after: Duration,
    prior_commit: Option<String>,
}
enum Outcome {
    SignedIn(Box<Verified>),
    SignedOut,
    ReauthenticationRequired,
}
enum WorkError {
    Failed(Failure),
    Cancelled,
    SessionChanged,
}
impl From<Failure> for WorkError {
    fn from(value: Failure) -> Self {
        Self::Failed(value)
    }
}

struct NativeStore;
impl SecretStore for NativeStore {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        if !self.persistent() {
            return Err("Secure identity storage is unavailable".into());
        }
        #[cfg(all(windows, not(test)))]
        {
            crate::account::SystemStore.get(key)
        }
        #[cfg(not(all(windows, not(test))))]
        {
            let _ = key;
            Err("Secure identity storage is unavailable".into())
        }
    }
    fn set(&self, key: &str, secret: &str) -> Result<(), String> {
        if !self.persistent() {
            return Err("Secure identity storage is unavailable".into());
        }
        #[cfg(all(windows, not(test)))]
        {
            crate::account::SystemStore.set(key, secret)
        }
        #[cfg(not(all(windows, not(test))))]
        {
            let _ = (key, secret);
            Err("Secure identity storage is unavailable".into())
        }
    }
    fn delete(&self, key: &str) -> Result<(), String> {
        if !self.persistent() {
            return Err("Secure identity storage is unavailable".into());
        }
        #[cfg(all(windows, not(test)))]
        {
            windows_delete(key)
        }
        #[cfg(not(all(windows, not(test))))]
        {
            let _ = key;
            Err("Secure identity storage is unavailable".into())
        }
    }
    fn persistent(&self) -> bool {
        cfg!(all(windows, not(test)))
            && std::env::var_os("HORIZON_NO_KEYCHAIN").is_none()
            && dirs::data_local_dir().is_some()
    }
}

// The inherited splitter stops deleting at its first absent piece. This cache
// owns a bounded namespace and must also remove pieces after a gap/failed delete.
#[cfg(any(windows, test))]
fn erase_managed_parts(
    key: &str,
    mut remove: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    if !key.starts_with("ugn-worlds.microsoft-identity.") {
        return Err("Identity credential namespace is invalid".into());
    }
    let mut failed = false;
    for part in 0..=66 {
        let name = if part == 0 {
            key.to_owned()
        } else {
            format!("{key}.{part}")
        };
        failed |= remove(&name).is_err();
    }
    if failed {
        Err("Identity credential deletion failed".into())
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn windows_delete(key: &str) -> Result<(), String> {
    erase_managed_parts(key, |part| {
        match keyring::Entry::new(crate::account::SERVICE, part)
            .and_then(|entry| entry.delete_credential())
        {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err("Identity credential deletion failed".into()),
        }
    })
}

impl Default for IdentityManager {
    fn default() -> Self {
        Self::new()
    }
}
impl IdentityManager {
    /// Construction is side-effect free. All network and keychain I/O runs on workers.
    pub fn new() -> Self {
        Self::configured(
            Config::default(),
            Arc::new(NativeStore),
            Arc::new(open_browser),
        )
    }
    fn configured(config: Config, store: Arc<dyn SecretStore>, browser: Arc<Browser>) -> Self {
        let vault = vault_lock(&config.cache_key);
        Self {
            inner: Arc::new(Inner {
                state: Mutex::new(View {
                    generation: 0,
                    status: Status::SignedOut,
                    cancel: None,
                    refresh_at: None,
                }),
                vault,
                store,
                browser,
                config,
            }),
        }
    }
    pub fn status(&self) -> Status {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status
            .clone()
    }
    pub fn restore(&self) {
        self.start(false);
    }
    pub fn sign_in(&self) {
        self.start(true);
    }
    pub fn tick(&self) {
        let due = {
            let state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            matches!(state.status, Status::SignedIn(_))
                && state.refresh_at.is_some_and(|at| Instant::now() >= at)
                && state.cancel.is_none()
        };
        if due {
            self.restore();
        }
    }
    pub fn cancel(&self) {
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cancel) = state.cancel.take() {
            cancel.stop();
            state.generation = state.generation.wrapping_add(1);
            state.status = Status::Cancelled;
            state.refresh_at = None;
            let generation = state.generation;
            let inner = self.inner.clone();
            drop(state);
            spawn(move || {
                let result = remove_if(&inner, &cancel.id);
                if result.is_err() && current(&inner, generation) {
                    finish(&inner, generation, Err(Failure::SecureStorage.into()));
                }
            });
        }
    }
    pub fn sign_out(&self) {
        let generation = self.begin(Status::Checking).0;
        let inner = self.inner.clone();
        spawn(move || {
            let _vault = inner.vault.lock().unwrap_or_else(|e| e.into_inner());
            if !current(&inner, generation) {
                return;
            }
            let result = process_lock(&inner.config).and_then(|_file| {
                if !current(&inner, generation) {
                    return Ok(());
                }
                if inner.store.persistent() {
                    inner
                        .store
                        .delete(&inner.config.cache_key)
                        .map_err(|_| Failure::SecureStorage)
                } else {
                    Err(Failure::SecureStorage)
                }
            });
            if current(&inner, generation) {
                finish(
                    &inner,
                    generation,
                    result.map(|_| Outcome::SignedOut).map_err(WorkError::from),
                );
            }
        });
    }
    fn begin(&self, status: Status) -> (u64, Cancel) {
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        let previous = state.cancel.take();
        if let Some(cancel) = &previous {
            cancel.stop();
        }
        state.generation = state.generation.wrapping_add(1);
        state.status = status;
        state.refresh_at = None;
        let cancel = Cancel::new();
        state.cancel = Some(cancel.clone());
        let result = (state.generation, cancel);
        drop(state);
        if let Some(previous) = previous {
            let inner = self.inner.clone();
            spawn(move || {
                let _ = remove_if(&inner, &previous.id);
            });
        }
        result
    }
    fn start(&self, interactive: bool) {
        let (generation, cancel) = self.begin(Status::Checking);
        let inner = self.inner.clone();
        spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|_| WorkError::Failed(Failure::Configuration))
                .and_then(|runtime| {
                    runtime.block_on(async {
                        if !inner.store.persistent() {
                            return Err(Failure::SecureStorage.into());
                        }
                        let result = if interactive {
                            authenticate(&inner, generation, &cancel).await
                        } else {
                            restore(&inner, generation, &cancel).await
                        }?;
                        if let Outcome::SignedIn(ref verified) = result {
                            commit(&inner, generation, verified)?;
                        }
                        Ok(result)
                    })
                });
            finish(&inner, generation, result);
        });
    }
}

fn spawn(work: impl FnOnce() + Send + 'static) {
    // The worker never touches GPUI or logs provider/credential data.
    std::thread::spawn(work);
}
fn current(inner: &Inner, generation: u64) -> bool {
    inner
        .state
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .generation
        == generation
}
fn finish(inner: &Inner, generation: u64, result: Result<Outcome, WorkError>) {
    let mut state = inner.state.lock().unwrap_or_else(|e| e.into_inner());
    if state.generation != generation {
        return;
    }
    state.cancel = None;
    state.status = match result {
        Ok(Outcome::SignedIn(value)) => {
            state.refresh_at = Some(Instant::now() + value.refresh_after);
            Status::SignedIn(value.profile)
        }
        Ok(Outcome::SignedOut) => Status::SignedOut,
        Ok(Outcome::ReauthenticationRequired) => Status::ReauthenticationRequired,
        Err(WorkError::Cancelled) => Status::Cancelled,
        Err(WorkError::SessionChanged) => Status::ReauthenticationRequired,
        Err(WorkError::Failed(failure)) => Status::Error(failure),
    };
}
fn vault_lock(key: &str) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<std::collections::HashMap<String, Weak<Mutex<()>>>>> =
        OnceLock::new();
    let mut locks = LOCKS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(lock) = locks.get(key).and_then(Weak::upgrade) {
        return lock;
    }
    let lock = Arc::new(Mutex::new(()));
    locks.insert(key.into(), Arc::downgrade(&lock));
    lock
}
fn process_lock(config: &Config) -> Result<Option<std::fs::File>, Failure> {
    let Some(path) = &config.lock_file else {
        return Ok(None);
    };
    let parent = path.parent().ok_or(Failure::SecureStorage)?;
    std::fs::create_dir_all(parent).map_err(|_| Failure::SecureStorage)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|_| Failure::SecureStorage)?;
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20))
            }
            _ => return Err(Failure::SecureStorage),
        }
    }
}
fn remove_if(inner: &Inner, commit_id: &str) -> Result<(), Failure> {
    let _vault = inner.vault.lock().unwrap_or_else(|e| e.into_inner());
    if !inner.store.persistent() {
        return Ok(());
    }
    let _file = process_lock(&inner.config)?;
    let raw = inner
        .store
        .get(&inner.config.cache_key)
        .map_err(|_| Failure::SecureStorage)?
        .map(Zeroizing::new);
    if raw
        .as_ref()
        .and_then(|raw| serde_json::from_str::<Credential>(raw).ok())
        .is_some_and(|credential| credential.commit_id == commit_id)
    {
        inner
            .store
            .delete(&inner.config.cache_key)
            .map_err(|_| Failure::SecureStorage)?;
    }
    Ok(())
}
fn commit(inner: &Inner, generation: u64, verified: &Verified) -> Result<(), WorkError> {
    let _vault = inner.vault.lock().unwrap_or_else(|e| e.into_inner());
    let _file = process_lock(&inner.config)?;
    if !current(inner, generation) {
        return Err(WorkError::Cancelled);
    }
    if let Some(expected) = &verified.prior_commit {
        let raw = inner
            .store
            .get(&inner.config.cache_key)
            .map_err(|_| Failure::SecureStorage)?
            .map(Zeroizing::new);
        if !raw
            .as_ref()
            .and_then(|raw| serde_json::from_str::<Credential>(raw).ok())
            .is_some_and(|credential| credential.commit_id == *expected)
        {
            return Err(WorkError::SessionChanged);
        }
    }
    let raw = Zeroizing::new(
        serde_json::to_string(&verified.credential).map_err(|_| Failure::InvalidResponse)?,
    );
    if raw.len() > 64 * 1024 {
        return Err(Failure::InvalidResponse.into());
    }
    let result = inner.store.set(&inner.config.cache_key, &raw);
    // Cancellation may happen while the actual OS call is in progress. A later
    // sign-out waits for this cleanup, so it cannot be followed by this write.
    if !current(inner, generation) {
        inner
            .store
            .delete(&inner.config.cache_key)
            .map_err(|_| Failure::SecureStorage)?;
        return Err(WorkError::Cancelled);
    }
    if result.is_err() {
        let _ = inner.store.delete(&inner.config.cache_key);
        return Err(Failure::SecureStorage.into());
    }
    Ok(())
}

type Client = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

#[derive(Debug)]
struct TransportError;
impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("identity transport failed")
    }
}
impl std::error::Error for TransportError {}

struct Http(reqwest::Client);
impl Http {
    fn new() -> Result<Self, Failure> {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map(Self)
            .map_err(|_| Failure::Configuration)
    }
    async fn bytes(
        &self,
        response: reqwest::Response,
    ) -> Result<(reqwest::StatusCode, reqwest::header::HeaderMap, Vec<u8>), TransportError> {
        let status = response.status();
        let headers = response.headers().clone();
        let mut response = response;
        if response
            .content_length()
            .is_some_and(|length| length > HTTP_LIMIT as u64)
        {
            return Err(TransportError);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| TransportError)? {
            if body.len() + chunk.len() > HTTP_LIMIT {
                return Err(TransportError);
            }
            body.extend_from_slice(&chunk);
        }
        Ok((status, headers, body))
    }
    async fn get<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        cancel: &Cancel,
    ) -> Result<T, WorkError> {
        let work = async {
            let response = self.0.get(url).send().await.map_err(|_| Failure::Network)?;
            let (status, _, body) = self.bytes(response).await.map_err(|_| Failure::Network)?;
            if !status.is_success() {
                return Err(WorkError::Failed(Failure::Network));
            }
            serde_json::from_slice(&body).map_err(|_| WorkError::Failed(Failure::InvalidResponse))
        };
        tokio::select! { biased; _ = cancel.wait() => Err(WorkError::Cancelled), result = work => result }
    }
    async fn request(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        let (parts, body) = request.into_parts();
        let response = self
            .0
            .request(parts.method, parts.uri.to_string())
            .headers(parts.headers)
            .body(body)
            .send()
            .await
            .map_err(|_| TransportError)?;
        let (status, headers, body) = self.bytes(response).await?;
        let mut builder = openidconnect::http::Response::builder().status(status);
        *builder.headers_mut().ok_or(TransportError)? = headers;
        builder.body(body).map_err(|_| TransportError)
    }
}

async fn client(inner: &Inner, http: &Http, cancel: &Cancel) -> Result<Client, WorkError> {
    // Consumers discovery has a tenant-specific issuer. Never disable issuer
    // verification to accommodate /consumers or Microsoft's /common template.
    let metadata: CoreProviderMetadata = http.get(&inner.config.metadata, cancel).await?;
    if metadata.issuer().as_str() != inner.config.issuer
        || metadata.authorization_endpoint().as_str() != inner.config.authorize
        || metadata.token_endpoint().map(|url| url.as_str()) != Some(inner.config.token.as_str())
        || metadata.jwks_uri().as_str() != inner.config.jwks
    {
        return Err(Failure::Configuration.into());
    }
    let jwks: CoreJsonWebKeySet = http.get(&inner.config.jwks, cancel).await?;
    Ok(CoreClient::from_provider_metadata(
        metadata.set_jwks(jwks),
        ClientId::new(inner.config.client_id.clone()),
        None,
    )
    .set_auth_type(AuthType::RequestBody))
}

async fn authenticate(
    inner: &Inner,
    generation: u64,
    cancel: &Cancel,
) -> Result<Outcome, WorkError> {
    let http = Http::new()?;
    let client = client(inner, &http, cancel).await?;
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|_| Failure::Network)?;
    let port = listener.local_addr().map_err(|_| Failure::Network)?.port();
    let redirect = format!("http://localhost:{port}{CALLBACK_PATH}");
    let client =
        client.set_redirect_uri(RedirectUrl::new(redirect).map_err(|_| Failure::Configuration)?);
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, state, nonce) = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .add_scope(Scope::new("profile".into()))
        .add_scope(Scope::new("email".into()))
        .add_scope(Scope::new("offline_access".into()))
        .add_extra_param("response_mode", "query")
        .add_extra_param("prompt", "select_account")
        .set_pkce_challenge(challenge)
        .url();
    {
        let mut view = inner.state.lock().unwrap_or_else(|e| e.into_inner());
        if view.generation != generation {
            return Err(WorkError::Cancelled);
        }
        view.status = Status::WaitingForBrowser;
    }
    if cancel.stopped() {
        return Err(WorkError::Cancelled);
    }
    // Do not put an OS shell handler in Tokio's blocking pool: dropping that
    // runtime waits for stuck handlers. An owned detached opener holds no socket,
    // verifier, credential or application-state capability and can never commit.
    let (opened, receive) = tokio::sync::oneshot::channel();
    let browser = inner.browser.clone();
    let address = url.to_string();
    spawn(move || {
        let _ = opened.send(browser(&address));
    });
    let code = tokio::select! {
        biased; _ = cancel.wait() => return Err(WorkError::Cancelled),
        result = tokio::time::timeout(inner.config.login_timeout, async {
            receive.await.map_err(|_| Failure::Browser)??;
            callback(&listener, port, &state, cancel).await
        }) => result.map_err(|_| Failure::Timeout)??,
    };
    drop(listener);
    let request = client
        .exchange_code(AuthorizationCode::new(code))
        .map_err(|_| Failure::Configuration)?
        .set_pkce_verifier(verifier);
    let transport = |request| http.request(request);
    let response = tokio::select! { biased; _ = cancel.wait() => return Err(WorkError::Cancelled), result = request.request_async(&transport) => result.map_err(token_failure)? };
    let mut verified = verify(&client, response, nonce.secret(), None)?;
    verified.credential.commit_id = cancel.id.clone();
    Ok(Outcome::SignedIn(Box::new(verified)))
}

fn token_failure(
    error: RequestTokenError<
        TransportError,
        openidconnect::StandardErrorResponse<openidconnect::core::CoreErrorResponseType>,
    >,
) -> WorkError {
    match error {
        RequestTokenError::Request(_) => Failure::Network.into(),
        RequestTokenError::ServerResponse(response)
            if response.error().as_ref() == "invalid_grant" =>
        {
            WorkError::Failed(Failure::InvalidResponse)
        }
        _ => Failure::InvalidResponse.into(),
    }
}

async fn restore(inner: &Inner, generation: u64, cancel: &Cancel) -> Result<Outcome, WorkError> {
    let credential = {
        let _vault = inner.vault.lock().unwrap_or_else(|e| e.into_inner());
        let _file = process_lock(&inner.config)?;
        if !current(inner, generation) {
            return Err(WorkError::Cancelled);
        }
        let Some(raw) = inner
            .store
            .get(&inner.config.cache_key)
            .map_err(|_| Failure::SecureStorage)?
        else {
            // Missing piece zero is not proof that a previous partial deletion
            // removed every protected piece.
            inner
                .store
                .delete(&inner.config.cache_key)
                .map_err(|_| Failure::SecureStorage)?;
            return Ok(Outcome::SignedOut);
        };
        let raw = Zeroizing::new(raw);
        let parsed = if raw.len() <= 64 * 1024 {
            serde_json::from_str::<Credential>(&raw).ok()
        } else {
            None
        };
        match parsed.filter(|value| {
            value.version == 1
                && !value.refresh_token.is_empty()
                && !value.subject.is_empty()
                && !value.nonce.is_empty()
                && !value.commit_id.is_empty()
        }) {
            Some(value) => value,
            None => {
                inner
                    .store
                    .delete(&inner.config.cache_key)
                    .map_err(|_| Failure::SecureStorage)?;
                return Ok(Outcome::ReauthenticationRequired);
            }
        }
    };
    let http = Http::new()?;
    let client = client(inner, &http, cancel).await?;
    let refresh = RefreshToken::new(credential.refresh_token.clone());
    let request = client
        .exchange_refresh_token(&refresh)
        .map_err(|_| Failure::Configuration)?
        .add_scope(Scope::new("openid".into()))
        .add_scope(Scope::new("profile".into()))
        .add_scope(Scope::new("email".into()))
        .add_scope(Scope::new("offline_access".into()));
    let transport = |request| http.request(request);
    let response = tokio::select! { biased; _ = cancel.wait() => return Err(WorkError::Cancelled), response = request.request_async(&transport) => response };
    match response {
        Ok(response) => {
            let mut verified = verify(&client, response, &credential.nonce, Some(&credential))?;
            verified.credential.commit_id = cancel.id.clone();
            Ok(Outcome::SignedIn(Box::new(verified)))
        }
        Err(RequestTokenError::ServerResponse(response))
            if response.error().as_ref() == "invalid_grant" =>
        {
            let _vault = inner.vault.lock().unwrap_or_else(|e| e.into_inner());
            let _file = process_lock(&inner.config)?;
            if !current(inner, generation) {
                return Err(WorkError::Cancelled);
            }
            let current = inner
                .store
                .get(&inner.config.cache_key)
                .map_err(|_| Failure::SecureStorage)?
                .map(Zeroizing::new);
            if current
                .as_ref()
                .and_then(|raw| serde_json::from_str::<Credential>(raw).ok())
                .is_some_and(|current| current.commit_id == credential.commit_id)
            {
                inner
                    .store
                    .delete(&inner.config.cache_key)
                    .map_err(|_| Failure::SecureStorage)?;
            }
            Ok(Outcome::ReauthenticationRequired)
        }
        Err(error) => Err(token_failure(error)),
    }
}

fn verify(
    client: &Client,
    response: CoreTokenResponse,
    nonce: &str,
    prior: Option<&Credential>,
) -> Result<Verified, WorkError> {
    let id_token = response.id_token().ok_or(Failure::InvalidResponse)?;
    let verifier = client
        .id_token_verifier()
        .set_allowed_algs([CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256]);
    let expected_nonce = Nonce::new(nonce.to_owned());
    // Refresh responses may omit nonce, but a supplied nonce must match the
    // original transaction. Initial authorization MUST include the nonce.
    let nonce_check = |actual: Option<&Nonce>| match (prior.is_some(), actual) {
        (true, None) => Ok(()),
        _ => (&expected_nonce).verify(actual),
    };
    let claims = id_token
        .claims(&verifier, nonce_check)
        .map_err(|_| Failure::InvalidResponse)?;
    if claims.subject().as_str().is_empty()
        || claims.subject().as_str().len() > 512
        || prior.is_some_and(|saved| saved.subject != claims.subject().as_str())
        || claims.issue_time() > chrono::Utc::now() + chrono::Duration::minutes(5)
    {
        return Err(Failure::InvalidResponse.into());
    }
    // Core's standard claim set does not include Microsoft's nbf. Inspect this
    // additional claim only AFTER the SDK has verified signature/issuer/audience.
    let encoded = id_token.to_string();
    let payload = encoded
        .split('.')
        .nth(1)
        .filter(|part| part.len() <= 64 * 1024)
        .ok_or(Failure::InvalidResponse)?;
    let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| Failure::InvalidResponse)?;
    let extra: serde_json::Value =
        serde_json::from_slice(&payload).map_err(|_| Failure::InvalidResponse)?;
    if extra.get("nbf").is_some_and(|not_before| {
        not_before
            .as_i64()
            .is_none_or(|not_before| not_before > chrono::Utc::now().timestamp())
    }) {
        return Err(Failure::InvalidResponse.into());
    }
    if let Some(expected) = claims.access_token_hash() {
        let actual = AccessTokenHash::from_token(
            response.access_token(),
            id_token
                .signing_alg()
                .map_err(|_| Failure::InvalidResponse)?,
            id_token
                .signing_key(&verifier)
                .map_err(|_| Failure::InvalidResponse)?,
        )
        .map_err(|_| Failure::InvalidResponse)?;
        if actual != *expected {
            return Err(Failure::InvalidResponse.into());
        }
    }
    let profile = Profile {
        subject: claims.subject().as_str().into(),
        name: claims
            .name()
            .and_then(|name| name.get(None))
            .and_then(|name| display(name.as_str())),
        email: claims.email().and_then(|email| display(email.as_str())),
        username: claims
            .preferred_username()
            .and_then(|username| display(username.as_str())),
    };
    let lifetime = (claims.expiration() - chrono::Utc::now())
        .to_std()
        .map_err(|_| Failure::InvalidResponse)?;
    if lifetime.is_zero() || lifetime > Duration::from_secs(24 * 60 * 60) {
        return Err(Failure::InvalidResponse.into());
    }
    let refresh_after = lifetime
        .checked_sub(Duration::from_secs(60))
        .filter(|value| !value.is_zero())
        .unwrap_or(lifetime);
    let refresh_token = response
        .refresh_token()
        .map(|token| token.secret().to_owned())
        .or_else(|| prior.map(|credential| credential.refresh_token.clone()))
        .filter(|value| !value.is_empty() && value.len() <= 32 * 1024)
        .ok_or(Failure::InvalidResponse)?;
    Ok(Verified {
        credential: Credential {
            version: 1,
            refresh_token,
            subject: profile.subject.clone(),
            nonce: nonce.into(),
            commit_id: String::new(),
        },
        profile,
        refresh_after,
        prior_commit: prior.map(|credential| credential.commit_id.clone()),
    })
}
fn display(value: &str) -> Option<String> {
    let clean: String = value
        .chars()
        .filter(|ch| !ch.is_control())
        .take(256)
        .collect();
    (!clean.trim().is_empty()).then_some(clean)
}

async fn callback(
    listener: &TcpListener,
    port: u16,
    state: &CsrfToken,
    cancel: &Cancel,
) -> Result<String, WorkError> {
    loop {
        let (mut stream, peer) = tokio::select! { biased; _ = cancel.wait() => return Err(WorkError::Cancelled), connection = listener.accept() => connection.map_err(|_| Failure::Network)? };
        if !peer.ip().is_loopback() {
            continue;
        }
        let parsed = tokio::select! { biased; _ = cancel.wait() => return Err(WorkError::Cancelled), result = tokio::time::timeout(Duration::from_secs(5), callback_request(&mut stream, port, state)) => result.unwrap_or(Err(())) };
        match parsed {
            Ok(result) => {
                answer(&mut stream, true).await;
                return result;
            }
            Err(()) => answer(&mut stream, false).await,
        }
    }
}

async fn callback_request(
    stream: &mut TcpStream,
    port: u16,
    state: &CsrfToken,
) -> Result<Result<String, WorkError>, ()> {
    let mut header = Vec::new();
    loop {
        let mut chunk = [0_u8; 512];
        let read = stream.read(&mut chunk).await.map_err(|_| ())?;
        if read == 0 || header.len() + read > HEADER_LIMIT {
            return Err(());
        }
        header.extend_from_slice(&chunk[..read]);
        if header.windows(4).any(|part| part == b"\r\n\r\n") {
            break;
        }
    }
    let raw = std::str::from_utf8(&header).map_err(|_| ())?;
    let mut lines = raw.split("\r\n");
    let request = lines.next().ok_or(())?.split(' ').collect::<Vec<_>>();
    if request.len() != 3
        || request[0] != "GET"
        || request[2] != "HTTP/1.1"
        || !request[1].starts_with('/')
        || request[1].starts_with("//")
        || request[1].contains('#')
    {
        return Err(());
    }
    let mut host = None;
    let mut length = None;
    for line in lines.by_ref().take_while(|line| !line.is_empty()) {
        let (name, value) = line.split_once(':').ok_or(())?;
        if name.eq_ignore_ascii_case("host") && host.replace(value.trim()).is_some() {
            return Err(());
        }
        if name.eq_ignore_ascii_case("content-length") && length.replace(value.trim()).is_some() {
            return Err(());
        }
        if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(());
        }
    }
    if !host.is_some_and(|host| host.eq_ignore_ascii_case(&format!("localhost:{port}")))
        || length.is_some_and(|length| length != "0")
    {
        return Err(());
    }
    let url =
        reqwest::Url::parse(&format!("http://localhost:{}{}", port, request[1])).map_err(|_| ())?;
    if url.path() != CALLBACK_PATH {
        return Err(());
    }
    let parameters = url.query_pairs().collect::<Vec<_>>();
    let one = |key: &str| {
        let values = parameters
            .iter()
            .filter(|(name, _)| name == key)
            .map(|(_, value)| value.as_ref())
            .collect::<Vec<_>>();
        (values.len() == 1).then(|| values[0])
    };
    let returned = one("state").ok_or(())?;
    // Hashing removes timing information about the random state's prefix.
    if Sha256::digest(returned.as_bytes()) != Sha256::digest(state.secret().as_bytes()) {
        return Err(());
    }
    let code = one("code");
    let error = one("error");
    match (code, error) {
        (Some(code), None)
            if !code.is_empty()
                && code.len() <= 4096
                && !parameters.iter().any(|(key, _)| key == "error") =>
        {
            Ok(Ok(code.into()))
        }
        (None, Some("access_denied")) if !parameters.iter().any(|(key, _)| key == "code") => {
            Ok(Err(WorkError::Cancelled))
        }
        (None, Some(_)) if !parameters.iter().any(|(key, _)| key == "code") => {
            Ok(Err(Failure::Configuration.into()))
        }
        _ => Err(()),
    }
}

async fn answer(stream: &mut TcpStream, accepted: bool) {
    let (status, message) = if accepted {
        ("200 OK", crate::i18n::tr("Authorization received. Continue in the UGN Worlds launcher to see the sign-in result. You can close this tab."))
    } else {
        (
            "400 Bad Request",
            crate::i18n::tr("This callback does not match the pending UGN Worlds sign-in."),
        )
    };
    let response = format!("HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{message}", message.len());
    let _ = tokio::time::timeout(
        Duration::from_secs(1),
        stream.write_all(response.as_bytes()),
    )
    .await;
}

fn open_browser(url: &str) -> Result<(), Failure> {
    // URL comes only from the verified provider configuration, never from UI text.
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Com::{
            CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
        };
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        struct Com;
        impl Drop for Com {
            fn drop(&mut self) {
                unsafe {
                    CoUninitialize();
                }
            }
        }
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
            .ok()
            .map_err(|_| Failure::Browser)?;
        let _com = Com;
        let operation = "open\0".encode_utf16().collect::<Vec<_>>();
        let address = url.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(operation.as_ptr()),
                PCWSTR(address.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        if result.0 as isize <= 32 {
            return Err(Failure::Browser);
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(program)
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|_| Failure::Browser)
    }
}

#[cfg(test)]
#[path = "microsoft_identity/tests.rs"]
mod tests;
