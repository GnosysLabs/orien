import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val play = System.getenv("ORIEN_ANDROID_PLAY") == "1"

// Notifications come through Firebase, set up by the project's
// google-services.json (from the Firebase console, beside this file).
// Without it the app builds and runs as before, with no notifications.
if (!play && file("google-services.json").exists()) {
    apply(plugin = "com.google.gms.google-services")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

// Orien's Android release key: kept outside the repo, in ~/.config/orien
// (ORIEN_ANDROID_KEYSTORE / ORIEN_ANDROID_KEYPASS point elsewhere). Every
// release must be signed with this same key, or phones refuse the update.
val releaseStore = file(System.getenv("ORIEN_ANDROID_KEYSTORE") ?: "${System.getProperty("user.home")}/.config/orien/android-release.p12")
val releasePass = file(System.getenv("ORIEN_ANDROID_KEYPASS") ?: "${System.getProperty("user.home")}/.config/orien/android-release.pass")

android {
    compileSdk = 36
    signingConfigs {
        if (!play && releaseStore.exists() && releasePass.exists()) {
            create("release") {
                storeFile = releaseStore
                storeType = "pkcs12"
                storePassword = releasePass.readText().trim()
                keyAlias = "orien"
                keyPassword = releasePass.readText().trim()
            }
        }
    }
    namespace = "network.orien.wallet"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = if (play) "network.orien.wallet.play" else "network.orien.wallet"
        manifestPlaceholders["appLabel"] = if (play) "Orien Wallet (Play)" else "@string/app_name"
        manifestPlaceholders["activityLabel"] = if (play) "Orien Wallet (Play)" else "@string/main_activity_title"
        buildConfigField("boolean", "PLAY_BUILD", play.toString())
        minSdk = 24
        targetSdk = 36
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
    }
    if (!play) {
        sourceSets.getByName("main").java.srcDir("src/direct/java")
        sourceSets.getByName("main").res.srcDir("src/direct/res")
        sourceSets.getByName("debug").manifest.srcFile("src/direct/AndroidManifest.xml")
        sourceSets.getByName("release").manifest.srcFile("src/direct/AndroidManifest.xml")
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {
                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            signingConfigs.findByName("release")?.let { signingConfig = it }
            isMinifyEnabled = true
            proguardFiles(
                *fileTree(".") { include("**/*.pro") }
                    .plus(getDefaultProguardFile("proguard-android-optimize.txt"))
                    .toList().toTypedArray()
            )
        }
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
    buildFeatures {
        buildConfig = true
    }
}

rust {
    rootDirRel = "../../../"
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    implementation("androidx.biometric:biometric:1.1.0")
    implementation(platform("com.google.firebase:firebase-bom:33.7.0"))
    implementation("com.google.firebase:firebase-messaging")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = "tauri.build.gradle.kts")