package com.ugnstudios.worlds;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.res.Configuration;
import android.content.res.AssetFileDescriptor;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.StatFs;
import android.os.SystemClock;
import android.os.CancellationSignal;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.widget.Button;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;

import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Android framework glue around the same UGN native game and private player data. */
public final class MainActivity extends Activity {
    private static final int IMPORT_REQUEST = 2101;
    private static final int INK = Color.rgb(239, 243, 255);
    private static final int MUTED = Color.rgb(166, 181, 211);
    private static final int CYAN = Color.rgb(89, 230, 255);
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private AndroidIdentity identity;
    private AndroidGameIdentity gameIdentity;
    private AndroidUpdates updates;
    private boolean busy;
    private boolean resourcesReady;
    private volatile boolean closed;
    private boolean waitingForGame;
    private boolean gameRunning;
    private boolean preparingOnline;
    private boolean resumed;
    private long launchedAt;
    private final android.os.Handler ui = new android.os.Handler(android.os.Looper.getMainLooper());
    private final Runnable gameMonitor = new Runnable() {
        @Override public void run() {
            if (closed || !resumed) return;
            refreshGameState();
            if (gameRunning || waitingForGame) ui.postDelayed(this, 1000);
        }
    };
    private int status = R.string.resources_checking;
    private String progress;
    private TextView statusView;
    private ScrollView currentScroll;
    private int restoredScroll;
    private boolean scrollRestoring;
    private volatile ImportOperation activeImport;

    /** Owns exactly one picker read; cancellation cannot close a replacement read. */
    private static final class ImportOperation {
        final CancellationSignal cancellation = new CancellationSignal();
        private InputStream input;
        private boolean canceled;

        synchronized void bind(InputStream selected) throws java.io.IOException {
            if (canceled) throw new java.io.InterruptedIOException("Import canceled");
            input = selected;
        }

        synchronized void unbind(InputStream selected) { if (input == selected) input = null; }

        void cancel() {
            final InputStream owned;
            synchronized (this) {
                if (canceled) return;
                canceled = true;
                owned = input;
            }
            daemon("ugn-import-cancel", () -> { try { cancellation.cancel(); } catch (RuntimeException ignored) { } });
            if (owned != null) daemon("ugn-import-close", () -> { try { owned.close(); } catch (java.io.IOException ignored) { } });
        }

        private static void daemon(String name, Runnable action) {
            Thread thread = new Thread(action, name); thread.setDaemon(true); thread.start();
        }
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        if (state != null) restoredScroll = state.getInt("ugn_scroll", 0);
        if (Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);
        identity = new AndroidIdentity(this, () -> runOnUiThread(() -> {
            if (!closed && identity != null && gameIdentity != null) {
                gameIdentity.onIdentityChanged();
                if (updates != null) render();
            }
        }));
        gameIdentity = new AndroidGameIdentity(this, identity, () -> runOnUiThread(() -> {
            if (!closed && gameIdentity != null && updates != null) render();
        }));
        updates = new AndroidUpdates(this, () -> runOnUiThread(() -> { if (!closed) render(); }));
        render();
        updates.check();
    }

    @Override public void onResume() {
        super.onResume();
        resumed = true;
        refreshGameState();
        if (!gameRunning && !waitingForGame) {
            identity.resume();
            gameIdentity.resume();
        }
        if (!busy && !gameRunning && !waitingForGame) verify();
        ui.removeCallbacks(gameMonitor);
        if (gameRunning || waitingForGame) ui.postDelayed(gameMonitor, 1000);
    }

    @Override public void onPause() {
        resumed = false;
        ui.removeCallbacks(gameMonitor);
        super.onPause();
    }

    private void refreshGameState() {
        boolean previous = gameRunning;
        boolean previouslyWaiting = waitingForGame;
        gameRunning = GameActivity.isRunning(this);
        File result = new File(getFilesDir(), "last-game-result.json");
        if (waitingForGame && !gameRunning && (result.isFile() || SystemClock.elapsedRealtime() - launchedAt > 2500)) {
            waitingForGame = false;
            boolean clean = false;
            int failure = R.string.game_stopped;
            try {
                if (result.isFile() && result.length() <= 8192) {
                    JSONObject report = new JSONObject(new String(Files.readAllBytes(result.toPath()), StandardCharsets.UTF_8));
                    if (report.optInt("schema", 0) == 1) {
                        clean = report.optBoolean("okay", false);
                        String kind = report.optString("kind");
                        if ("online_launch".equals(kind)) failure = R.string.online_launch_failed;
                        else if ("startup_failed".equals(kind)) failure = R.string.launch_failed;
                    }
                }
            } catch (Exception ignored) { }
            if (!clean) show(failure);
        }
        if ((previous != gameRunning || previouslyWaiting != waitingForGame)
                && !closed && gameIdentity != null && updates != null) {
            render();
            if (!gameRunning) {
                identity.resume();
                gameIdentity.resume();
                if (!busy) verify();
            }
        }
    }

    @Override public void onConfigurationChanged(Configuration configuration) {
        super.onConfigurationChanged(configuration);
        // Keep the import job, account manager and selected data through folding/resizing.
        render();
    }

    @Override protected void onSaveInstanceState(Bundle state) {
        state.putInt("ugn_scroll", currentScroll == null || scrollRestoring ? restoredScroll : currentScroll.getScrollY());
        super.onSaveInstanceState(state);
    }

    @Override public void onDestroy() {
        closed = true;
        ImportOperation selected = activeImport;
        if (selected != null) selected.cancel();
        ui.removeCallbacks(gameMonitor);
        worker.shutdownNow();
        if (gameIdentity != null) gameIdentity.close();
        if (identity != null) identity.close();
        if (updates != null) updates.close();
        super.onDestroy();
    }

    private void render() {
        final int previousScroll = currentScroll == null || scrollRestoring ? restoredScroll : currentScroll.getScrollY();
        restoredScroll = previousScroll;
        scrollRestoring = true;
        if (preparingOnline && gameIdentity != null && !gameIdentity.isBusy() && !gameIdentity.canPlay()) preparingOnline = false;
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setBackground(new GradientDrawable(GradientDrawable.Orientation.TL_BR,
            new int[] {Color.rgb(9, 13, 27), Color.rgb(20, 13, 43), Color.rgb(9, 22, 36)}));
        LinearLayout content = new LinearLayout(this);
        content.setOrientation(LinearLayout.VERTICAL);
        content.setGravity(Gravity.CENTER_HORIZONTAL);
        content.setPadding(dp(20), dp(22), dp(20), dp(30));
        scroll.addView(content, new ScrollView.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        scroll.setOnApplyWindowInsetsListener((view, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets safe = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                view.setPadding(safe.left, safe.top, safe.right, safe.bottom);
            } else {
                view.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(), insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            }
            return insets;
        });

        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams width = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        body.setLayoutParams(width);
        content.addView(body);
        // A readable centered column adapts to the Fold cover screen, unfolded display and tablets.
        content.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            int maximum = Math.min(content.getWidth() - content.getPaddingLeft() - content.getPaddingRight(), dp(760));
            if (maximum > 0 && body.getLayoutParams().width != maximum) {
                LinearLayout.LayoutParams params = (LinearLayout.LayoutParams) body.getLayoutParams();
                params.width = maximum;
                params.gravity = Gravity.CENTER_HORIZONTAL;
                body.setLayoutParams(params);
            }
        });

        LinearLayout mark = new LinearLayout(this);
        mark.setGravity(Gravity.CENTER_VERTICAL);
        ImageView icon = new ImageView(this);
        icon.setImageResource(R.drawable.ugn_icon);
        icon.setContentDescription(getString(R.string.app_name));
        mark.addView(icon, new LinearLayout.LayoutParams(dp(46), dp(46)));
        TextView studio = text(R.string.studio, 12, MUTED);
        studio.setPadding(dp(12), 0, 0, 0);
        studio.setLetterSpacing(.1f);
        mark.addView(studio);
        body.addView(mark);

        TextView heading = text(R.string.app_name, 36, INK);
        heading.setTypeface(Typeface.DEFAULT, Typeface.BOLD);
        heading.setPadding(0, dp(25), 0, dp(4));
        body.addView(heading);
        body.addView(text(R.string.tagline, 14, CYAN));
        TextView version = text(getString(R.string.android_preview, BuildConfig.UGN_VERSION), 12, MUTED);
        version.setPadding(0, dp(10), 0, dp(22));
        body.addView(version);

        LinearLayout update = card(body, R.string.launcher_updates);
        update.addView(text(updates.statusText(), 13, updates.availableVersionOrNull() == null ? MUTED : CYAN));
        if (updates.isOfferVisible()) {
            Button download = button(R.string.update_launcher, true, v -> {
                String url = updates.updateUrlOrNull();
                if (url != null) { updates.dismiss(); open(url); }
            });
            update.addView(download, buttonParams());
            update.addView(button(R.string.not_now, false, v -> updates.dismiss()), buttonParams());
            update.addView(text(R.string.update_explanation, 12, MUTED));
        } else if (updates.availableVersionOrNull() != null) {
            update.addView(button(R.string.review_update, false, v -> updates.review()), buttonParams());
        }
        Button check = button(R.string.check_updates, false, v -> updates.check());
        check.setEnabled(!updates.isBusy());
        update.addView(check, buttonParams());

        LinearLayout files = card(body, R.string.resources_title);
        statusView = text(progress == null ? getString(status) : progress, 14, resourcesReady ? CYAN : MUTED);
        statusView.setFontFeatureSettings("tnum");
        statusView.setPadding(0, dp(8), 0, dp(12));
        files.addView(statusView);
        if (busy || (waitingForGame && !gameRunning)) {
            ProgressBar spinner = new ProgressBar(this);
            files.addView(spinner, new LinearLayout.LayoutParams(dp(28), dp(28)));
        }
        boolean accountBusy = identity.isBusy() || gameIdentity.isBusy();
        boolean gameLocked = gameRunning || waitingForGame;
        boolean onlineReady = resourcesReady && !busy && !preparingOnline && !waitingForGame && !accountBusy && gameIdentity.canPlay();
        Button play = button(gameRunning ? R.string.return_game : R.string.play_worlds, true,
            v -> { if (!resumeRunningGame()) launchOnline(null); });
        boolean playAllowed = gameRunning ? GameActivity.isResumable(this) : onlineReady;
        play.setEnabled(playAllowed);
        play.setAlpha(playAllowed ? 1f : .45f);
        files.addView(play, buttonParams());
        if (gameRunning && !GameActivity.isResumable(this)) files.addView(text(R.string.game_closing, 13, MUTED));
        Button local = button(R.string.play_local, false, v -> launchLocal());
        local.setEnabled(resourcesReady && !busy && !preparingOnline && !gameLocked);
        files.addView(local, buttonParams());
        Button select = button(R.string.import_files, false, v -> explainImport());
        select.setEnabled(!busy && !preparingOnline && !gameLocked);
        files.addView(select, buttonParams());
        Button verify = button(R.string.verify_files, false, v -> verify());
        verify.setEnabled(!busy && !preparingOnline && !gameLocked);
        files.addView(verify, buttonParams());

        LinearLayout account = card(body, R.string.identity_title);
        String name = identity.displayNameOrNull();
        TextView profile = text(name == null ? getString(R.string.signed_out) : name, 14, INK);
        profile.setPadding(0, dp(8), 0, dp(8));
        account.addView(profile);
        String identityStatus = identity.statusText();
        if (identityStatus != null && !identityStatus.isEmpty()) account.addView(text(identityStatus, 12, MUTED));
        boolean signed = name != null;
        Button sign = button(signed ? R.string.sign_out : R.string.sign_in, false,
            v -> { if (identity.displayNameOrNull() != null) signOut(); else identity.signIn(this); });
        sign.setEnabled(!accountBusy && !preparingOnline && !gameLocked);
        account.addView(sign, buttonParams());
        if (!signed && identity.hasCachedAccount()) {
            Button clear = button(R.string.sign_out, false, v -> signOut());
            clear.setEnabled(!accountBusy && !preparingOnline && !gameLocked);
            account.addView(clear, buttonParams());
        }

        LinearLayout online = card(body, R.string.online_title);
        TextView note = text(gameIdentity.statusText(), 13, MUTED);
        note.setPadding(0, dp(8), 0, 0);
        online.addView(note);
        String player = gameIdentity.profileNameOrNull();
        if (player != null) online.addView(text(getString(R.string.online_profile, player), 14, CYAN));
        Button onlineSign = button(R.string.online_sign_in, false, v -> gameIdentity.signIn(this));
        onlineSign.setEnabled(!accountBusy && !preparingOnline && !gameLocked);
        online.addView(onlineSign, buttonParams());
        if (gameIdentity.hasCachedSession()) {
            Button onlineOut = button(R.string.sign_out, false, v -> signOut());
            onlineOut.setEnabled(!accountBusy && !preparingOnline && !gameLocked);
            online.addView(onlineOut, buttonParams());
        }
        Button join = button(R.string.join_ugn_server, false, v -> launchOnline("play.universalgaming.us"));
        join.setEnabled(onlineReady && !gameRunning);
        online.addView(join, buttonParams());
        online.addView(text(R.string.sign_out_both, 12, MUTED));
        body.addView(button(R.string.about, false, v -> about()), buttonParams());
        TextView footer = text(R.string.preview_note, 12, MUTED);
        footer.setPadding(0, dp(20), 0, 0);
        body.addView(footer);
        setContentView(scroll);
        currentScroll = scroll;
        scroll.getViewTreeObserver().addOnGlobalLayoutListener(new android.view.ViewTreeObserver.OnGlobalLayoutListener() {
            @Override public void onGlobalLayout() {
                if (closed || currentScroll != scroll) { remove(); return; }
                if (scroll.isLayoutRequested() || content.isLayoutRequested() || body.isLayoutRequested()
                    || scroll.getHeight() <= 0 || body.getHeight() <= 0) return;
                // Insets and the centered column may trigger a second traversal.
                // Restore only after its measured height can accommodate the offset.
                scroll.scrollTo(0, previousScroll);
                restoredScroll = scroll.getScrollY();
                scrollRestoring = false;
                remove();
            }
            private void remove() {
                android.view.ViewTreeObserver observer = scroll.getViewTreeObserver();
                if (observer.isAlive()) observer.removeOnGlobalLayoutListener(this);
            }
        });
        scroll.requestApplyInsets();
    }

    private void verify() {
        if (busy || closed || gameRunning || waitingForGame || preparingOnline) return;
        busy = true;
        progress = null;
        status = R.string.resources_checking;
        render();
        worker.execute(() -> {
            boolean checked;
            try { ResourceArchive.recover(getFilesDir()); checked = ResourceArchive.ready(getFilesDir()); }
            catch (java.io.IOException error) { checked = false; }
            boolean ready = checked;
            runOnUiThread(() -> {
                if (closed) return;
                busy = false;
                resourcesReady = ready;
                status = ready ? R.string.resources_ready : R.string.resources_missing;
                render();
            });
        });
    }

    private void explainImport() {
        if (closed || busy || gameRunning || waitingForGame || preparingOnline) return;
        new AlertDialog.Builder(this).setTitle(R.string.import_files).setMessage(R.string.import_explanation)
            .setNegativeButton(R.string.cancel, null).setPositiveButton(R.string.import_choose, (dialog, which) -> {
                Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("application/zip")
                    .addCategory(Intent.CATEGORY_OPENABLE).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                picker.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {"application/zip", "application/x-zip-compressed", "application/octet-stream"});
                try { startActivityForResult(picker, IMPORT_REQUEST); }
                catch (ActivityNotFoundException error) { show(R.string.import_failed); }
            }).show();
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != IMPORT_REQUEST) return;
        if (result != RESULT_OK || data == null || data.getData() == null) { show(R.string.import_canceled); return; }
        if (GameActivity.isRunning(this) || waitingForGame || preparingOnline) { show(R.string.close_game_for_import); return; }
        if (activeImport != null) { show(R.string.import_failed); return; }
        Uri selected = data.getData();
        if (!"content".equals(selected.getScheme())) { show(R.string.import_failed); return; }
        if (new StatFs(getFilesDir().getPath()).getAvailableBytes() < ResourceArchive.MAX_TOTAL) { show(R.string.import_space); return; }
        busy = true;
        progress = null;
        status = R.string.importing;
        ImportOperation operation = new ImportOperation();
        activeImport = operation;
        render();
        worker.execute(() -> {
            boolean success = false;
            try (AssetFileDescriptor document = getContentResolver().openAssetFileDescriptor(selected, "r", operation.cancellation)) {
                if (document == null || closed) throw new java.io.InterruptedIOException("Import canceled");
                try (InputStream input = document.createInputStream()) {
                    operation.bind(input);
                    try {
                        ResourceArchive.install(input, getFilesDir(), (files, bytes) -> runOnUiThread(() -> {
                            if (!closed) {
                                progress = getString(R.string.import_progress, files, bytes / (1024 * 1024));
                                if (statusView != null) statusView.setText(progress);
                            }
                        }));
                        success = true;
                    } finally { operation.unbind(input); }
                }
            } catch (Exception ignored) { /* Public UI reports failure; imported contents and credentials are never logged. */ }
            finally { if (activeImport == operation) activeImport = null; }
            if (closed) return;
            boolean installed = success;
            boolean ready = ResourceArchive.ready(getFilesDir());
            runOnUiThread(() -> {
                if (closed) return;
                busy = false;
                resourcesReady = ready;
                progress = null;
                status = ready ? R.string.resources_ready : R.string.resources_missing;
                render();
                show(installed ? R.string.import_success : R.string.import_failed);
            });
        });
    }

    private void signOut() {
        if (!gameRunning && !waitingForGame && !preparingOnline && !identity.isBusy() && !gameIdentity.isBusy()) gameIdentity.signOut();
    }

    private boolean resumeRunningGame() {
        if (!GameActivity.isRunning(this)) return false;
        gameRunning = true;
        ui.removeCallbacks(gameMonitor);
        if (resumed) ui.postDelayed(gameMonitor, 1000);
        if (GameActivity.isResumable(this)) {
            startActivity(new Intent(this, GameActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT | Intent.FLAG_ACTIVITY_SINGLE_TOP));
        } else { render(); show(R.string.game_closing); }
        return true;
    }

    private void launchLocal() {
        if (resumeRunningGame()) return;
        if (waitingForGame || preparingOnline) return;
        startGame("local_preview", null);
    }

    private void launchOnline(String server) {
        if (resumeRunningGame()) return;
        if (waitingForGame) return;
        if (!resourcesReady || busy || preparingOnline) { show(R.string.game_not_ready); return; }
        if (!gameIdentity.canPlay() || identity.isBusy() || gameIdentity.isBusy()) { show(R.string.online_signin_needed); return; }
        preparingOnline = true;
        render();
        gameIdentity.prepareLaunchTicket(server, new AndroidGameIdentity.LaunchCallback() {
            @Override public void onReady(String ticket) {
                if (closed) return;
                preparingOnline = false;
                if (!resumeRunningGame()) startGame("online", ticket);
            }
            @Override public void onFailure() {
                if (closed) return;
                preparingOnline = false;
                render();
                show(R.string.online_launch_failed);
            }
        });
    }

    private void startGame(String mode, String ticket) {
        if (closed || waitingForGame) return;
        if (!resourcesReady || busy) { show(R.string.game_not_ready); return; }
        if ("online".equals(mode) != (ticket != null && !ticket.isEmpty())) { show(R.string.online_launch_failed); return; }
        try {
            File game = new File(getFilesDir(), "game");
            File home = new File(getFilesDir(), "home");
            if ((!game.isDirectory() && !game.mkdirs()) || (!home.isDirectory() && !home.mkdirs())) throw new java.io.IOException("Private game storage unavailable");
            JSONObject config = new JSONObject().put("schema", 1).put("mode", mode)
                .put("resources", ResourceArchive.resources(getFilesDir()).getCanonicalPath())
                .put("game_dir", game.getCanonicalPath()).put("home", home.getCanonicalPath());
            File staged = new File(getFilesDir(), "launch.json.new");
            try (FileOutputStream output = new FileOutputStream(staged)) {
                output.write(config.toString().getBytes(StandardCharsets.UTF_8));
                output.getFD().sync();
            }
            Files.move(staged.toPath(), new File(getFilesDir(), "launch.json").toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
            Files.deleteIfExists(new File(getFilesDir(), "last-game-result.json").toPath());
            waitingForGame = true;
            launchedAt = SystemClock.elapsedRealtime();
            render();
            ui.removeCallbacks(gameMonitor);
            if (resumed) ui.postDelayed(gameMonitor, 1000);
            Intent launch = new Intent(this, ticket == null ? GameActivity.class : OnlineGameLaunchActivity.class);
            if (ticket != null) launch.putExtra(OnlineGameLaunchActivity.TICKET, ticket);
            startActivity(launch);
        } catch (Exception error) { waitingForGame = false; render(); show(R.string.launch_failed); }
    }

    private void about() {
        new AlertDialog.Builder(this).setTitle(R.string.about).setMessage(R.string.about_body)
            .setPositiveButton(R.string.ok, null)
            .setNeutralButton(R.string.source, (dialog, which) -> open("https://github.com/Universal-Gaming/UGN-Worlds"))
            .setNegativeButton(R.string.licenses, (dialog, which) -> licenses()).show();
    }

    private String notice(String asset) throws java.io.IOException {
        try (InputStream input = getAssets().open(asset)) {
            java.io.ByteArrayOutputStream data = new java.io.ByteArrayOutputStream();
            byte[] block = new byte[16384];
            for (int n; (n = input.read(block)) != -1;) {
                if (data.size() + n > 2 * 1024 * 1024) throw new java.io.IOException("Notice size limit");
                data.write(block, 0, n);
            }
            return data.toString(StandardCharsets.UTF_8.name());
        }
    }

    private void licenses() {
        String body;
        try { body = notice("LICENSES.txt") + "\n\n" + notice("MSAL-NOTICE.txt"); }
        catch (java.io.IOException error) { body = getString(R.string.licenses_unavailable); }
        new AlertDialog.Builder(this).setTitle(R.string.licenses).setMessage(body)
            .setPositiveButton(R.string.ok, null)
            .setNeutralButton(R.string.dependency_notices, (dialog, which) -> dependencyNotices()).show();
    }

    private void dependencyNotices() {
        try {
            String[] names = getAssets().list("third-party-notices");
            if (names == null) throw new java.io.IOException("No dependency notices");
            String[] texts = java.util.Arrays.stream(names).filter(name -> name.endsWith(".txt")).sorted().toArray(String[]::new);
            if (texts.length == 0) throw new java.io.IOException("No dependency notices");
            new AlertDialog.Builder(this).setTitle(R.string.dependency_notices)
                .setItems(texts, (dialog, selected) -> {
                    String text;
                    try { text = notice("third-party-notices/" + texts[selected]); }
                    catch (java.io.IOException error) { text = getString(R.string.licenses_unavailable); }
                    new AlertDialog.Builder(this).setTitle(texts[selected]).setMessage(text).setPositiveButton(R.string.ok, null).show();
                }).setPositiveButton(R.string.ok, null).show();
        } catch (java.io.IOException error) { show(R.string.licenses_unavailable); }
    }

    private void open(String url) {
        try { startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url))); }
        catch (ActivityNotFoundException ignored) { show(R.string.launch_failed); }
    }

    private void show(int text) { if (!closed) new AlertDialog.Builder(this).setMessage(text).setPositiveButton(R.string.ok, null).show(); }
    private int dp(float value) { return Math.round(value * getResources().getDisplayMetrics().density); }
    private TextView text(int value, int size, int color) { return text(getString(value), size, color); }
    private TextView text(String value, int size, int color) {
        TextView view = new TextView(this); view.setText(value); view.setTextSize(size); view.setTextColor(color); view.setLineSpacing(dp(3), 1); return view;
    }
    private LinearLayout card(LinearLayout parent, int title) {
        LinearLayout card = new LinearLayout(this); card.setOrientation(LinearLayout.VERTICAL); card.setPadding(dp(18), dp(17), dp(18), dp(18));
        GradientDrawable background = new GradientDrawable(); background.setColor(Color.rgb(20, 25, 43)); background.setCornerRadius(dp(20)); background.setStroke(dp(1), Color.rgb(52, 53, 85)); card.setBackground(background);
        LinearLayout.LayoutParams spacing = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT); spacing.bottomMargin = dp(14); parent.addView(card, spacing);
        TextView heading = text(title, 18, INK); heading.setTypeface(Typeface.DEFAULT, Typeface.BOLD); card.addView(heading); return card;
    }
    private Button button(int label, boolean primary, View.OnClickListener click) {
        Button view = new Button(this); view.setText(label); view.setAllCaps(false); view.setTextColor(INK); view.setTextSize(15); view.setMinHeight(dp(50)); view.setPadding(dp(15), dp(12), dp(15), dp(12));
        GradientDrawable background = new GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, primary ? new int[] {Color.rgb(114, 58, 204), Color.rgb(61, 89, 180)} : new int[] {Color.rgb(28, 34, 56), Color.rgb(28, 34, 56)}); background.setCornerRadius(dp(14)); background.setStroke(dp(1), primary ? Color.rgb(169, 125, 255) : Color.rgb(63, 71, 97)); view.setBackground(background); view.setOnClickListener(click); return view;
    }
    private LinearLayout.LayoutParams buttonParams() { LinearLayout.LayoutParams value = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT); value.topMargin = dp(10); return value; }
}
