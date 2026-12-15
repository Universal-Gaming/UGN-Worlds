package com.ugnstudios.worlds;

import android.app.NativeActivity;
import android.app.ActivityManager;
import android.app.Application;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;
import android.os.Build;
import android.os.SystemClock;
import android.os.Handler;
import android.os.Looper;
import android.view.KeyEvent;
import android.view.View;
import android.view.WindowManager;
import org.json.JSONObject;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;

/** Android's real activity bridge to the existing Rust game, in its own process. */
public final class GameActivity extends NativeActivity {
    private Object backCallback;
    private final Handler activityUi = new Handler(Looper.getMainLooper());
    private boolean destroyed;
    private static volatile boolean running;
    private static volatile boolean stopping;
    @Override public void onCreate(Bundle state) {
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        running = true;
        stopping = false;
        markState("running");
        super.onCreate(state);
        // NativeActivity must initialize through its normal lifecycle first.
        // Keep the Java JNI entry points associated with this class loader.
        System.loadLibrary("ugn_worlds");
        immersive();
        if (Build.VERSION.SDK_INT >= 33) backCallback = Api33.register(this);
    }

    @Override public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) immersive();
    }

    private void immersive() {
        getWindow().getDecorView().setSystemUiVisibility(
            View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_STABLE);
    }

    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        // Android 8–12 deliver system Back as a key. Android 13+ uses the
        // OnBackInvokedCallback below, including Android 16 gesture navigation.
        if (Build.VERSION.SDK_INT < 33 && event.getKeyCode() == KeyEvent.KEYCODE_BACK) {
            if (event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled()) gameBack();
            return true;
        }
        return super.dispatchKeyEvent(event);
    }

    private void gameBack() {
        // Back pauses/navigates the real game; Activity.finish would lose the native session.
        try { nativeBack(); return; }
        catch (UnsatisfiedLinkError ignored) { /* Older development libraries can still receive Escape. */ }
        long now = SystemClock.uptimeMillis();
        dispatchKeyEvent(new KeyEvent(now, now, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ESCAPE, 0));
        dispatchKeyEvent(new KeyEvent(now, now, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_ESCAPE, 0));
    }

    private static native void nativeBack();
    private static native boolean nativeSetOnlineSession(byte[] utf8Json, String optionalServer);

    static boolean stageOnlineSession(byte[] utf8Json, String optionalServer) {
        return nativeSetOnlineSession(utf8Json, optionalServer);
    }

    static boolean isRunning(Context context) {
        if (running || stopping) return true;
        File marker = new File(context.getFilesDir(), "active-game.json");
        try {
            if (!marker.isFile() || marker.length() > 1024) return false;
            int pid = new JSONObject(new String(Files.readAllBytes(marker.toPath()), StandardCharsets.UTF_8)).getInt("pid");
            ActivityManager manager = (ActivityManager) context.getSystemService(Context.ACTIVITY_SERVICE);
            java.util.List<ActivityManager.RunningAppProcessInfo> processes = manager == null ? null : manager.getRunningAppProcesses();
            if (processes == null) return false;
            for (ActivityManager.RunningAppProcessInfo process : processes)
                if (process.pid == pid && process.uid == android.os.Process.myUid()
                    && process.processName.equals(context.getPackageName() + ":game")) return true;
        } catch (Exception ignored) { }
        return false;
    }

    static boolean isResumable(Context context) {
        if (stopping) return false;
        if (!isRunning(context)) return false;
        try {
            File marker = new File(context.getFilesDir(), "active-game.json");
            return marker.isFile() && marker.length() <= 1024
                && "running".equals(new JSONObject(new String(Files.readAllBytes(marker.toPath()), StandardCharsets.UTF_8)).getString("state"));
        } catch (Exception ignored) { return running; }
    }

    private void markState(String state) {
        try {
            File staging = new File(getFilesDir(), "active-game.new");
            JSONObject marker = new JSONObject().put("schema", 1).put("pid", android.os.Process.myPid()).put("state", state);
            Files.write(staging.toPath(), marker.toString().getBytes(StandardCharsets.UTF_8));
            Files.move(staging.toPath(), new File(getFilesDir(), "active-game.json").toPath(),
                StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
        } catch (Exception ignored) { /* Native startup also refuses unsafe/private-storage failures. */ }
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        // Reopening a running game resumes its existing world and session.
    }

    @Override public void finish() {
        if (Looper.myLooper() != Looper.getMainLooper()) {
            activityUi.post(this::finish);
            return;
        }
        running = false;
        stopping = true;
        markState("stopping");
        // android-activity calls this on the UI thread after android_main
        // returns. Let ActivityManager remove the finished activity normally.
        super.finish();
    }

    @Override protected void onDestroy() {
        destroyed = true;
        running = false;
        stopping = true;
        // Keep the PID marker while native shutdown saves the world. The next
        // launcher waits for this process to exit before starting another game.
        markState("stopping");
        if (Build.VERSION.SDK_INT >= 33 && backCallback != null) Api33.unregister(this, backCallback);
        super.onDestroy();
        // NativeActivity has now destroyed its surface/input queue and joined
        // native shutdown. Posting also lets ActivityThread finish removing
        // this activity before its dedicated process goes away. A new game
        // then starts with fresh Rust hooks and event-loop state.
        activityUi.post(() -> {
            if (destroyed && isOwnGameProcess()) android.os.Process.killProcess(android.os.Process.myPid());
        });
    }

    private boolean isOwnGameProcess() {
        String expected = getPackageName() + ":game";
        if (Build.VERSION.SDK_INT >= 28) return expected.equals(Application.getProcessName());
        ActivityManager manager = (ActivityManager) getSystemService(Context.ACTIVITY_SERVICE);
        java.util.List<ActivityManager.RunningAppProcessInfo> processes = manager == null ? null : manager.getRunningAppProcesses();
        if (processes != null) for (ActivityManager.RunningAppProcessInfo process : processes)
            if (process.pid == android.os.Process.myPid() && process.uid == android.os.Process.myUid()
                && expected.equals(process.processName)) return true;
        return false;
    }

    private static final class Api33 {
        static Object register(GameActivity activity) {
            if (Build.VERSION.SDK_INT < 33) return null;
            android.window.OnBackInvokedCallback callback = activity::gameBack;
            activity.getOnBackInvokedDispatcher().registerOnBackInvokedCallback(android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback);
            return callback;
        }
        static void unregister(GameActivity activity, Object callback) {
            if (Build.VERSION.SDK_INT < 33) return;
            activity.getOnBackInvokedDispatcher().unregisterOnBackInvokedCallback((android.window.OnBackInvokedCallback) callback);
        }
    }
}
