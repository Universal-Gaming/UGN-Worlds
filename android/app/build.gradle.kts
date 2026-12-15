plugins { id("com.android.application") }

dependencies {
    implementation("com.microsoft.identity.client:msal:8.7.1") {
        // The pinned SDK only reaches this Surface Duo-specific optional helper
        // behind its Microsoft display feature gate. It has no distributable license.
        exclude(group = "com.microsoft.device.display", module = "display-mask")
    }
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
}

dependencyLocking { lockAllConfigurations() }

val ugnVersion = rootProject.file("../packaging/ugn-worlds-version.txt").readText().trim()
val ugnAbi = providers.gradleProperty("ugnAndroidAbi").getOrElse("arm64-v8a")
check(ugnAbi in setOf("arm64-v8a", "x86_64")) { "Unsupported native Android ABI" }
val preview = Regex("0\\.1\\.0-preview\\.(\\d+)").matchEntire(ugnVersion)
    ?: error("An explicit UGN Android versionCode mapping is required for this release version")

android {
    namespace = "com.ugnstudios.worlds"
    compileSdk = 36
    buildToolsVersion = "35.0.0"
    ndkVersion = "28.2.13676358"
    defaultConfig {
        applicationId = "com.ugnstudios.worlds"
        minSdk = 26
        targetSdk = 36
        versionCode = 10000 + preview.groupValues[1].toInt()
        versionName = ugnVersion
        ndk { abiFilters += ugnAbi }
        buildConfigField("String", "UGN_VERSION", "\"$ugnVersion\"")
    }
    buildFeatures { buildConfig = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    packaging { jniLibs { useLegacyPackaging = false } }
    buildTypes {
        getByName("release") {
            isMinifyEnabled = false
            isShrinkResources = false
        }
    }
}

tasks.register("verifyNativeRuntime") {
    doLast {
        val library = file("src/main/jniLibs/$ugnAbi/libugn_worlds.so")
        check(library.isFile) { "Build the actual UGN native $ugnAbi game library before packaging an APK." }
        val header = library.inputStream().use { it.readNBytes(20) }
        check(header.size == 20 && header[0] == 0x7f.toByte() && header[1] == 'E'.code.toByte() && header[2] == 'L'.code.toByte() && header[3] == 'F'.code.toByte()) {
            "Native runtime is not an ELF shared library: $library"
        }
        val machine = (header[18].toInt() and 255) or ((header[19].toInt() and 255) shl 8)
        check(header[4].toInt() == 2 && header[16].toInt() == 3 && machine == if (ugnAbi == "arm64-v8a") 183 else 62) {
            "Native runtime does not match the requested 64-bit Android shared-library ABI"
        }
    }
}
tasks.matching { it.name in setOf("packageRelease", "packageDebug", "bundleRelease", "bundleDebug") }
    .configureEach { dependsOn("verifyNativeRuntime") }

tasks.register("writeAndroidLicenseInputs") {
    doLast {
        val inputs = configurations.getByName("releaseRuntimeClasspath")
            .resolvedConfiguration.resolvedArtifacts.map { item ->
                val coordinate = item.moduleVersion.id
                val cache = gradle.gradleUserHomeDir.resolve("caches/modules-2/files-2.1/${coordinate.group}/${coordinate.name}/${coordinate.version}")
                val pom = cache.takeIf { it.isDirectory }?.walkTopDown()?.maxDepth(2)
                    ?.firstOrNull { it.isFile && it.name == "${coordinate.name}-${coordinate.version}.pom" }
                mapOf("group" to coordinate.group, "artifact" to coordinate.name,
                    "version" to coordinate.version, "type" to item.type,
                    "file" to item.file.absolutePath, "pom" to pom?.absolutePath)
            }.sortedBy { "${it["group"]}:${it["artifact"]}:${it["version"]}" }
        val destination = rootProject.file("../.local/ugn-auth/android-maven-license-inputs.json")
        destination.parentFile.mkdirs()
        destination.writeText(groovy.json.JsonOutput.prettyPrint(groovy.json.JsonOutput.toJson(inputs)) + "\n")
        println("Recorded ${inputs.size} resolved Android dependency license inputs in the private build cache.")
    }
}
