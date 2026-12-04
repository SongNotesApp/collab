import java.util.Properties

plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

// Release signing, in this order: android/key.properties (storeFile, storePassword, keyAlias, keyPassword), or the
// SONGNOTES_ANDROID_KEYSTORE, SONGNOTES_ANDROID_KEYSTORE_PASSWORD, SONGNOTES_ANDROID_KEY_ALIAS and
// SONGNOTES_ANDROID_KEY_PASSWORD environment variables. Neither is ever in git. With neither, a release build is
// signed with the debug key and is only good for local testing (scripts/dist-android.sh says which one it used).
val keyProps = Properties().apply {
    val f = rootProject.file("key.properties")
    if (f.exists()) {
        f.inputStream().use { load(it) }
    } else if (System.getenv("SONGNOTES_ANDROID_KEYSTORE") != null) {
        setProperty("storeFile", System.getenv("SONGNOTES_ANDROID_KEYSTORE"))
        setProperty("storePassword", System.getenv("SONGNOTES_ANDROID_KEYSTORE_PASSWORD") ?: "")
        setProperty("keyAlias", System.getenv("SONGNOTES_ANDROID_KEY_ALIAS") ?: "upload")
        setProperty("keyPassword", System.getenv("SONGNOTES_ANDROID_KEY_PASSWORD") ?: "")
    }
}

android {
    namespace = "app.songnotes.collab"
    compileSdk = flutter.compileSdkVersion
    ndkVersion = flutter.ndkVersion

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "app.songnotes.collab"
        minSdk = 26 // cpal's AAudio host needs API 26 (libaaudio is not in the NDK sysroot below it)
        targetSdk = flutter.targetSdkVersion
        // versionCode and versionName come from version: in pubspec.yaml (Flutter adds 1000 * ABI when splitting).
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    signingConfigs {
        if (keyProps.containsKey("storeFile")) {
            create("release") {
                storeFile = rootProject.file(keyProps.getProperty("storeFile"))
                storePassword = keyProps.getProperty("storePassword")
                keyAlias = keyProps.getProperty("keyAlias")
                keyPassword = keyProps.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}
