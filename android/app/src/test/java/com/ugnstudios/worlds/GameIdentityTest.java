package com.ugnstudios.worlds;

import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import com.microsoft.identity.client.exception.MsalClientException;
import com.microsoft.identity.client.exception.MsalUiRequiredException;
import java.util.concurrent.atomic.AtomicBoolean;
import static org.junit.Assert.*;

/** HTTP fixtures exercise the real protocol parser, never the production credential store. */
public final class GameIdentityTest {
    private static final long NOW = 1800000000L;
    private static final String OWNER = "personal-account-fixture";
    private static final String UUID = "9bdf104813514f04b8eef6d2776a989d";

    private static JSONObject claims(String token, String hash, String xuid) throws Exception {
        JSONObject user = new JSONObject().put("uhs", hash);
        if (xuid != null) user.put("xid", xuid);
        return new JSONObject().put("Token", token)
                .put("DisplayClaims", new JSONObject().put("xui", new JSONArray().put(user)));
    }

    private static final class Services implements AndroidGameIdentity.Http {
        int stage;
        int minecraftStatus = 200;
        int profileStatus = 200;
        String xstsHash = "123456789";
        String xstsXuid = "987654321";
        String profileId = UUID;
        boolean owns = true;
        boolean unknownDuration;
        AtomicBoolean cancelAfterXbox;

        @Override public AndroidGameIdentity.Response call(String endpoint, JSONObject body, String bearer) throws Exception {
            stage++;
            if (stage == 1) {
                assertEquals(AndroidGameIdentity.XBL, endpoint);
                assertNull(bearer);
                assertEquals("d=microsoft-token-fixture", body.getJSONObject("Properties").getString("RpsTicket"));
                assertEquals("http://auth.xboxlive.com", body.getString("RelyingParty"));
                if (cancelAfterXbox != null) cancelAfterXbox.set(false);
                return new AndroidGameIdentity.Response(200, claims("xbox-token-fixture", "123456789", "987654321"));
            }
            if (stage == 2) {
                assertEquals(AndroidGameIdentity.XSTS, endpoint);
                assertNull(bearer);
                assertEquals("RETAIL", body.getJSONObject("Properties").getString("SandboxId"));
                assertEquals("xbox-token-fixture", body.getJSONObject("Properties").getJSONArray("UserTokens").getString(0));
                return new AndroidGameIdentity.Response(200, claims("xsts-token-fixture", xstsHash, xstsXuid));
            }
            if (stage == 3) {
                assertEquals(AndroidGameIdentity.MC + "/authentication/login_with_xbox", endpoint);
                assertNull(bearer);
                assertEquals("XBL3.0 x=123456789;xsts-token-fixture", body.getString("identityToken"));
                return new AndroidGameIdentity.Response(minecraftStatus, new JSONObject()
                        .put("access_token", "minecraft-token-fixture").put("token_type", "Bearer")
                        .put("expires_in", unknownDuration ? 0 : 86400));
            }
            assertNull(body);
            assertEquals("minecraft-token-fixture", bearer);
            if (stage == 4) {
                assertEquals(AndroidGameIdentity.MC + "/entitlements/mcstore", endpoint);
                JSONArray items = new JSONArray();
                items.put(new JSONObject().put("name", owns ? "game_minecraft" : "unrelated_product"));
                return new AndroidGameIdentity.Response(200, new JSONObject().put("items", items));
            }
            assertEquals(5, stage);
            assertEquals(AndroidGameIdentity.MC + "/minecraft/profile", endpoint);
            return new AndroidGameIdentity.Response(profileStatus, new JSONObject().put("id", profileId).put("name", "Player_123"));
        }
    }

    private static AndroidGameIdentity.Credential login(Services services) throws Exception {
        return AndroidGameIdentity.login("microsoft-token-fixture", OWNER, services, () -> true, NOW, ignored -> {});
    }

    private static void fails(Services services, AndroidGameIdentity.Problem expected, int stages) throws Exception {
        try { login(services); fail("An invalid service response enabled a game session"); }
        catch (AndroidGameIdentity.Failure error) { assertEquals(expected, error.problem); }
        assertEquals(stages, services.stage);
    }

    @Test public void onlyACompleteFiveStageExchangeProducesARealSessionShape() throws Exception {
        Services services = new Services();
        AndroidGameIdentity.Credential session = login(services);
        assertEquals(5, services.stage);
        assertEquals(OWNER, session.owner);
        assertEquals(UUID, session.uuid);
        assertEquals("Player_123", session.name);
        assertEquals(NOW + 86400, session.expires);
        assertTrue(session.usableAt(NOW));
        JSONObject nativeSession = session.session();
        assertEquals("msa", nativeSession.getString("user_type"));
        assertEquals("987654321", nativeSession.getString("xuid"));
        assertEquals("minecraft-token-fixture", nativeSession.getString("access_token"));
        assertFalse(nativeSession.has("owner"));
        assertFalse(nativeSession.has("refresh_token"));
        assertFalse(nativeSession.toString().contains("microsoft-token-fixture"));
        assertEquals(session.uuid, AndroidGameIdentity.Credential.parse(session.json()).uuid);
    }

    @Test public void identityHashAndXuidMismatchStopBeforeMinecraftServices() throws Exception {
        Services hash = new Services(); hash.xstsHash = "123456780";
        fails(hash, AndroidGameIdentity.Problem.INVALID, 2);
        Services xuid = new Services(); xuid.xstsXuid = "987654320";
        fails(xuid, AndroidGameIdentity.Problem.INVALID, 2);
        Services malformed = new Services(); malformed.xstsHash = "not-numeric";
        fails(malformed, AndroidGameIdentity.Problem.INVALID, 2);
    }

    @Test public void serviceApprovalOwnershipAndProfileFailuresNeverGrantOnlinePlay() throws Exception {
        Services refused = new Services(); refused.minecraftStatus = 403;
        fails(refused, AndroidGameIdentity.Problem.APPROVAL, 3);
        Services expired = new Services(); expired.minecraftStatus = 401;
        fails(expired, AndroidGameIdentity.Problem.EXPIRED, 3);
        Services noGame = new Services(); noGame.owns = false;
        fails(noGame, AndroidGameIdentity.Problem.OWNER, 4);
        Services noProfile = new Services(); noProfile.profileStatus = 404;
        fails(noProfile, AndroidGameIdentity.Problem.PROFILE, 5);
        Services malformed = new Services(); malformed.profileId = "0".repeat(32);
        fails(malformed, AndroidGameIdentity.Problem.INVALID, 5);
        Services lifetime = new Services(); lifetime.unknownDuration = true;
        fails(lifetime, AndroidGameIdentity.Problem.INVALID, 3);
    }

    @Test public void cancellationBetweenStagesCannotProduceOrPersistASession() throws Exception {
        Services services = new Services();
        AtomicBoolean current = new AtomicBoolean(true); services.cancelAfterXbox = current;
        try {
            AndroidGameIdentity.login("microsoft-token-fixture", OWNER, services, current::get, NOW, ignored -> {});
            fail("A canceled exchange produced a session");
        } catch (AndroidGameIdentity.Failure error) { assertEquals(AndroidGameIdentity.Problem.CANCELLED, error.problem); }
        assertEquals(1, services.stage);
    }

    @Test public void expiredCacheIsNotTrustedAndFreshCacheMustRecheckOwnershipAndSameProfile() throws Exception {
        AndroidGameIdentity.Credential saved = login(new Services());
        try {
            AndroidGameIdentity.verifyCredential(saved, (endpoint, body, bearer) -> {
                fail("Expired cached credentials reached an online service"); return null;
            }, () -> true, saved.expires - 60);
            fail("Expired cache was accepted");
        } catch (AndroidGameIdentity.Failure error) { assertEquals(AndroidGameIdentity.Problem.EXPIRED, error.problem); }
        Services recheck = new Services(); recheck.stage = 3;
        AndroidGameIdentity.verifyCredential(saved, recheck, () -> true, NOW + 100);
        assertEquals(5, recheck.stage);
        Services changed = new Services(); changed.stage = 3; changed.profileId = "8bdf104813514f04b8eef6d2776a989d";
        try { AndroidGameIdentity.verifyCredential(saved, changed, () -> true, NOW + 100); fail("A different profile was accepted"); }
        catch (AndroidGameIdentity.Failure error) { assertEquals(AndroidGameIdentity.Problem.EXPIRED, error.problem); }
    }

    private static JSONObject ticket() throws Exception {
        return login(new Services()).session().put("created_at", NOW).put("expires_at", NOW + 120)
                .put("session_expires_at", NOW + 86400).put("server", "play.universalgaming.us");
    }

    private static void rejectsTicket(JSONObject data, long clock, boolean signedOut, AndroidGameIdentity.Problem expected) throws Exception {
        try {
            AndroidGameIdentity.LaunchSession result = AndroidGameIdentity.parseLaunchTicket(data, clock, signedOut);
            result.clear(); fail("An invalid or signed-out launch ticket was accepted");
        } catch (AndroidGameIdentity.Failure error) { assertEquals(expected, error.problem); }
    }

    @Test public void launchTicketExpiryLogoutAndSessionExpiryFailClosed() throws Exception {
        AndroidGameIdentity.LaunchSession result = AndroidGameIdentity.parseLaunchTicket(ticket(), NOW + 1, false);
        JSONObject nativeSession = new JSONObject(new String(result.sessionJson, java.nio.charset.StandardCharsets.UTF_8));
        assertEquals("play.universalgaming.us", result.server);
        assertFalse(nativeSession.has("session_expires_at"));
        assertFalse(nativeSession.has("created_at"));
        assertFalse(nativeSession.has("server"));
        result.clear();
        for (byte value : result.sessionJson) assertEquals(0, value);
        rejectsTicket(ticket(), NOW + 120, false, AndroidGameIdentity.Problem.EXPIRED);
        rejectsTicket(ticket(), NOW - 6, false, AndroidGameIdentity.Problem.EXPIRED);
        rejectsTicket(ticket(), NOW, true, AndroidGameIdentity.Problem.CANCELLED);
        rejectsTicket(ticket().put("session_expires_at", NOW + 60), NOW, false, AndroidGameIdentity.Problem.EXPIRED);
        rejectsTicket(ticket().put("expires_at", NOW + 121), NOW, false, AndroidGameIdentity.Problem.EXPIRED);
        rejectsTicket(ticket().put("server", "attacker.example"), NOW, false, AndroidGameIdentity.Problem.INVALID);
        rejectsTicket(ticket().put("user_type", "legacy"), NOW, false, AndroidGameIdentity.Problem.INVALID);
        rejectsTicket(ticket().put("xuid", 1234), NOW, false, AndroidGameIdentity.Problem.INVALID);
    }

    @Test public void sdkNetworkAndConfigurationErrorsHaveSanitizedAccurateStates() {
        assertEquals(AndroidGameIdentity.Problem.NETWORK, AndroidGameIdentity.sdkProblem(new MsalClientException("io_error", "fixture")));
        assertEquals(AndroidGameIdentity.Problem.NETWORK, AndroidGameIdentity.sdkProblem(new MsalClientException("network_not_available", "fixture")));
        assertEquals(AndroidGameIdentity.Problem.CONFIGURATION, AndroidGameIdentity.sdkProblem(new MsalClientException("redirect_uri_validation_error", "fixture")));
        assertEquals(AndroidGameIdentity.Problem.BROWSER, AndroidGameIdentity.sdkProblem(new MsalClientException("browser_not_installed", "fixture")));
        assertEquals(AndroidGameIdentity.Problem.EXPIRED, AndroidGameIdentity.sdkProblem(new MsalUiRequiredException("invalid_grant", "fixture")));
    }
}
