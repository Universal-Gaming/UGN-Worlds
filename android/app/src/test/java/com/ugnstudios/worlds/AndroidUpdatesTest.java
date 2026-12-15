package com.ugnstudios.worlds;

import org.junit.Test;
import java.util.HashMap;
import java.util.Map;
import static org.junit.Assert.*;

public final class AndroidUpdatesTest {
    private static Map<String, Object> manifest() {
        Map<String, Object> data = new HashMap<>();
        data.put("schema_version", 1);
        data.put("platform", "android-arm64-v8a");
        data.put("version", "0.1.0-preview.10");
        data.put("version_code", 10010);
        data.put("filename", "UGN-Worlds-Android-arm64-v8a.apk");
        String release = "https://github.com/Universal-Gaming/UGN-Launcher/releases/";
        String tag = "ugn-worlds-android-preview-10-20261215";
        data.put("release_url", release + "tag/" + tag);
        data.put("download_url", release + "download/" + tag + "/UGN-Worlds-Android-arm64-v8a.apk");
        data.put("sha256", "ed930a7d4cf8bb983596a696be1e81b251f40c7c69e26985844b597648628f22");
        data.put("bytes", 12345678);
        data.put("source_revision", "bc71cb6d40a50dfc771f8c91b190cedaab5922f6");
        data.put("source_url", "https://github.com/Universal-Gaming/UGN-Worlds/tree/bc71cb6d40a50dfc771f8c91b190cedaab5922f6");
        data.put("source_download_url", release + "download/" + tag + "/UGN-Worlds-Source-bc71cb6d40.zip");
        data.put("certificate_sha256", "fe5b4f66dd85fe87e30650b7f64f0a3a0267cdd5f14990004f8d60c992c332b2");
        return data;
    }

    private static void rejected(Map<String, Object> data) throws Exception {
        try {
            AndroidUpdates.validate(data, "0.1.0-preview.4", 10004);
            fail("Damaged release was offered");
        } catch (AndroidUpdates.InvalidMetadata expected) { }
    }

    @Test public void previewNumbersAndStableVersionsNeverOfferDowngrades() throws Exception {
        Map<String, Object> data = manifest();
        AndroidUpdates.Release release = AndroidUpdates.validate(data, "0.1.0-preview.4", 10004);
        assertNotNull(release);
        assertEquals("0.1.0-preview.10", release.version);
        assertEquals(data.get("download_url"), release.download);
        assertNull(AndroidUpdates.validate(data, "0.1.0-preview.10", 10010));
        assertNull(AndroidUpdates.validate(data, "0.1.0-preview.11", 10011));
        assertNull(AndroidUpdates.validate(data, "0.1.0", 20000));
        data.put("version", "0.1.0");
        data.put("version_code", 20000);
        data.put("release_url", "https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-android-v0.1.0");
        data.put("download_url", "https://github.com/Universal-Gaming/UGN-Launcher/releases/download/ugn-worlds-android-v0.1.0/UGN-Worlds-Android-arm64-v8a.apk");
        data.put("source_download_url", "https://github.com/Universal-Gaming/UGN-Launcher/releases/download/ugn-worlds-android-v0.1.0/UGN-Worlds-Source-bc71cb6d40.zip");
        assertNotNull(AndroidUpdates.validate(data, "0.1.0-preview.99", 10099));
    }

    @Test public void onlyOfficialMatchingCertificateAndCanonicalUrlsCanBeOffered() throws Exception {
        for (String field : new String[]{"download_url", "release_url", "source_url", "source_download_url"}) {
            for (String suffix : new String[]{"?redirect=elsewhere", "#fragment", "/extra"}) {
                Map<String, Object> data = manifest();
                data.put(field, data.get(field) + suffix);
                rejected(data);
            }
            Map<String, Object> data = manifest();
            data.put(field, ((String) data.get(field)).replace("https://github.com/", "https://github.com.evil.example/"));
            rejected(data);
        }
        for (Object certificate : new Object[]{"wrong", "0".repeat(64), 1}) {
            Map<String, Object> data = manifest();
            data.put("certificate_sha256", certificate);
            rejected(data);
        }
    }

    @Test public void malformedMetadataAndNonIncreasingAndroidVersionCodesAreRefused() throws Exception {
        Map<String, Object[]> bad = new HashMap<>();
        bad.put("schema_version", new Object[]{0, 2, "1", 1.0});
        bad.put("platform", new Object[]{"windows-x64", "android-x86_64"});
        bad.put("version", new Object[]{"0.1.0-preview.010", "0.1.0-rc.1", "0.1.0+build", "1"});
        bad.put("bytes", new Object[]{0, -1, 536870913L, "12345678", 1.5});
        bad.put("sha256", new Object[]{"0".repeat(64), "not a hash"});
        bad.put("source_revision", new Object[]{"0".repeat(40), "too short", "é".repeat(40)});
        bad.put("version_code", new Object[]{10004, 10003, 0, Integer.MAX_VALUE + 1L});
        for (Map.Entry<String, Object[]> field : bad.entrySet()) {
            for (Object value : field.getValue()) {
                Map<String, Object> data = manifest();
                data.put(field.getKey(), value);
                rejected(data);
            }
        }
        Map<String, Object> missing = manifest();
        missing.remove("source_download_url");
        rejected(missing);
    }
}
