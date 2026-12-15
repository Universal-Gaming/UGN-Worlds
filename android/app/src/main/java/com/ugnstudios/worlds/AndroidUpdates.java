package com.ugnstudios.worlds;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.time.LocalDate;
import java.time.format.DateTimeFormatter;
import java.util.HashMap;
import java.util.Iterator;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import javax.net.ssl.HttpsURLConnection;

/** Public release information only. Installation always remains the player's choice. */
public final class AndroidUpdates {
    private static final String METADATA = "https://universal-gaming.github.io/UGN-Launcher/downloads/android.json";
    private static final String REPOSITORY = "https://github.com/Universal-Gaming/UGN-Launcher";
    private static final String SOURCE = "https://github.com/Universal-Gaming/UGN-Worlds";
    private static final String FILENAME = "UGN-Worlds-Android-arm64-v8a.apk";
    private static final String CERTIFICATE = "fe5b4f66dd85fe87e30650b7f64f0a3a0267cdd5f14990004f8d60c992c332b2";
    private static final int LIMIT = 16 * 1024;
    private static final int TIMEOUT = 12_000;
    private static final Pattern VERSION = Pattern.compile("(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)(?:-preview\\.(0|[1-9][0-9]*))?");

    private final Context context;
    private final Runnable changed;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService worker = Executors.newSingleThreadExecutor(action -> {
        Thread thread = new Thread(action, "ugn-update-check");
        thread.setDaemon(true);
        return thread;
    });
    private Release release;
    private boolean busy;
    private boolean dismissed;
    private boolean closed;
    private int status = R.string.update_installed;
    private long generation;
    private Future<?> task;
    private Runnable deadline;
    private volatile HttpsURLConnection connection;

    public AndroidUpdates(Context context, Runnable changed) {
        this.context = context.getApplicationContext();
        this.changed = changed;
    }

    public boolean isBusy() { return busy; }
    public String availableVersionOrNull() { return release == null ? null : release.version; }
    public boolean isOfferVisible() { return release != null && !dismissed; }
    public String updateUrlOrNull() { return isOfferVisible() ? release.download : null; }

    public String statusText() {
        if (release != null) return context.getString(R.string.update_available, release.version);
        if (status == R.string.update_installed || status == R.string.update_current)
            return context.getString(status, BuildConfig.UGN_VERSION);
        return context.getString(status);
    }

    public void dismiss() { dismissed = true; notifyChanged(); }
    public void review() { dismissed = false; notifyChanged(); }

    public void check() {
        if (closed || busy) return;
        long request = ++generation;
        busy = true;
        dismissed = false;
        release = null;
        status = R.string.update_checking;
        notifyChanged();
        deadline = () -> {
            if (!current(request) || !busy) return;
            if (task != null) task.cancel(true);
            disconnectInBackground();
            finish(request, null, R.string.update_network_error);
        };
        main.postDelayed(deadline, TIMEOUT);
        task = worker.submit(() -> {
            Release found = null;
            int next = R.string.update_network_error;
            try {
                byte[] bytes = fetch();
                JSONObject json = new JSONObject(new String(bytes, StandardCharsets.UTF_8));
                Map<String, Object> values = new HashMap<>();
                Iterator<String> keys = json.keys();
                while (keys.hasNext()) {
                    String key = keys.next();
                    values.put(key, json.get(key));
                }
                found = validate(values, BuildConfig.UGN_VERSION, BuildConfig.VERSION_CODE);
                next = found == null ? R.string.update_current : R.string.update_available;
            } catch (InvalidMetadata ignored) {
                next = R.string.update_invalid;
            } catch (org.json.JSONException ignored) {
                next = R.string.update_invalid;
            } catch (Exception ignored) {
                // Responses and exceptions are not suitable for logs or messages.
            }
            Release result = found;
            int resultStatus = next;
            main.post(() -> finish(request, result, resultStatus));
        });
    }

    public void close() {
        closed = true;
        generation++;
        if (deadline != null) main.removeCallbacks(deadline);
        if (task != null) task.cancel(true);
        disconnectInBackground();
        worker.shutdownNow();
    }

    private void disconnectInBackground() {
        HttpsURLConnection active = connection;
        if (active == null) return;
        Thread closer = new Thread(active::disconnect, "ugn-update-cancel");
        closer.setDaemon(true);
        closer.start();
    }

    private byte[] fetch() throws Exception {
        HttpsURLConnection opened = (HttpsURLConnection) new URL(METADATA).openConnection();
        connection = opened;
        try {
            opened.setConnectTimeout(TIMEOUT);
            opened.setReadTimeout(TIMEOUT);
            opened.setInstanceFollowRedirects(false);
            opened.setUseCaches(false);
            opened.setRequestProperty("Accept", "application/json");
            opened.setRequestProperty("Cache-Control", "no-cache, no-store, max-age=0");
            opened.setRequestProperty("Pragma", "no-cache");
            opened.setRequestProperty("User-Agent", "UGN-Worlds-Android/" + BuildConfig.UGN_VERSION);
            if (opened.getResponseCode() != 200) throw new java.io.IOException("Update service unavailable");
            long size = opened.getContentLengthLong();
            if (size > LIMIT) throw new InvalidMetadata();
            try (InputStream input = opened.getInputStream();
                 ByteArrayOutputStream output = new ByteArrayOutputStream()) {
                byte[] buffer = new byte[4096];
                int count;
                while ((count = input.read(buffer)) != -1) {
                    if (Thread.currentThread().isInterrupted()) throw new java.io.InterruptedIOException();
                    if (output.size() + count > LIMIT) throw new InvalidMetadata();
                    output.write(buffer, 0, count);
                }
                return output.toByteArray();
            }
        } finally {
            opened.disconnect();
            if (connection == opened) connection = null;
        }
    }

    private void finish(long request, Release result, int resultStatus) {
        if (!current(request) || !busy) return;
        if (deadline != null) main.removeCallbacks(deadline);
        busy = false;
        release = result;
        status = resultStatus;
        notifyChanged();
    }

    private boolean current(long request) { return !closed && request == generation; }
    private void notifyChanged() { if (!closed) changed.run(); }

    static final class Release {
        final String version;
        final String download;
        Release(String version, String download) { this.version = version; this.download = download; }
    }

    static final class InvalidMetadata extends Exception { }

    static Release validate(Map<String, Object> data, String currentVersion, long currentCode)
            throws InvalidMetadata {
        require(number(data, "schema_version") == 1);
        require(text(data, "platform").equals("android-arm64-v8a"));
        require(text(data, "filename").equals(FILENAME));
        require(text(data, "certificate_sha256").equals(CERTIFICATE));
        String version = text(data, "version");
        long[] proposed = version(version);
        long[] installed = version(currentVersion);
        String releaseUrl = text(data, "release_url");
        String prefix = REPOSITORY + "/releases/tag/";
        require(releaseUrl.startsWith(prefix));
        String tag = releaseUrl.substring(prefix.length());
        if (!tag.equals("ugn-worlds-android-v" + version)) {
            require(proposed[0] == 0 && proposed[1] == 1 && proposed[2] == 0 && proposed[3] >= 0);
            String datedPrefix = "ugn-worlds-android-preview-" + proposed[3] + "-";
            require(tag.startsWith(datedPrefix));
            String date = tag.substring(datedPrefix.length());
            require(date.matches("[0-9]{8}"));
            try { LocalDate.parse(date, DateTimeFormatter.BASIC_ISO_DATE); }
            catch (RuntimeException ignored) { throw new InvalidMetadata(); }
        }
        String downloadRoot = REPOSITORY + "/releases/download/" + tag + "/";
        String download = text(data, "download_url");
        require(download.equals(downloadRoot + FILENAME));
        require(hex(text(data, "sha256"), 64));
        require(number(data, "bytes") > 0 && number(data, "bytes") <= 512L * 1024 * 1024);
        String source = text(data, "source_revision");
        require(hex(source, 40));
        require(text(data, "source_url").equals(SOURCE + "/tree/" + source));
        require(text(data, "source_download_url").equals(downloadRoot + "UGN-Worlds-Source-" + source.substring(0, 10) + ".zip"));
        long code = number(data, "version_code");
        require(code > 0 && code <= Integer.MAX_VALUE);
        boolean newer = compare(proposed, installed) > 0;
        require(!newer || code > currentCode);
        return newer ? new Release(version, download) : null;
    }

    private static long[] version(String value) throws InvalidMetadata {
        require(value.length() <= 64);
        Matcher matched = VERSION.matcher(value);
        require(matched.matches());
        long[] parts = new long[4];
        try {
            for (int i = 0; i < 3; i++) parts[i] = Long.parseLong(matched.group(i + 1));
            parts[3] = matched.group(4) == null ? -1 : Long.parseLong(matched.group(4));
        } catch (NumberFormatException ignored) { throw new InvalidMetadata(); }
        return parts;
    }

    private static int compare(long[] left, long[] right) {
        for (int i = 0; i < 3; i++) {
            int comparison = Long.compare(left[i], right[i]);
            if (comparison != 0) return comparison;
        }
        if (left[3] == right[3]) return 0;
        if (left[3] < 0) return 1;
        if (right[3] < 0) return -1;
        return Long.compare(left[3], right[3]);
    }

    private static boolean hex(String value, int size) {
        return value.length() == size && value.matches("[0-9a-f]+") && !value.matches("0+");
    }

    private static String text(Map<String, Object> data, String key) throws InvalidMetadata {
        Object value = data.get(key);
        require(value instanceof String);
        return (String) value;
    }

    private static long number(Map<String, Object> data, String key) throws InvalidMetadata {
        Object value = data.get(key);
        require(value instanceof Integer || value instanceof Long);
        return ((Number) value).longValue();
    }

    private static void require(boolean valid) throws InvalidMetadata {
        if (!valid) throw new InvalidMetadata();
    }
}
