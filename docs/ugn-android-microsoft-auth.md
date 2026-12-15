# UGN Worlds Android Microsoft sign-in

The Android launcher uses Microsoft's supported MSAL Android SDK 8.7.1 with the
UGN-owned public client ID `0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2`. It opens an
external browser, uses the SDK's authorization code/PKCE flow and supports
personal Microsoft accounts through the consumers authority. No client secret is
generated or embedded. The profile action requests the `email` identity scope
alongside MSAL's automatic `openid profile offline_access` scopes and requests
no Microsoft Graph API permissions. The separate online-game action explicitly
requests `XboxLive.signin`; profile sign-in alone does not request that consent
or enable multiplayer.

The SDK owns its encrypted app-local token cache using Android Keystore-backed
encryption. UGN supplies no predefined encryption key or plaintext persistence.
The application checks that Android Keystore is available before initializing
sign-in and disables Android backup. Tokens are not extracted into game launch
arguments, logs, the UI or resource archives. SDK logcat and PII logging are
disabled. The UI reads only the SDK's account/profile information. Sign-out uses
MSAL's account-removal API and reports deletion failures so the player can retry.

## Required Microsoft Entra configuration

The Android platform registration is separate from the existing desktop callback.
An administrator of the existing UGN app registration must complete these steps
before interactive Android sign-in can succeed:

1. Open Microsoft Entra admin center, **App registrations**, and select the app
   whose application/client ID is `0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2`.
2. Confirm **Supported account types** includes personal Microsoft accounts.
   The Android client intentionally uses the consumers authority.
3. Open **Authentication → Add a platform → Android**.
4. Enter package name **`com.ugnstudios.worlds`**.
5. Enter this release signing-certificate SHA-1 hash in Base64:
   **`6pYyWbbK7ie3JweGLhOeU73d6yw=`**.
6. Register the platform and confirm the generated redirect is:
   `msauth://com.ugnstudios.worlds/6pYyWbbK7ie3JweGLhOeU73d6yw%3D`.
7. Keep this a public mobile client. Never create a client secret for the APK.
   Retain the existing desktop redirect so Windows sign-in keeps working.

The manifest callback uses the decoded path
`/6pYyWbbK7ie3JweGLhOeU73d6yw=`. MSAL's JSON uses the URL-encoded path as shown
above. Both refer to the same public release certificate. The release certificate
SHA-256 fingerprint is
`fe5b4f66dd85fe87e30650b7f64f0a3a0267cdd5f14990004f8d60c992c332b2`.
These public identifiers can be committed; the signing key and its password
remain outside Git and public artifacts. A differently signed development build
needs its own registered Android platform/callback. Preserve the release signing
identity so existing players can install future updates.

## Player behavior and validation

Sign-in initialization, returning to the launcher, cancellation, failed network
requests, expired sessions, secure-storage failures and failed sign-out have
sanitized states. Account restoration performs a normal SDK silent request;
expired credentials require interactive sign-in again. An unavailable Microsoft
session does not grant game access and does not prevent a separate local preview.
The optional UGN Microsoft profile is never passed as a compatible multiplayer
session or taken as proof of game ownership.

## Separate online-game authentication

The online-game action uses the same UGN-owned public client registration. It
does not reuse the Windows Horizon provider's application ID, credentials or
files. After the player's explicit Xbox consent, `AndroidGameIdentity` exchanges
the Microsoft token with Xbox Live and XSTS, checks the returned user hashes
and available XUIDs agree, and requests a Minecraft Services access token.
It then requires a successful Java Edition entitlement response and a valid
Minecraft profile. A profile sign-in, a previously cached claim, an unavailable
service, a canceled request or a rejected application cannot enable online play.
The current preview retains a Minecraft-compatible runtime and server protocol;
the independent UGN Microsoft profile does not replace their ownership checks.

Microsoft's Minecraft Services application approval is separate from the Entra
Android callback registration. A service refusal is shown without treating it
as valid authentication or falling back to another application's credentials.
An administrator must obtain any required approval for UGN's own client ID.
That external approval and successful real-account/server connection are not
established by a passing build or mocked protocol tests.

Only the verified game-service session is saved in the app's no-backup private
directory, encrypted with AES-256-GCM using a non-exportable Android Keystore
key. Restore and launch recheck ownership and the same profile online; expired
sessions use MSAL's normal silent refresh or require interactive consent again.
HTTPS endpoints are fixed, redirects disabled, responses bounded and errors
sanitized. Tokens never enter an Intent, launch URL, command line or log.

The native game receives the verified session through a bounded, memory-only
JNI handoff. A random ticket ID crosses the Activity boundary; its encrypted
payload is deleted before use and expires after 120 seconds. A dedicated,
non-exported launch Activity stages that one-use session before starting the
native runtime. An online launch without a valid handoff fails closed. Local
preview is a separate explicit mode with online access disabled.

Every sign-out action first invalidates outstanding game requests, records a
pending-logout marker, serializes deletion behind any in-progress vault write,
and purges the game cache, tickets and game encryption key. It then asks MSAL
to remove the account after any pending SDK operation. The marker is removed
only after confirmed SDK deletion; failures remain visible and retryable.
Account identity and generation checks prevent a late authentication result
from recreating credentials after sign-out.

Interactive consent, the exact Entra registration above and a real personal
Microsoft account test require the app administrator/player. Build and offline
tests must not mark those actions completed without that evidence.
During this work on 2026-12-15, the administrator confirmed that the Android
package/signature registration above was saved. That confirmation is separate
from an observed interactive personal-account sign-in test.

## Surface Duo compile-time stub

The pinned MSAL common 25.1.1 dependency references Microsoft's `display-mask`
0.3.0 SDK stub only in `DualScreenActivity`. Its hinge lookup is gated by the
Surface Duo-specific `com.microsoft.device.display.displaymask` system feature,
and the lookup also catches unsupported runtime failures. The ordinary Android
browser sign-in path does not need that stub bundled in the APK.

The project excludes this stub from the APK runtime dependency set. The current
app compiles without bundling or adding a compile-only copy. Its POM and JAR provide
no license text; UGN does not assign it an invented license or redistribute it.
The actual remaining runtime Maven artifacts and selected Android Cargo closure
have their license/NOTICE texts in `assets/third-party-notices`, with a path-free
coordinate/checksum/source manifest generated by `tools/android/collect_notices.py`.
Surface Duo-specific behavior is not claimed as tested. The MSAL initialization
and browser activity must still be checked on the target ordinary Android device.

Evidence: the [pinned SDK implementation](https://github.com/AzureAD/microsoft-authentication-library-common-for-android/blob/v25.1.1/common/src/main/java/com/microsoft/identity/common/internal/ui/DualScreenActivity.java)
and the [upstream compile-only discussion](https://github.com/AzureAD/microsoft-authentication-library-common-for-android/issues/2899).

References: [MSAL Android configuration](https://learn.microsoft.com/en-us/entra/msal/android/msal-configuration),
[Android redirect encoding](https://learn.microsoft.com/en-us/entra/msal/android/frequently-asked-questions),
[supported MSAL release](https://github.com/AzureAD/microsoft-authentication-library-for-android/releases/tag/v8.7.1),
[SDK cache encryption implementation](https://github.com/AzureAD/microsoft-authentication-library-common-for-android/blob/v25.1.1/common/src/main/java/com/microsoft/identity/common/crypto/AndroidAuthSdkStorageEncryptionManager.java),
[Xbox User Token and XSTS exchange](https://docs.xbox.com/services/xbox-services/fundamentals/s2s-auth-calls/service-authentication/live-website-authentication).
The Xbox exchange reference's confidential website example does not change this
Android client's public PKCE flow: the APK has no client secret.
