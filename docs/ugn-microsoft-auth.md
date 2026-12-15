# UGN Worlds Microsoft sign-in

The UGN Worlds launcher uses a separate Microsoft identity sign-in. Its public
application ID is `0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2`. This ID may be stored in
source and release binaries. The desktop application has no client secret.

This integration authenticates a personal Microsoft account with the Microsoft
identity platform's authorization-code flow and S256 PKCE. The system browser
handles passwords, consent and multifactor authentication. The launcher receives
the authorization response through a temporary local callback and displays
verified identity information when Microsoft supplies it. See Microsoft's
[authorization-code flow](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-auth-code-flow).

## Microsoft Entra configuration

An owner of the application registration must complete these settings. The
client ID alone does not reveal whether they have already been configured.

1. Open the Microsoft Entra admin center, choose **App registrations**, and select
   the registration whose **Application (client) ID** is
   `0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2`.
2. Configure **Supported account types** to include personal Microsoft accounts.
   For this personal-account-only implementation, select **Personal Microsoft
   accounts only** (`signInAudience: PersonalMicrosoftAccount`). Requests use the
   `consumers` authority rather than a workforce tenant.
3. Under **Authentication**, use **Add a platform → Mobile and desktop
   applications** and add this exact redirect URI:

   ```text
   http://localhost/ugn-worlds/microsoft/callback
   ```

   Preserve the path and its case, without an extra trailing slash. Do not
   register this callback as a **Web** or **Single-page application** callback.
4. Keep **Implicit grant and hybrid flows** disabled. This implementation obtains
   an authorization code and redeems it with its per-request PKCE verifier.
5. Keep **Allow public client flows** disabled for this code-only integration.
   That toggle enables fallback flows such as device-code/password/IWA. The
   native redirect platform identifies this authorization-code client as public.
   Do not enable legacy flows to repair a wrongly classified redirect.
6. Create no client secret or client certificate for this desktop client. If a
   future backend has its own confidential-client needs, its credentials belong
   on that server and must never be copied into the launcher.

Microsoft's current [public-client guidance](https://learn.microsoft.com/en-us/entra/identity-platform/msal-client-applications)
distinguishes the public-client fallback toggle from native authorization-code
redirect classification. Older broad desktop walkthroughs may describe device
code or other flows and therefore recommend different toggle settings.

### Callback and authority values

| Setting | Value |
| --- | --- |
| Authorization authority | `https://login.microsoftonline.com/consumers` |
| Expected consumer ID-token issuer | `https://login.microsoftonline.com/9188040d-6c67-4c5b-b112-36a304b66dad/v2.0` |
| Registered native redirect | `http://localhost/ugn-worlds/microsoft/callback` |
| Runtime redirect | `http://localhost:<temporary-port>/ugn-worlds/microsoft/callback` |
| Local listener | IPv4 `127.0.0.1`, an OS-selected temporary port |
| Authorization response | `response_type=code`, `response_mode=query`, `code_challenge_method=S256` |

Entra ignores the port when matching a `localhost` redirect; the path still has
to match. Register one native URI instead of multiple entries that differ only
by port. The temporary HTTP callback stays on the local computer; it is not a
public HTTP authentication service. Keep the native platform classification even
if an application registration also serves another product. See Microsoft's
[redirect URI rules](https://learn.microsoft.com/en-us/entra/identity-platform/reply-url).

The launcher binds its listener before opening the browser, validates the
per-attempt state and ID-token nonce, and closes the callback when that attempt
finishes, is canceled or times out. The PKCE verifier remains inside the native
launcher rather than being sent through the browser callback. No external
custom-URI handler or embedded password page is required.

Microsoft's public [consumer discovery document](https://login.microsoftonline.com/consumers/v2.0/.well-known/openid-configuration)
advertises these provider endpoints and RS256 signing. Inspecting that public
document checks provider configuration, not this application's registration or
a successful user login.

### Permissions

The sign-in request is limited to these OpenID Connect scopes:

| Scope | Launcher use |
| --- | --- |
| `openid` | Receive a verifiable identity token and subject identifier. |
| `profile` | Display the user's name or preferred username when present. |
| `email` | Display an optional email claim when present. |
| `offline_access` | Renew sign-in without repeatedly opening the browser. |

No Microsoft Graph `User.Read`, mail, contacts, Xbox or Minecraft permission is
requested by the UGN identity flow. Do not add `.default`, application permissions
or administrator privileges to make this basic sign-in work. Remove unnecessary
default Graph permissions from this registration if it is dedicated to this
launcher and no other application uses them. See Microsoft's
[OIDC scope definitions](https://learn.microsoft.com/en-us/entra/identity-platform/scopes-oidc).

Names, email addresses and preferred usernames can be absent or change. They are
display information, not ownership identifiers or authorization decisions. The
signed token's issuer and subject identify the account; an email address must
not be used as a substitute. Microsoft documents these distinctions in its
[ID-token claim reference](https://learn.microsoft.com/en-us/entra/identity-platform/id-token-claims-reference).

## Protected sign-in state

Authentication and cache work run outside the UI thread. Tokens stay in the
native authentication layer; UI state contains only sanitized status and profile
information. Tokens, authorization codes, PKCE verifiers, callback URLs and raw
provider responses must not appear in logs, screenshots, source control or
release archives.

The implementation stays in the existing Rust/GPUI launcher:

- `launcher/src/microsoft_identity.rs` owns OIDC/PKCE, verification, cache and
  authentication lifecycle, using the pinned Rust `openidconnect` library.
- `launcher/src/microsoft_identity_ui.rs` renders the existing launcher's account
  card and receives only public status/profile values.
- The existing legacy game-account and launch modules keep their separate types
  and permission checks. No .NET/JavaScript sidecar or second launcher is added.

On Windows, persistent credentials use Windows Credential Manager through the
launcher's existing native `keyring` integration. The logical service is
`us.universalgaming.ugn-worlds.launcher`; the separate identity key is
`ugn-worlds.microsoft-identity.v1`. This key does not hold a legacy game account.
Credential-sized pieces remain in Credential Manager. The protected record
contains the renewal credential and identity-binding metadata; raw access/ID
tokens are not persisted. No plaintext token file is created in the launcher
folder or repository. If protected storage is unavailable, sign-in fails with a
secure-storage error rather than falling back to an unprotected persistent file
or pretending that persistent sign-in succeeded.

The protected record includes a random operation identifier so canceling an old
attempt can remove its own commit without deleting a newer sign-in. A separate
nonsecret process-lock file at
`%LOCALAPPDATA%/UGN Studios/UGN Worlds/microsoft-identity.lock` serializes shared
cache operations. It contains no authentication token. Renewal checks the prior
cache operation identifier before replacing it, so an old process cannot restore
a session that another process has already removed or replaced.

**Sign Out** removes this launcher's UGN identity credentials and clears its
in-memory identity. It does not clear another launcher's accounts, remove
Microsoft browser cookies, revoke all Microsoft sessions, or sign the person out
of Windows. A subsequent browser sign-in can therefore reuse an existing
Microsoft browser session. Cancellation and sign-out also invalidate in-flight
work so an old response cannot silently sign the person back in.

If a session expires or Microsoft requires fresh interaction, the launcher asks
for sign-in again. Transient network failure must show a retryable state without
inventing authentication success or game access. Closing the external browser
alone may not notify the launcher; the launcher provides cancellation and a
bounded callback wait.

Initial ID-token verification requires the authorization attempt's nonce.
Renewed ID tokens must retain the account's issuer and subject and pass the same
signature, audience and lifetime checks. A renewal can omit `nonce`; if present,
it must match the original value, as specified by
[OpenID Connect Core, section 12.2](https://openid.net/specs/openid-connect-core-1_0.html#RefreshTokenResponse).

## UGN service access is a separate boundary

Microsoft sign-in establishes identity. It grants no UGN Worlds ownership,
subscription, server role, purchase, multiplayer entitlement or administrative
access. This change does not implement a UGN account/ownership server, and no
UGN entitlement endpoint or service API credentials were supplied.

Any future paid or restricted UGN service must authorize requests on a trusted
backend. That backend must validate credentials intended for its own API,
including signature, issuer, audience, lifetime and required scopes, map a stable
verified account identifier to server-owned entitlement records, and deny access
when validation or the ownership lookup fails. A client-provided name, email,
cached boolean or UI sign-in status cannot grant access. ID tokens and access
tokens issued for another resource must not be repurposed as authorization for
an arbitrary UGN service.

The existing preview branch still contains legacy Horizon compatibility features
whose game resources and ownership checks are independent. The new public client
ID is not assigned to `HORIZON_MSA_CLIENT_ID`, and the new UGN identity path does
not invoke the legacy device-code/Xbox/Minecraft chain or populate its account
records. Normal Java, upstream-release and online compatibility paths retain
their ownership/resource checks. The explicit [local preview testing
mode](ugn-local-preview.md) separately permits account-free single-player
testing of the bundled native preview with already locally prepared, licensed
resources. It requests the game's single-player restriction, which blocks
external joins, LAN hosting and dedicated-server use. Microsoft sign-in does not
enable that mode or grant ownership. These changes do not convert the underlying
game/runtime dependency into a newly independent asset set or provide a UGN
online entitlement backend.

The preview's local-only update policy and upstream-replacement guards also
remain in force. UGN production download hosting, signed update metadata and
Windows code signing need their own configuration; authentication does not
enable or establish those services.

## Validation and manual acceptance

Run launcher builds and tests from `launcher/`, using the existing Rust/MSVC
toolchain and pinned lockfile. Keep test homes, caches, clipboard/trash/desktop
targets and generated evidence outside tracked source, as described in
`AGENTS.md`. Automated authentication tests must use injected memory storage or
unique test-only Credential Manager keys and local mock identity endpoints.
An isolated launcher home alone does not change a fixed OS credential key.

```powershell
cargo check --locked
cargo test --locked --lib
cargo build --locked --release
```

Noninteractive tests can exercise PKCE, callback validation and cleanup, signed
ID-token verification, expiry, cache renewal, failed secure storage, sign-out and
late-response races. They cannot prove that the owner's live Microsoft app
registration is configured correctly or complete a person's consent/MFA flow.

After setting up Entra, perform these manual acceptance checks with a personal
Microsoft account:

1. Start the compiled UGN launcher and select **Sign in with Microsoft**. Confirm
   the default browser opens a Microsoft-hosted page and the launcher does not
   ask for a password.
2. Sign in and consent to the displayed identity permissions. Confirm control
   returns to the local callback, the launcher displays the correct name, and
   missing optional profile fields do not cause an error.
3. Close and reopen the launcher. Confirm protected cached sign-in restores and
   that renewal does not require a browser while the provider permits it.
4. Start another sign-in and cancel it. Also close the browser without completing
   sign-in, then cancel or allow the bounded wait to expire. The UI must recover,
   and a canceled callback must not later restore the account.
5. Disconnect the network during sign-in and renewal. Confirm a useful retryable
   error, responsive UI and no authenticated UGN entitlement state.
6. Select **Sign Out**, then restart. Confirm this launcher's cached identity is
   gone. Browser cookies may remain; that is expected and is not a sign-out
   failure.
7. Recheck existing verification, preparation and permitted launch paths. UGN
   identity must neither bypass nor mutate their separate ownership state.

Record the tested launcher revision, executable SHA-256, Windows/browser
versions and actual outcomes. Never include account tokens or screenshots of
authorization response URLs in those records. A successful compile or mocked
test must not be described as a completed live Microsoft login.
