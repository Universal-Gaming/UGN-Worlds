package com.ugnstudios.worlds;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import org.json.JSONObject;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;

/** Validates the one-use encrypted ticket before the native activity can start. */
public final class OnlineGameLaunchActivity extends Activity {
    static final String TICKET = "ugn_launch_ticket";

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        // A launcher reopening must resume the current world, never initialize a second game.
        if (GameActivity.isRunning(this)) {
            if (GameActivity.isResumable(this)) startActivity(new Intent(this, GameActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT | Intent.FLAG_ACTIVITY_SINGLE_TOP));
            finish();
            return;
        }
        AndroidGameIdentity.LaunchSession session = null;
        try {
            String ticket = getIntent().getStringExtra(TICKET);
            session = AndroidGameIdentity.consumeLaunchTicket(this, ticket);
            System.loadLibrary("ugn_worlds");
            if (!GameActivity.stageOnlineSession(session.sessionJson, session.server))
                throw new java.io.IOException("Online session was not accepted");
            startActivity(new Intent(this, GameActivity.class));
        } catch (Exception | LinkageError ignored) {
            // Never fall back to local preview, expose an SDK response or persist session bytes.
            try {
                JSONObject result = new JSONObject().put("schema", 1).put("okay", false).put("kind", "online_launch");
                File staging = new File(getFilesDir(), "last-game-result.new");
                Files.write(staging.toPath(), result.toString().getBytes(StandardCharsets.UTF_8));
                Files.move(staging.toPath(), new File(getFilesDir(), "last-game-result.json").toPath(),
                    StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
            } catch (Exception ignoredWrite) { }
        } finally {
            if (session != null) session.clear();
            finish();
        }
    }
}
