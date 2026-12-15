package com.ugnstudios.worlds;

import android.app.Activity;
import android.content.Context;
import android.os.Handler;
import android.os.Looper;

import com.microsoft.identity.client.AcquireTokenSilentParameters;
import com.microsoft.identity.client.AuthenticationCallback;
import com.microsoft.identity.client.IAccount;
import com.microsoft.identity.client.IAuthenticationResult;
import com.microsoft.identity.client.ISingleAccountPublicClientApplication;
import com.microsoft.identity.client.PublicClientApplication;
import com.microsoft.identity.client.SignInParameters;
import com.microsoft.identity.client.SilentAuthenticationCallback;
import com.microsoft.identity.client.exception.MsalException;
import com.microsoft.identity.client.exception.MsalClientException;
import com.microsoft.identity.client.exception.MsalServiceException;
import com.microsoft.identity.client.exception.MsalUiRequiredException;

import java.security.KeyStore;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/** UGN profile identity only. Game ownership and game-service sessions are separate. */
public final class AndroidIdentity {
    // MSAL adds openid/profile/offline_access itself. Only the OIDC email claim is
    // additionally requested; this app requests no Graph, Xbox or game permissions.
    private static final List<String> SCOPES = Collections.singletonList("email");
    private static final List<String> GAMING_SCOPES = Collections.singletonList("XboxLive.signin");

    private final Context context;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Runnable changed;
    private final Object accountLock = new Object();
    private final List<Runnable[]> logoutWaiters = new ArrayList<>();
    private ISingleAccountPublicClientApplication application;
    private IAccount cachedAccount;
    private String displayName;
    private int status = R.string.identity_starting;
    private boolean busy = true;
    private volatile boolean closed;
    private boolean logoutRequested;
    private boolean signingOut;
    private long generation;

    public AndroidIdentity(Context context, Runnable onChanged) {
        this.context = context.getApplicationContext();
        changed = onChanged;
        initialize();
    }

    public String displayNameOrNull() { return displayName; }
    public boolean hasCachedAccount() { synchronized (accountLock) { return cachedAccount != null; } }
    public boolean isBusy() { return busy; }

    public String statusText() {
        return status == R.string.identity_signed_in && displayName != null
                ? context.getString(R.string.identity_signed_in, displayName)
                : context.getString(status);
    }

    public void close() {
        synchronized (accountLock) {
            closed = true;
            // Keep the SDK operation generation until its callback settles. A vault
            // purge may request sign-out just after this Activity closes.
        }
    }

    Object accountStateLock() { return accountLock; }

    String currentAccountId() {
        synchronized (accountLock) {
            return closed || logoutRequested || cachedAccount == null ? null : cachedAccount.getId();
        }
    }

    private boolean logoutPending() { synchronized (accountLock) { return logoutRequested; } }

    private IAccount account() { synchronized (accountLock) { return cachedAccount; } }

    private void initializationFailed(int failure) {
        busy = false;
        if (logoutPending()) completeSignOut(false);
        else { status = failure; notifyChanged(); }
    }

    private void initialize() {
        // The SDK's default encrypted cache uses Android Keystore. No predefined
        // encryption key or custom/plaintext token persistence is supplied here.
        try {
            KeyStore store = KeyStore.getInstance("AndroidKeyStore");
            store.load(null);
        } catch (Exception ignored) {
            initializationFailed(R.string.identity_secure_storage_error);
            return;
        }
        try {
            PublicClientApplication.createSingleAccountPublicClientApplication(context,
                    R.raw.auth_config,
                    new PublicClientApplication.ISingleAccountApplicationCreatedListener() {
                        @Override public void onCreated(ISingleAccountPublicClientApplication app) {
                            main.post(() -> {
                                application = app;
                                busy = false;
                                if (logoutPending()) drainSignOut();
                                else if (!closed) resume();
                            });
                        }
                        @Override public void onError(MsalException exception) {
                            main.post(() -> initializationFailed(errorStatus(exception)));
                        }
                    });
        } catch (RuntimeException ignored) {
            initializationFailed(R.string.identity_configuration_error);
        }
    }

    /** Refresh after Activity resume; all cache/network work stays inside MSAL. */
    public void resume() {
        if (logoutPending()) { if (!busy) drainSignOut(); return; }
        if (closed || application == null || busy) return;
        busy = true;
        status = R.string.identity_checking;
        long request = ++generation;
        notifyChanged();
        try {
            application.getCurrentAccountAsync(
                    new ISingleAccountPublicClientApplication.CurrentAccountCallback() {
                        @Override public void onAccountLoaded(IAccount account) {
                            main.post(() -> {
                                if (!current(request)) return;
                                synchronized (accountLock) { cachedAccount = account; }
                                if (closed || logoutPending()) { finish(R.string.identity_signing_out); return; }
                                if (account == null) {
                                    displayName = null;
                                    finish(R.string.identity_signed_out);
                                } else {
                                    refresh(account, request);
                                }
                            });
                        }
                        @Override public void onAccountChanged(IAccount prior, IAccount current) {
                            main.post(() -> {
                                if (current(request)) {
                                    synchronized (accountLock) { cachedAccount = current; }
                                    displayName = null;
                                }
                            });
                        }
                        @Override public void onError(MsalException exception) {
                            main.post(() -> { if (current(request)) fail(exception); });
                        }
                    });
        } catch (RuntimeException ignored) {
            finish(R.string.identity_configuration_error);
        }
    }

    private void refresh(IAccount account, long request) {
        try {
            AcquireTokenSilentParameters parameters = new AcquireTokenSilentParameters.Builder()
                    .withScopes(SCOPES)
                    .forAccount(account)
                    .fromAuthority(account.getAuthority())
                    .withCallback(new SilentAuthenticationCallback() {
                        @Override public void onSuccess(IAuthenticationResult result) {
                            main.post(() -> { if (current(request)) publish(result); });
                        }
                        @Override public void onError(MsalException exception) {
                            main.post(() -> { if (current(request)) fail(exception); });
                        }
                    }).build();
            application.acquireTokenSilentAsync(parameters);
        } catch (RuntimeException ignored) {
            displayName = null;
            finish(R.string.identity_configuration_error);
        }
    }

    public void signIn(Activity activity) {
        if (closed || busy || logoutPending()) return;
        if (application == null) {
            busy = true;
            status = R.string.identity_starting;
            notifyChanged();
            initialize();
            return;
        }
        busy = true;
        status = R.string.identity_opening_browser;
        long request = ++generation;
        notifyChanged();
        AuthenticationCallback callback = new AuthenticationCallback() {
            @Override public void onSuccess(IAuthenticationResult result) {
                main.post(() -> { if (current(request)) publish(result); });
            }
            @Override public void onError(MsalException exception) {
                main.post(() -> { if (current(request)) fail(exception); });
            }
            @Override public void onCancel() {
                main.post(() -> { if (current(request)) finish(R.string.identity_cancelled); });
            }
        };
        try {
            SignInParameters parameters = SignInParameters.builder()
                    .withActivity(activity).withScopes(SCOPES).withCallback(callback).build();
            if (account() == null) application.signIn(parameters);
            else application.signInAgain(parameters);
        } catch (RuntimeException ignored) {
            finish(R.string.identity_configuration_error);
        }
    }

    public void signOut() {
        requestSignOut(null, null);
    }

    /** The game coordinator purges its own vault/tickets before requesting SDK deletion. */
    void requestSignOut(Runnable success, Runnable failure) {
        synchronized (accountLock) {
            logoutRequested = true;
            logoutWaiters.add(new Runnable[] {success, failure});
        }
        main.post(this::drainSignOut);
    }

    private void drainSignOut() {
        if (!logoutPending() || busy || signingOut) return;
        if (application == null) {
            busy = true;
            initialize();
            return;
        }
        signingOut = true;
        busy = true;
        long request = ++generation;
        status = R.string.identity_signing_out;
        displayName = null;
        notifyChanged();
        try {
            application.signOut(new ISingleAccountPublicClientApplication.SignOutCallback() {
                @Override public void onSignOut() {
                    main.post(() -> {
                        if (request == generation) completeSignOut(true);
                    });
                }
                @Override public void onError(MsalException exception) {
                    main.post(() -> {
                        if (request == generation) completeSignOut(false);
                    });
                }
            });
        } catch (RuntimeException ignored) {
            completeSignOut(false);
        }
    }

    private void completeSignOut(boolean success) {
        List<Runnable[]> waiters;
        synchronized (accountLock) {
            if (success) { cachedAccount = null; logoutRequested = false; }
            // A failure keeps the account hidden and retryable; it must not report cleared.
            waiters = new ArrayList<>(logoutWaiters);
            logoutWaiters.clear();
        }
        signingOut = false;
        busy = false;
        displayName = null;
        status = success ? R.string.identity_signed_out : R.string.identity_sign_out_error;
        for (Runnable[] waiter : waiters) {
            Runnable callback = waiter[success ? 0 : 1];
            if (callback != null) {
                try { callback.run(); }
                catch (RuntimeException ignored) { status = R.string.identity_sign_out_error; }
            }
        }
        notifyChanged();
    }

    /** Extra gaming consent is requested only by the separate online-play action. */
    void acquireGamingToken(Activity activity, AuthenticationCallback callback) {
        main.post(() -> {
            if (closed || busy || logoutPending() || application == null) {
                callback.onError(new MsalClientException("account_not_ready", "The account is not ready for this operation."));
                return;
            }
            busy = true;
            status = R.string.identity_opening_browser;
            long request = ++generation;
            notifyChanged();
            AuthenticationCallback guarded = new AuthenticationCallback() {
                @Override public void onSuccess(IAuthenticationResult result) {
                    main.post(() -> {
                        if (!current(request)) return;
                        if (closed || logoutPending()) { finish(R.string.identity_signing_out); callback.onCancel(); return; }
                        publish(result);
                        if (account() == null) callback.onError(new MsalClientException("invalid_response", "The account response is invalid."));
                        else callback.onSuccess(result);
                    });
                }
                @Override public void onError(MsalException exception) {
                    main.post(() -> { if (current(request)) { fail(exception); callback.onError(exception); } });
                }
                @Override public void onCancel() {
                    main.post(() -> { if (current(request)) { finish(R.string.identity_cancelled); callback.onCancel(); } });
                }
            };
            try {
                SignInParameters parameters = SignInParameters.builder().withActivity(activity)
                        .withScopes(GAMING_SCOPES).withCallback(guarded).build();
                if (account() == null) application.signIn(parameters);
                else application.signInAgain(parameters);
            } catch (RuntimeException ignored) {
                finish(R.string.identity_configuration_error);
                callback.onError(new MsalClientException("configuration_error", "The account operation could not start."));
            }
        });
    }

    void acquireGamingTokenSilent(SilentAuthenticationCallback callback) {
        main.post(() -> {
            IAccount selected = account();
            if (closed || busy || logoutPending() || application == null || selected == null) {
                callback.onError(new MsalUiRequiredException("no_account", "Sign in to continue."));
                return;
            }
            busy = true;
            status = R.string.identity_checking;
            long request = ++generation;
            notifyChanged();
            try {
                application.acquireTokenSilentAsync(new AcquireTokenSilentParameters.Builder()
                        .forAccount(selected).fromAuthority(selected.getAuthority()).withScopes(GAMING_SCOPES)
                        .withCallback(new SilentAuthenticationCallback() {
                            @Override public void onSuccess(IAuthenticationResult result) {
                                main.post(() -> {
                                    if (!current(request)) return;
                                    if (closed || logoutPending()) {
                                        finish(R.string.identity_signing_out);
                                        callback.onError(new MsalUiRequiredException("logout_pending", "Sign-out is pending."));
                                        return;
                                    }
                                    publish(result);
                                    if (account() == null) callback.onError(new MsalClientException("invalid_response", "The account response is invalid."));
                                    else callback.onSuccess(result);
                                });
                            }
                            @Override public void onError(MsalException exception) {
                                main.post(() -> { if (current(request)) { fail(exception); callback.onError(exception); } });
                            }
                        }).build());
            } catch (RuntimeException ignored) {
                finish(R.string.identity_configuration_error);
                callback.onError(new MsalClientException("configuration_error", "The account operation could not start."));
            }
        });
    }

    private void publish(IAuthenticationResult result) {
        // Profile UI reads claims only. Gaming consent uses a separate service adapter;
        // neither profile nor Microsoft OAuth tokens are handed to the native game.
        IAccount selected = result == null ? null : result.getAccount();
        synchronized (accountLock) { cachedAccount = selected; }
        if (closed || logoutPending()) { finish(R.string.identity_signing_out); return; }
        if (selected == null) {
            displayName = null;
            finish(R.string.identity_invalid_response);
            return;
        }
        Map<String, ?> claims = selected.getClaims();
        Object name = claims == null ? null : claims.get("name");
        String candidate = name instanceof String ? (String) name : selected.getUsername();
        displayName = cleanName(candidate);
        if (displayName == null) displayName = context.getString(R.string.identity_account);
        finish(R.string.identity_signed_in);
    }

    private static String cleanName(String value) {
        if (value == null) return null;
        StringBuilder clean = new StringBuilder();
        value.codePoints().filter(code -> !Character.isISOControl(code)).limit(160)
                .forEach(clean::appendCodePoint);
        String result = clean.toString().trim();
        return result.isEmpty() ? null : result;
    }

    private void fail(MsalException exception) {
        displayName = null;
        finish(errorStatus(exception));
    }

    private static int errorStatus(MsalException exception) {
        if (exception == null) return R.string.identity_sign_in_error;
        if (exception instanceof MsalUiRequiredException) return R.string.identity_session_expired;
        String code = exception.getErrorCode();
        code = code == null ? "" : code.toLowerCase(Locale.ROOT);
        if (code.contains("keystore") || code.contains("encrypt") || code.contains("decrypt"))
            return R.string.identity_secure_storage_error;
        if (code.contains("network") || code.contains("timeout")
                || code.equals("io_error") || code.equals("unknown_host"))
            return R.string.identity_network_error;
        if (code.contains("browser")) return R.string.identity_browser_error;
        if (exception instanceof MsalServiceException
                && (((MsalServiceException) exception).getHttpStatusCode() >= 500
                    || ((MsalServiceException) exception).getHttpStatusCode() == 429))
            return R.string.identity_service_error;
        if (code.equals("invalid_client") || code.contains("redirect")
                || code.equals("invalid_parameter") || code.contains("configuration"))
            return R.string.identity_configuration_error;
        return R.string.identity_sign_in_error;
    }

    // Closed Activities still settle SDK work so later queued logout cannot get stuck.
    private boolean current(long request) { return request == generation; }

    private void finish(int nextStatus) {
        busy = false;
        if (logoutPending()) { drainSignOut(); return; }
        status = nextStatus;
        notifyChanged();
    }

    private void notifyChanged() { if (!closed) changed.run(); }
}
