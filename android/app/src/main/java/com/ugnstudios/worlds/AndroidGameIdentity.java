package com.ugnstudios.worlds;

import android.app.Activity;
import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.AtomicFile;
import com.microsoft.identity.client.AuthenticationCallback;
import com.microsoft.identity.client.IAuthenticationResult;
import com.microsoft.identity.client.SilentAuthenticationCallback;
import com.microsoft.identity.client.exception.MsalException;
import com.microsoft.identity.client.exception.MsalServiceException;
import com.microsoft.identity.client.exception.MsalUiRequiredException;
import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.KeyStore;
import java.util.Arrays;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.atomic.AtomicLong;
import java.util.function.BooleanSupplier;
import java.util.function.IntConsumer;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;
import javax.net.ssl.HttpsURLConnection;

/** Separate, explicit compatible-game sign-in. UGN profile login never grants game access. */
public final class AndroidGameIdentity {
    private static final Object VAULT = new Object();
    private static final AtomicLong EPOCH = new AtomicLong();
    private static final String KEY = "ugn.worlds.game-session.v1";
    private static final byte[] MAGIC = {'U', 'G', 'N', 'G', 'A', 'M', 'E', 1};
    private static final byte[] AAD = "com.ugnstudios.worlds/game-session/v1".getBytes(StandardCharsets.UTF_8);
    private static final int SECRET_LIMIT = 24 * 1024;
    private final Context context;
    private final AndroidIdentity identity;
    private final Runnable changed;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService worker = Executors.newSingleThreadExecutor(action -> {
        Thread thread = new Thread(action, "ugn-game-account"); thread.setDaemon(true); return thread;
    });
    private volatile long generation;
    private volatile boolean closed;
    private volatile HttpsURLConnection connection;
    private Future<?> task;
    private boolean busy;
    private boolean pendingRefresh;
    private boolean logoutPending;
    private long seenEpoch = EPOCH.get();
    private long lastCheck;
    private Meta ready;
    private String cachedOwner;
    private int status = R.string.game_signed_out;

    public AndroidGameIdentity(Context context, AndroidIdentity identity, Runnable changed) {
        this.context = context.getApplicationContext(); this.identity = identity; this.changed = changed;
    }
    public boolean isBusy() { syncEpoch(); return busy; }
    public boolean hasCachedSession() {
        syncEpoch();
        // Keep the clear/retry action available after a partial cleanup failure.
        return cachedOwner != null || logoutPending || marker(context).exists();
    }
    public String profileNameOrNull() { return canPlay() ? ready.name : null; }
    public boolean canPlay() {
        syncEpoch();
        return !busy && ready != null && ready.epoch == EPOCH.get() && ready.expires > now() + 60
                && ready.owner.equals(identity.currentAccountId());
    }
    public String statusText() {
        syncEpoch();
        return canPlay() ? context.getString(R.string.game_ready, ready.name) : context.getString(status);
    }

    public void onIdentityChanged() {
        if (closed) return;
        syncEpoch();
        if (logoutPending) return;
        if (ready != null && !ready.owner.equals(identity.currentAccountId())) { ready = null; lastCheck = 0; }
        if (pendingRefresh && !identity.isBusy()) { pendingRefresh = false; lastCheck = 0; resume(); }
    }

    public void resume() {
        syncEpoch();
        if (closed || busy || now() - lastCheck < 30) return;
        if (marker(context).exists()) { signOut(); return; }
        lastCheck = now();
        Stamp request = begin(R.string.game_checking);
        task = worker.submit(() -> {
            try {
                Credential saved;
                synchronized (VAULT) { saved = load(context); }
                main.post(() -> {
                    if (!active(request)) return;
                    if (saved == null) { cachedOwner = null; finish(request, null, R.string.game_signed_out); return; }
                    cachedOwner = saved.owner;
                    if (identity.isBusy()) { pendingRefresh = true; finish(request, null, R.string.game_checking); return; }
                    if (!saved.owner.equals(identity.currentAccountId())) {
                        finish(request, null, R.string.game_sign_in_again); return;
                    }
                    if (!saved.usableAt(now())) silent(request);
                    else verifySaved(request, saved);
                });
            } catch (Exception ignored) { failure(request, Problem.STORAGE); }
        });
    }

    public void signIn(Activity activity) {
        if (closed || busy || identity.isBusy() || marker(context).exists()) return;
        Stamp request = begin(R.string.game_browser);
        identity.acquireGamingToken(activity, new AuthenticationCallback() {
            @Override public void onSuccess(IAuthenticationResult result) { exchange(request, result); }
            @Override public void onError(MsalException error) { failure(request, sdkProblem(error)); }
            @Override public void onCancel() { failure(request, Problem.CANCELLED); }
        });
    }

    private void silent(Stamp request) {
        identity.acquireGamingTokenSilent(new SilentAuthenticationCallback() {
            @Override public void onSuccess(IAuthenticationResult result) { exchange(request, result); }
            @Override public void onError(MsalException error) { failure(request, sdkProblem(error)); }
        });
    }

    private void exchange(Stamp request, IAuthenticationResult result) {
        if (!active(request)) return;
        if (result == null || result.getAccount() == null) { failure(request, Problem.INVALID); return; }
        String owner = result.getAccount().getId();
        // The Microsoft token is used only for this HTTPS exchange, never for game launch.
        String microsoftAccess = result.getAccessToken();
        task = worker.submit(() -> {
            try {
                Credential session = login(microsoftAccess, owner, this::request,
                        () -> active(request), now(), phase -> phase(request, phase));
                commit(request, session);
                main.post(() -> finish(request, session.meta(request.epoch), R.string.game_ready));
            } catch (Failure error) { failure(request, error.problem); }
            catch (org.json.JSONException ignored) { failure(request, Problem.INVALID); }
            catch (Exception ignored) { failure(request, Problem.NETWORK); }
        });
    }

    public interface LaunchCallback { void onReady(String ticket); void onFailure(); }
    public void prepareLaunchTicket(String server, LaunchCallback callback) {
        if (!canPlay()) { callback.onFailure(); return; }
        Stamp request = begin(R.string.game_checking);
        task = worker.submit(() -> {
            try {
                Credential saved;
                synchronized (VAULT) { saved = load(context); }
                if (saved == null || !saved.usableAt(now())) throw new Failure(Problem.EXPIRED);
                verifySavedWorker(request, saved);
                String ticket;
                synchronized (identity.accountStateLock()) {
                    synchronized (VAULT) {
                        guard(request, saved.owner);
                        ticket = makeTicket(context, saved, server);
                    }
                }
                main.post(() -> {
                    if (!active(request)) return;
                    finish(request, saved.meta(request.epoch), R.string.game_ready);
                    callback.onReady(ticket);
                });
            } catch (Failure error) {
                failure(request, error.problem);
                main.post(() -> { if (active(request)) callback.onFailure(); });
            } catch (Exception ignored) {
                failure(request, Problem.STORAGE);
                main.post(() -> { if (active(request)) callback.onFailure(); });
            }
        });
    }

    private void verifySaved(Stamp request, Credential saved) {
        task = worker.submit(() -> {
            try {
                verifySavedWorker(request, saved);
                main.post(() -> finish(request, saved.meta(request.epoch), R.string.game_ready));
            } catch (Failure error) { failure(request, error.problem); }
            catch (org.json.JSONException ignored) { failure(request, Problem.INVALID); }
            catch (Exception ignored) { failure(request, Problem.NETWORK); }
        });
    }

    private void verifySavedWorker(Stamp request, Credential session) throws Exception {
        verifyCredential(session, this::request, () -> active(request), now());
        guard(request, session.owner);
    }

    private void commit(Stamp request, Credential session) throws Exception {
        synchronized (identity.accountStateLock()) {
            synchronized (VAULT) {
                guard(request, session.owner);
                encryptedWrite(context, cache(context), session.json().toString().getBytes(StandardCharsets.UTF_8));
            }
        }
    }

    private void guard(Stamp request, String owner) throws Failure {
        if (!active(request) || marker(context).exists()) throw new Failure(Problem.CANCELLED);
        if (!owner.equals(identity.currentAccountId())) throw new Failure(Problem.EXPIRED);
    }

    /** Invalidate first, then serialize purge behind any credential write before SDK removal. */
    public void signOut() {
        if (closed || logoutPending) return;
        long epoch = EPOCH.incrementAndGet();
        seenEpoch = epoch; generation++; ready = null; pendingRefresh = false;
        busy = true; logoutPending = true; status = R.string.game_signing_out;
        if (task != null) task.cancel(true);
        disconnect();
        try {
            synchronized (VAULT) { writeMarker(context); }
        } catch (Exception ignored) {
            busy = false; logoutPending = false; status = R.string.game_sign_out_error; notifyChanged(); return;
        }
        notifyChanged();
        worker.submit(() -> {
            try {
                synchronized (VAULT) { purge(context); }
                main.post(() -> identity.requestSignOut(() -> {
                    worker.submit(() -> {
                        try {
                            synchronized (VAULT) { deleteAtomic(marker(context)); }
                            main.post(() -> {
                                cachedOwner = null; logoutPending = false; busy = false;
                                status = R.string.game_signed_out; notifyChanged();
                                if (closed) worker.shutdown();
                            });
                        } catch (Exception ignored) { logoutFailed(); }
                    });
                }, this::logoutFailed));
            } catch (Exception ignored) { logoutFailed(); }
        });
    }

    private void logoutFailed() {
        main.post(() -> { logoutPending = false; busy = false; ready = null;
            status = R.string.game_sign_out_error; notifyChanged();
            if (closed) worker.shutdown(); });
    }

    public void close() {
        closed = true; generation++; ready = null;
        if (task != null) task.cancel(true);
        disconnect();
        // A persisted logout intent must finish purging even if its Activity closes.
        if (!logoutPending) worker.shutdownNow();
    }

    private void syncEpoch() {
        long latest = EPOCH.get();
        if (seenEpoch != latest) {
            seenEpoch = latest; generation++; ready = null; busy = false;
            pendingRefresh = false; status = R.string.game_signed_out;
        }
    }
    private Stamp begin(int phase) {
        syncEpoch(); busy = true; ready = null; status = phase;
        Stamp stamp = new Stamp(++generation, seenEpoch); notifyChanged(); return stamp;
    }
    private boolean active(Stamp stamp) {
        return !closed && generation == stamp.generation && EPOCH.get() == stamp.epoch
                && !Thread.currentThread().isInterrupted();
    }
    private void finish(Stamp stamp, Meta result, int next) {
        if (!active(stamp)) return;
        ready = result; cachedOwner = result == null ? cachedOwner : result.owner;
        busy = false; status = next; notifyChanged();
    }
    private void phase(Stamp stamp, int phase) {
        main.post(() -> { if (active(stamp)) { status = phase; notifyChanged(); } });
    }
    private void failure(Stamp stamp, Problem problem) {
        main.post(() -> finish(stamp, null, problem.message));
    }
    private void notifyChanged() { if (!closed) changed.run(); }
    private void disconnect() {
        HttpsURLConnection current = connection;
        if (current != null) { Thread t = new Thread(current::disconnect, "ugn-game-cancel"); t.setDaemon(true); t.start(); }
    }
    private static long now() { return System.currentTimeMillis() / 1000; }
    private static final class Stamp { final long generation, epoch;
        Stamp(long generation, long epoch) { this.generation = generation; this.epoch = epoch; } }
    private static final class Meta { final String owner, name; final long expires, epoch;
        Meta(String owner, String name, long expires, long epoch) { this.owner = owner; this.name = name; this.expires = expires; this.epoch = epoch; } }

    enum Problem {
        NETWORK(R.string.game_network_error), CANCELLED(R.string.game_cancelled),
        APPROVAL(R.string.game_approval_required), OWNER(R.string.game_ownership_required),
        PROFILE(R.string.game_profile_required), EXPIRED(R.string.game_sign_in_again),
        XBOX_PROFILE(R.string.game_xbox_profile), XBOX_REGION(R.string.game_xbox_region),
        XBOX_ADULT(R.string.game_xbox_adult), XBOX_CHILD(R.string.game_xbox_child),
        INVALID(R.string.game_invalid_response), STORAGE(R.string.game_storage_error),
        CONFIGURATION(R.string.game_configuration_error), BROWSER(R.string.game_browser_error);
        final int message; Problem(int message) { this.message = message; }
    }
    static final class Failure extends Exception { final Problem problem;
        Failure(Problem problem) { this.problem = problem; } }
    static Problem sdkProblem(MsalException error) {
        if (error instanceof MsalUiRequiredException) return Problem.EXPIRED;
        String code = error == null || error.getErrorCode() == null ? "" : error.getErrorCode().toLowerCase(java.util.Locale.ROOT);
        if (code.contains("keystore") || code.contains("encrypt") || code.contains("decrypt")) return Problem.STORAGE;
        if (code.contains("network") || code.contains("timeout") || code.equals("io_error") || code.equals("unknown_host")) return Problem.NETWORK;
        if (error instanceof MsalServiceException && (((MsalServiceException) error).getHttpStatusCode() >= 500
                || ((MsalServiceException) error).getHttpStatusCode() == 429)) return Problem.NETWORK;
        if (code.contains("browser")) return Problem.BROWSER;
        if (code.equals("invalid_client") || code.equals("invalid_scope") || code.contains("configuration") || code.contains("redirect"))
            return Problem.CONFIGURATION;
        return Problem.EXPIRED;
    }
    interface Http { Response call(String endpoint, JSONObject body, String bearer) throws Exception; }
    static final class Response { final int status; final JSONObject data;
        Response(int status, JSONObject data) { this.status = status; this.data = data; } }
    static final String XBL = "https://user.auth.xboxlive.com/user/authenticate";
    static final String XSTS = "https://xsts.auth.xboxlive.com/xsts/authorize";
    static final String MC = "https://api.minecraftservices.com";

    static Credential login(String microsoftToken, String owner, Http http, BooleanSupplier active,
                            long now, IntConsumer progress) throws Exception {
        validToken(microsoftToken); validOwner(owner); current(active);
        progress.accept(R.string.game_xbox);
        JSONObject properties = new JSONObject().put("AuthMethod", "RPS").put("SiteName", "user.auth.xboxlive.com").put("RpsTicket", "d=" + microsoftToken);
        Response xbl = http.call(XBL, new JSONObject().put("Properties", properties).put("RelyingParty", "http://auth.xboxlive.com").put("TokenType", "JWT"), null);
        success(xbl, false); current(active);
        String xbox = xbl.data.getString("Token"); validToken(xbox);
        String xboxHash = userClaim(xbl.data, "uhs");
        String xboxId = optionalXuid(xbl.data);
        Response xsts = http.call(XSTS, new JSONObject().put("Properties", new JSONObject().put("SandboxId", "RETAIL").put("UserTokens", new JSONArray().put(xbox))).put("RelyingParty", "rp://api.minecraftservices.com/").put("TokenType", "JWT"), null);
        if (xsts.data.has("XErr")) {
            long code = xsts.data.optLong("XErr");
            throw new Failure(code == 2148916233L ? Problem.XBOX_PROFILE : code == 2148916235L ? Problem.XBOX_REGION
                    : code == 2148916238L ? Problem.XBOX_CHILD : code == 2148916236L || code == 2148916237L ? Problem.XBOX_ADULT : Problem.EXPIRED);
        }
        success(xsts, false); current(active);
        String token = xsts.data.getString("Token"); validToken(token);
        String hash = userClaim(xsts.data, "uhs");
        if (!hash.equals(xboxHash)) throw new Failure(Problem.INVALID);
        String xuid = optionalXuid(xsts.data);
        if (xboxId != null && xuid != null && !xboxId.equals(xuid)) throw new Failure(Problem.INVALID);
        progress.accept(R.string.game_minecraft);
        Response minecraft = http.call(MC + "/authentication/login_with_xbox", new JSONObject().put("identityToken", "XBL3.0 x=" + hash + ";" + token), null);
        success(minecraft, true); current(active);
        String access = minecraft.data.getString("access_token"); validToken(access);
        if (minecraft.data.has("token_type") && !minecraft.data.getString("token_type").equalsIgnoreCase("Bearer"))
            throw new Failure(Problem.INVALID);
        long duration = minecraft.data.getLong("expires_in");
        if (duration <= 60 || duration > 7 * 86400) throw new Failure(Problem.INVALID);
        progress.accept(R.string.game_ownership);
        Profile profile = checkOwnership(access, null, http, active);
        return new Credential(owner, profile.name, profile.uuid, access, xuid, now + duration);
    }

    static void verifyCredential(Credential session, Http http, BooleanSupplier active, long now) throws Exception {
        current(active);
        if (!session.usableAt(now)) throw new Failure(Problem.EXPIRED);
        checkOwnership(session.token, session.uuid, http, active);
    }

    static Profile checkOwnership(String access, String expectedUuid, Http http, BooleanSupplier active) throws Exception {
        current(active); validToken(access);
        Response entitlements = http.call(MC + "/entitlements/mcstore", null, access);
        success(entitlements, true); current(active);
        JSONArray items = entitlements.data.getJSONArray("items");
        if (items.length() > 1024) throw new Failure(Problem.INVALID);
        boolean owns = false;
        for (int i = 0; i < items.length(); i++) {
            String name = items.getJSONObject(i).optString("name");
            owns |= name.equals("game_minecraft") || name.equals("product_minecraft");
        }
        if (!owns) throw new Failure(Problem.OWNER);
        Response result = http.call(MC + "/minecraft/profile", null, access);
        if (result.status == 404) throw new Failure(Problem.PROFILE);
        success(result, true); current(active);
        String uuid = result.data.getString("id"), name = result.data.getString("name");
        if (!uuid.matches("[0-9a-fA-F]{32}") || uuid.matches("0+") || !name.matches("[A-Za-z0-9_]{1,16}")) throw new Failure(Problem.INVALID);
        uuid = uuid.toLowerCase(java.util.Locale.ROOT);
        if (expectedUuid != null && !expectedUuid.equals(uuid)) throw new Failure(Problem.EXPIRED);
        return new Profile(name, uuid);
    }
    static final class Profile { final String name, uuid; Profile(String name, String uuid) { this.name = name; this.uuid = uuid; } }
    private static void success(Response response, boolean minecraft) throws Failure {
        if (minecraft && response.status == 403) throw new Failure(Problem.APPROVAL);
        if (response.status == 401) throw new Failure(Problem.EXPIRED);
        if (response.status != 200) throw new Failure(Problem.NETWORK);
    }
    private static String userClaim(JSONObject data, String field) throws Exception {
        JSONArray users = data.getJSONObject("DisplayClaims").getJSONArray("xui");
        if (users.length() != 1) throw new Failure(Problem.INVALID);
        String value = users.getJSONObject(0).getString(field);
        if (!value.matches("[0-9]{1,32}")) throw new Failure(Problem.INVALID);
        return value;
    }
    private static String optionalXuid(JSONObject data) throws Exception {
        JSONObject user = data.getJSONObject("DisplayClaims").getJSONArray("xui").getJSONObject(0);
        if (!user.has("xid")) return null;
        Object value = user.get("xid");
        if (!(value instanceof String) || !((String) value).matches("[0-9]{1,32}")) throw new Failure(Problem.INVALID);
        return (String) value;
    }
    private static void validToken(String token) throws Failure {
        if (token == null || token.length() < 8 || token.length() > 16384 || token.chars().anyMatch(Character::isISOControl)) throw new Failure(Problem.INVALID);
    }
    private static void validOwner(String owner) throws Failure {
        if (owner == null || owner.isEmpty() || owner.length() > 256 || owner.chars().anyMatch(Character::isISOControl)) throw new Failure(Problem.INVALID);
    }
    private static void current(BooleanSupplier active) throws Failure { if (!active.getAsBoolean()) throw new Failure(Problem.CANCELLED); }

    static final class Credential {
        final String owner, name, uuid, token, xuid; final long expires;
        Credential(String owner, String name, String uuid, String token, String xuid, long expires) {
            this.owner = owner; this.name = name; this.uuid = uuid; this.token = token; this.xuid = xuid; this.expires = expires;
        }
        Meta meta(long epoch) { return new Meta(owner, name, expires, epoch); }
        boolean usableAt(long now) { return expires > now + 60 && expires <= now + 7 * 86400; }
        JSONObject json() throws Exception { return session().put("schema", 1).put("owner", owner).put("expires_at", expires); }
        JSONObject session() throws Exception {
            JSONObject data = new JSONObject().put("name", name).put("uuid", uuid).put("access_token", token).put("user_type", "msa");
            if (xuid != null) data.put("xuid", xuid); return data;
        }
        static Credential parse(JSONObject data) throws Exception {
            if (data.getInt("schema") != 1 || !data.getString("user_type").equals("msa")) throw new Failure(Problem.INVALID);
            String owner = data.getString("owner"), token = data.getString("access_token");
            validOwner(owner); validToken(token);
            String uuid = data.getString("uuid"), name = data.getString("name"), xuid = data.optString("xuid", null);
            if (!uuid.matches("[0-9a-f]{32}") || uuid.matches("0+") || !name.matches("[A-Za-z0-9_]{1,16}")
                    || (xuid != null && !xuid.matches("[0-9]{1,32}"))) throw new Failure(Problem.INVALID);
            return new Credential(owner, name, uuid, token, xuid, data.getLong("expires_at"));
        }
    }

    private Response request(String endpoint, JSONObject body, String bearer) throws Exception {
        if (!(endpoint.equals(XBL) || endpoint.equals(XSTS) || endpoint.equals(MC + "/authentication/login_with_xbox")
                || endpoint.equals(MC + "/entitlements/mcstore") || endpoint.equals(MC + "/minecraft/profile"))) throw new Failure(Problem.INVALID);
        HttpsURLConnection opened = (HttpsURLConnection) new URL(endpoint).openConnection(); connection = opened;
        try {
            opened.setConnectTimeout(10000); opened.setReadTimeout(20000); opened.setInstanceFollowRedirects(false); opened.setUseCaches(false);
            opened.setRequestProperty("Accept", "application/json"); opened.setRequestProperty("Cache-Control", "no-store");
            if (endpoint.equals(XBL) || endpoint.equals(XSTS)) opened.setRequestProperty("x-xbl-contract-version", "1");
            if (bearer != null) opened.setRequestProperty("Authorization", "Bearer " + bearer);
            if (body != null) {
                byte[] bytes = body.toString().getBytes(StandardCharsets.UTF_8);
                opened.setRequestMethod("POST"); opened.setDoOutput(true); opened.setFixedLengthStreamingMode(bytes.length);
                opened.setRequestProperty("Content-Type", "application/json");
                try (java.io.OutputStream output = opened.getOutputStream()) { output.write(bytes); }
                finally { Arrays.fill(bytes, (byte) 0); }
            }
            int code = opened.getResponseCode();
            InputStream stream = code >= 400 ? opened.getErrorStream() : opened.getInputStream();
            ByteArrayOutputStream output = new ByteArrayOutputStream();
            if (stream != null) try (InputStream input = stream) {
                byte[] bytes = new byte[8192]; int n;
                while ((n = input.read(bytes)) != -1) {
                    if (Thread.currentThread().isInterrupted()) throw new Failure(Problem.CANCELLED);
                    if (output.size() + n > 512 * 1024) throw new Failure(Problem.INVALID);
                    output.write(bytes, 0, n);
                }
            }
            JSONObject json;
            try { json = output.size() == 0 ? new JSONObject() : new JSONObject(output.toString(StandardCharsets.UTF_8.name())); }
            catch (Exception ignored) { if (code == 200) throw new Failure(Problem.INVALID); json = new JSONObject(); }
            return new Response(code, json);
        } finally { opened.disconnect(); if (connection == opened) connection = null; }
    }

    private static File directory(Context context) throws IOException {
        File root = new File(context.getNoBackupFilesDir(), "ugn-game-identity-v1");
        if (Files.isSymbolicLink(root.toPath()) || (!root.isDirectory() && !root.mkdirs())) throw new IOException("Game account storage unavailable");
        return root;
    }
    private static File cache(Context context) { return new File(context.getNoBackupFilesDir(), "ugn-game-identity-v1/verified-session.bin"); }
    private static File marker(Context context) { return new File(context.getNoBackupFilesDir(), "ugn-game-identity-v1/logout.pending"); }
    private static void writeMarker(Context context) throws Exception {
        directory(context); atomicWrite(marker(context), new byte[]{1});
    }
    private static Credential load(Context context) throws Exception {
        directory(context); if (!cache(context).isFile()) return null;
        byte[] plain = encryptedRead(context, cache(context));
        try { return Credential.parse(new JSONObject(new String(plain, StandardCharsets.UTF_8))); }
        finally { Arrays.fill(plain, (byte) 0); }
    }
    private static SecretKey key(boolean create) throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore"); store.load(null);
        if (store.containsAlias(KEY)) return (SecretKey) store.getKey(KEY, null);
        if (!create) throw new IOException("Game credentials need sign-in");
        KeyGenerator generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        generator.init(new KeyGenParameterSpec.Builder(KEY, KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setKeySize(256).setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
        return generator.generateKey();
    }
    private static void encryptedWrite(Context context, File file, byte[] plain) throws Exception {
        try {
            if (plain.length > SECRET_LIMIT) throw new IOException("Game credential bound exceeded");
            Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding"); cipher.init(Cipher.ENCRYPT_MODE, key(true)); cipher.updateAAD(AAD);
            byte[] iv = cipher.getIV(); if (iv.length != 12) throw new IOException("Secure storage unavailable");
            byte[] encrypted = cipher.doFinal(plain);
            ByteArrayOutputStream output = new ByteArrayOutputStream(); output.write(MAGIC); output.write(iv); output.write(encrypted);
            atomicWrite(file, output.toByteArray());
        } finally { Arrays.fill(plain, (byte) 0); }
    }
    private static byte[] encryptedRead(Context context, File file) throws Exception {
        if (!file.isFile() || Files.isSymbolicLink(file.toPath()) || file.length() < MAGIC.length + 28 || file.length() > SECRET_LIMIT + 64) throw new IOException("Invalid game credential cache");
        byte[] data = Files.readAllBytes(file.toPath());
        if (!Arrays.equals(MAGIC, Arrays.copyOf(data, MAGIC.length))) throw new IOException("Invalid game credential cache");
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.DECRYPT_MODE, key(false), new GCMParameterSpec(128, Arrays.copyOfRange(data, MAGIC.length, MAGIC.length + 12)));
        cipher.updateAAD(AAD); return cipher.doFinal(data, MAGIC.length + 12, data.length - MAGIC.length - 12);
    }
    private static void atomicWrite(File file, byte[] data) throws IOException {
        AtomicFile atomic = new AtomicFile(file); FileOutputStream output = null;
        try { output = atomic.startWrite(); output.write(data); atomic.finishWrite(output); }
        catch (IOException error) { if (output != null) atomic.failWrite(output); throw error; }
    }
    private static void purge(Context context) throws Exception {
        File root = directory(context); deleteAtomic(cache(context));
        File[] files = root.listFiles(); if (files == null) throw new IOException("Game credential cleanup unavailable");
        for (File file : files) if (file.getName().matches("launch-[0-9a-f]{32}\\.bin(?:\\.(?:bak|new))?")) Files.deleteIfExists(file.toPath());
        KeyStore store = KeyStore.getInstance("AndroidKeyStore"); store.load(null); if (store.containsAlias(KEY)) store.deleteEntry(KEY);
        if (store.containsAlias(KEY)) throw new IOException("Game credential cleanup unavailable");
    }
    private static void deleteAtomic(File file) throws IOException {
        new AtomicFile(file).delete();
        for (String suffix : new String[]{"", ".bak", ".new"}) {
            if (Files.exists(new File(file.getPath() + suffix).toPath(), java.nio.file.LinkOption.NOFOLLOW_LINKS))
                throw new IOException("Game credential cleanup unavailable");
        }
    }
    private static String makeTicket(Context context, Credential session, String server) throws Exception {
        if (server != null && !server.equals("play.universalgaming.us") && !server.equals("play.universalgaming.us:25565")) throw new Failure(Problem.INVALID);
        String id = UUID.randomUUID().toString().replace("-", "");
        long issuedAt = now();
        JSONObject ticket = session.session().put("created_at", issuedAt).put("expires_at", issuedAt + 120)
                .put("session_expires_at", session.expires);
        if (server != null) ticket.put("server", server);
        encryptedWrite(context, new File(directory(context), "launch-" + id + ".bin"), ticket.toString().getBytes(StandardCharsets.UTF_8));
        return id;
    }
    public static final class LaunchSession {
        public final byte[] sessionJson; public final String server;
        LaunchSession(byte[] sessionJson, String server) { this.sessionJson = sessionJson; this.server = server; }
        public void clear() { Arrays.fill(sessionJson, (byte) 0); }
    }
    public static LaunchSession consumeLaunchTicket(Context context, String id) throws IOException {
        try {
            if (id == null || !id.matches("[0-9a-f]{32}")) throw new IOException();
            synchronized (VAULT) {
                if (marker(context).exists()) throw new IOException();
                File file = new File(directory(context), "launch-" + id + ".bin");
                byte[] plain = encryptedRead(context, file);
                JSONObject ticket;
                try { deleteAtomic(file); ticket = new JSONObject(new String(plain, StandardCharsets.UTF_8)); }
                finally { Arrays.fill(plain, (byte) 0); }
                return parseLaunchTicket(ticket, now(), marker(context).exists());
            }
        } catch (Exception ignored) { throw new IOException("Online game sign-in expired. Return to the launcher and sign in again."); }
    }

    /** Pure parser shared by the actual private-file consumer and host denial tests. */
    static LaunchSession parseLaunchTicket(JSONObject ticket, long now, boolean logoutPending) throws Exception {
        if (logoutPending) throw new Failure(Problem.CANCELLED);
        long created = ticket.getLong("created_at"), expires = ticket.getLong("expires_at");
        if (created > now + 5 || created < now - 120 || expires != created + 120 || expires <= now
                || ticket.getLong("session_expires_at") <= now + 60) throw new Failure(Problem.EXPIRED);
        String server = ticket.optString("server", null);
        if (server != null && !server.equals("play.universalgaming.us") && !server.equals("play.universalgaming.us:25565"))
            throw new Failure(Problem.INVALID);
        String name = ticket.getString("name"), uuid = ticket.getString("uuid"), access = ticket.getString("access_token");
        validToken(access);
        if (!ticket.getString("user_type").equals("msa") || !name.matches("[A-Za-z0-9_]{1,16}")
                || !uuid.matches("[0-9a-f]{32}") || uuid.matches("0+")) throw new Failure(Problem.INVALID);
        JSONObject session = new JSONObject().put("name", name).put("uuid", uuid).put("access_token", access).put("user_type", "msa");
        if (ticket.has("xuid")) {
            Object xuid = ticket.get("xuid");
            if (!(xuid instanceof String) || !((String) xuid).matches("[0-9]{1,32}")) throw new Failure(Problem.INVALID);
            session.put("xuid", xuid);
        }
        byte[] encoded = session.toString().getBytes(StandardCharsets.UTF_8);
        if (encoded.length > SECRET_LIMIT) { Arrays.fill(encoded, (byte) 0); throw new Failure(Problem.INVALID); }
        return new LaunchSession(encoded, server);
    }
}
