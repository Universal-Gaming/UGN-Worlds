package com.ugnstudios.worlds;

import org.json.JSONObject;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

import static org.junit.Assert.*;

public final class ResourceArchiveTest {
    @Rule public TemporaryFolder temporary = new TemporaryFolder();

    private static byte[] text(String value) { return value.getBytes(StandardCharsets.UTF_8); }

    private static byte[] zipped(Map<String, byte[]> files) throws IOException {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        try (ZipOutputStream zip = new ZipOutputStream(bytes)) {
            for (Map.Entry<String, byte[]> item : files.entrySet()) {
                zip.putNextEntry(new ZipEntry(item.getKey()));
                zip.write(item.getValue());
                zip.closeEntry();
            }
        }
        return bytes.toByteArray();
    }

    private static String sha(byte[] bytes) throws Exception {
        StringBuilder result = new StringBuilder();
        for (byte b : MessageDigest.getInstance("SHA-256").digest(bytes)) result.append(String.format("%02x", b & 255));
        return result.toString();
    }

    // Synthetic data exercises import publication, not real licensed assets or gameplay.
    private static Map<String, byte[]> fixture() throws Exception {
        Map<String, byte[]> files = new LinkedHashMap<>();
        for (String name : ResourceArchive.CORE) files.put("26.3/" + name, text("{}"));
        JSONObject header = new JSONObject().put("schema", 7).put("minecraft", "26.3")
            .put("client_sha256", "4508d006323f24fa02876310c192d739af56516eb259000ac50f0909a68c9a2d")
            .put("server_sha256", "a362163eec5d1612d520772bc16e5b39c09e3b234fdc045f56bf544284ee8ae6")
            .put("facts_sha256", sha(text("{}"))).put("block_tags_sha256", sha(text("{}")))
            .put("model_states_sha256", sha(text("{}"))).put("collision_sha256", sha(text("{}")));
        for (String category : new String[] {"health_files_sha256", "motion_files_sha256", "render_files_sha256"})
            header.put(category, new JSONObject().put("attributes.json", sha(text("{}"))));
        files.put("26.3/horizon-resources.json", text(header.toString()));
        files.put("26.3/horizon-prepare.json", text("{\"output_version\":5}"));
        for (String path : new String[] {"assets/minecraft/font/unifont.zip", "assets/pack.mcmeta", "assets/minecraft/sounds.json", "assets/minecraft/resourcepacks/programmer_art.zip", "assets/minecraft/resourcepacks/high_contrast.zip", "assets/minecraft/textures/gui/title/background/panorama_overlay.png"})
            files.put("26.3/" + path, text("fixture"));
        for (int face = 0; face < 6; face++) {
            ByteBuffer png = ByteBuffer.allocate(24);
            png.putLong(0x89504e470d0a1a0aL).putInt(13).putInt(0x49484452).putInt(2).putInt(2);
            files.put("26.3/assets/minecraft/textures/gui/title/background/panorama_" + face + ".png", png.array());
        }
        return files;
    }

    @Test public void damagedReplacementPreservesExistingImportedResources() throws Exception {
        File home = temporary.newFolder("private-files");
        Map<String, byte[]> original = fixture();
        ResourceArchive.install(new ByteArrayInputStream(zipped(original)), home, (files, bytes) -> {});
        File facts = new File(ResourceArchive.resources(home), "facts.json");
        assertArrayEquals(text("{}"), Files.readAllBytes(facts.toPath()));
        assertTrue(ResourceArchive.ready(home));
        original.put("26.3/facts.json", text("changed content"));
        try {
            ResourceArchive.install(new ByteArrayInputStream(zipped(original)), home, (files, bytes) -> {});
            fail("A changed resource passed its recorded checksum");
        } catch (IOException expected) { }
        assertTrue(ResourceArchive.ready(home));
        assertArrayEquals(text("{}"), Files.readAllBytes(facts.toPath()));
    }

    @Test public void traversalPrivateDataAndAmbiguousZipPathsAreRefusedBeforePublication() throws Exception {
        for (String path : new String[] {"../outside.json", "/absolute.json", "26.3/accounts.json", "26.3/.secrets.json", "26.3/client.jar", "26.3/horizon-data.bin", "26.3/"}) {
            File stage = temporary.newFolder();
            Map<String, byte[]> files = new LinkedHashMap<>();
            files.put(path, text("private marker"));
            try {
                ResourceArchive.extract(new ByteArrayInputStream(zipped(files)), stage, (count, bytes) -> {});
                fail("An unsafe archive path was accepted: " + path);
            } catch (IOException expected) { }
            assertEquals(0, stage.list().length);
        }
        File stage = temporary.newFolder();
        Map<String, byte[]> duplicate = new LinkedHashMap<>();
        duplicate.put("assets/Foo.txt", text("first"));
        duplicate.put("assets/foo.txt", text("second"));
        try {
            ResourceArchive.extract(new ByteArrayInputStream(zipped(duplicate)), stage, (count, bytes) -> {});
            fail("Case-ambiguous resource paths were accepted");
        } catch (IOException expected) { }
        assertFalse(new File(temporary.getRoot(), "outside.json").exists());
    }

    @Test public void interruptedImportRestoresValidatedPredecessorAndPreservesWorlds() throws Exception {
        File home = temporary.newFolder("interrupted-files");
        ResourceArchive.install(new ByteArrayInputStream(zipped(fixture())), home, (files, bytes) -> {});
        File worlds = new File(home, "game/saves/private-world");
        assertTrue(worlds.mkdirs());
        File saved = new File(worlds, "player-data.marker");
        Files.write(saved.toPath(), text("preserve this world"));
        File resources = new File(home, "resources");
        File predecessor = new File(resources, ".previous-11111111-1111-4111-8111-111111111111");
        Files.move(ResourceArchive.resources(home).toPath(), predecessor.toPath());
        File partial = new File(resources, ".import-22222222-2222-4222-8222-222222222222");
        assertTrue(partial.mkdir());
        Files.write(new File(partial, "partial.data").toPath(), text("unfinished"));
        ResourceArchive.recover(home);
        assertTrue(ResourceArchive.ready(home));
        assertFalse(predecessor.exists());
        assertFalse(partial.exists());
        assertArrayEquals(text("preserve this world"), Files.readAllBytes(saved.toPath()));
    }
}
