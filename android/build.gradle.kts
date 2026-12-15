plugins {
    id("com.android.application") version "8.13.2" apply false
}

providers.environmentVariable("UGN_ANDROID_BUILD_ROOT").orNull?.let { location ->
    allprojects { layout.buildDirectory.set(file(location).resolve(project.name)) }
}
