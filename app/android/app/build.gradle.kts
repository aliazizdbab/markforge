import java.io.File

plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

android {
    namespace = "com.aliazizdbab.markforge"
    compileSdk = maxOf(flutter.compileSdkVersion, 36)
    ndkVersion = flutter.ndkVersion

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "com.aliazizdbab.markforge"
        minSdk = maxOf(flutter.minSdkVersion, 24)
        targetSdk = 35
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    signingConfigs {
        create("release") {
            val ksPath = System.getenv("MARKFORGE_KEYSTORE_PATH")
            if (!ksPath.isNullOrBlank()) {
                val ksFile = File(ksPath)
                storeFile = if (ksFile.isAbsolute) ksFile else file(ksPath)
                storePassword = System.getenv("MARKFORGE_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("MARKFORGE_KEY_ALIAS")
                keyPassword = System.getenv("MARKFORGE_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            val ksPath = System.getenv("MARKFORGE_KEYSTORE_PATH")
            signingConfig = if (!ksPath.isNullOrBlank()) {
                signingConfigs.getByName("release")
            } else {
                signingConfigs.getByName("debug")
            }
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

dependencies {
    implementation("com.github.adaptech-cz.Tesseract4Android:tesseract4android:4.7.0")
}

flutter {
    source = "../.."
}
