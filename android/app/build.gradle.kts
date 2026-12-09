// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.ksp)
    alias(libs.plugins.hilt)
    alias(libs.plugins.ktlint)
    alias(libs.plugins.detekt)
    alias(libs.plugins.baselineprofile)
    alias(libs.plugins.kover)
}

android {
    namespace = "app.questhold"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    buildToolsVersion = "37.0.0"

    defaultConfig {
        applicationId = "app.questhold"
        minSdk = 26
        targetSdk = 37
        // CI passes -PversionCode/-PversionName (nightly: run number, release: from the tag).
        versionCode = providers.gradleProperty("versionCode").orNull?.toInt() ?: 1
        versionName = providers.gradleProperty("versionName").orNull ?: "0.1.0-dev"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"

        // Languages for the in-app picker: English plus every values-<lang> folder with strings.
        val languages =
            listOf("en") +
                file("src/main/res")
                    .listFiles { dir -> dir.name.startsWith("values-") && dir.resolve("strings.xml").isFile }
                    .orEmpty()
                    .map { it.name.removePrefix("values-").replace("-r", "-") }
                    .sorted()
        // GitHub repository of the in-app updater; forks set -PupdateRepo=owner/repo.
        buildConfigField(
            "String",
            "UPDATE_REPO",
            "\"${providers.gradleProperty("updateRepo").orNull ?: "Ninso112/Questhold"}\"",
        )
        buildConfigField("String[]", "LANGUAGES", languages.joinToString(prefix = "{", postfix = "}") { "\"$it\"" })

        // Firebase (push) from app/google-services.json when present (never committed, CI writes it
        // from a secret). Without it the fields stay empty and the app polls instead.
        val firebase = firebaseConfig(file("google-services.json"), "app.questhold")
        listOf("APP_ID", "API_KEY", "PROJECT_ID", "SENDER_ID").forEach { key ->
            buildConfigField("String", "FIREBASE_$key", "\"${firebase[key].orEmpty()}\"")
        }
    }

    androidResources {
        generateLocaleConfig = true
    }

    // The language is chosen in the app (also for notifications): every bundle needs all of them.
    bundle {
        language { enableSplit = false }
    }

    // Release signing comes from the environment (CI secrets, see docs/ci.md); without it the APK is unsigned.
    val keystore = providers.environmentVariable("ANDROID_KEYSTORE_PATH").orNull
    signingConfigs {
        if (keystore != null) {
            create("release") {
                storeFile = file(keystore)
                storePassword = providers.environmentVariable("ANDROID_KEYSTORE_PASSWORD").get()
                keyAlias = providers.environmentVariable("ANDROID_KEY_ALIAS").get()
                keyPassword = providers.environmentVariable("ANDROID_KEY_PASSWORD").get()
            }
        }
    }

    buildTypes {
        debug {
            // Debug builds carry another signature: updates from GitHub could not be installed.
            buildConfigField("boolean", "UPDATES_ENABLED", "false")
        }
        release {
            buildConfigField("boolean", "UPDATES_ENABLED", "true")
            signingConfig = signingConfigs.findByName("release")
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
        unitTests.isIncludeAndroidResources = true // Robolectric (screenshots)
        unitTests.all { test ->
            // -Pquesthold.liveTest: also run the test against the real GitHub release.
            if (providers.gradleProperty("questhold.liveTest").isPresent) {
                test.systemProperty("questhold.liveTest", "true")
            }
            // -Pquesthold.screenshots: record the README screenshots into docs/screenshots.
            if (providers.gradleProperty("questhold.screenshots").isPresent) {
                test.systemProperty("roborazzi.test.record", "true")
            } else {
                test.exclude("**/ScreenshotTest*")
            }
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    lint {
        warningsAsErrors = true
        abortOnError = true
        // Dependency updates are handled by Dependabot, not by lint.
        disable += setOf("GradleDependency", "AndroidGradlePluginVersion", "NewerVersionAvailable")
    }
}

kotlin {
    jvmToolchain(21)
}

detekt {
    buildUponDefaultConfig = true
    config.setFrom(rootProject.file("config/detekt/detekt.yml"))
}

composeCompiler {
    stabilityConfigurationFiles.add(layout.projectDirectory.file("compose-stability.conf"))
    // -Pquesthold.composeReports: write the compiler's stability reports to build/compose-reports.
    if (providers.gradleProperty("questhold.composeReports").isPresent) {
        reportsDestination.set(layout.buildDirectory.dir("compose-reports"))
    }
}

dependencies {
    // Baseline Profile (audit AP4): generated by :baselineprofile on the CI emulator.
    implementation(libs.androidx.profileinstaller)
    baselineProfile(project(":baselineprofile"))
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.navigation3)
    implementation(libs.androidx.appcompat)
    implementation(libs.androidx.navigation3.runtime)
    implementation(libs.androidx.navigation3.ui)
    implementation(libs.androidx.datastore.preferences)
    implementation(libs.hilt.android)
    ksp(libs.hilt.compiler)
    ksp(libs.kotlin.metadata.jvm)
    implementation(libs.hilt.lifecycle.viewmodel.compose)
    implementation(libs.androidx.room.runtime)
    implementation(libs.androidx.room.ktx)
    ksp(libs.androidx.room.compiler)
    implementation(libs.androidx.work.runtime)
    implementation(libs.hilt.work)
    ksp(libs.hilt.androidx.compiler)
    implementation(platform(libs.firebase.bom))
    implementation(libs.firebase.messaging)
    implementation(libs.retrofit)
    implementation(libs.retrofit.kotlinx.serialization)
    implementation(libs.okhttp)
    implementation(libs.kotlinx.serialization.json)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.material3)
    implementation(libs.compose.ui)
    implementation(libs.compose.ui.tooling.preview)
    debugImplementation(libs.compose.ui.tooling)

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.okhttp.mockwebserver)
    testImplementation(platform(libs.compose.bom))
    testImplementation(libs.compose.ui.test.junit4)
    testImplementation(libs.robolectric)
    testImplementation(libs.roborazzi)
    testImplementation(libs.roborazzi.compose)
    testImplementation(libs.hilt.android.testing)
    testImplementation(libs.androidx.work.testing)
    kspTest(libs.hilt.compiler)
    kspTest(libs.kotlin.metadata.jvm)

    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.compose.ui.test.junit4)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.junit)
    debugImplementation(libs.compose.ui.test.manifest)
}

/** Reads the values the app needs from a google-services.json, without the Google services plugin. */
@Suppress("UNCHECKED_CAST")
fun firebaseConfig(
    file: File,
    packageName: String,
): Map<String, String> {
    if (!file.isFile) return emptyMap()
    val root = groovy.json.JsonSlurper().parse(file) as Map<String, Any?>
    val project = root["project_info"] as Map<String, Any?>
    val client =
        (root["client"] as List<Map<String, Any?>>).firstOrNull {
            val info = it["client_info"] as Map<String, Any?>
            (info["android_client_info"] as Map<String, Any?>)["package_name"] == packageName
        } ?: return emptyMap()
    val apiKey = (client["api_key"] as List<Map<String, Any?>>).first()["current_key"] as String
    return mapOf(
        "APP_ID" to (client["client_info"] as Map<String, Any?>)["mobilesdk_app_id"] as String,
        "API_KEY" to apiKey,
        "PROJECT_ID" to project["project_id"] as String,
        "SENDER_ID" to project["project_number"] as String,
    )
}

// Coverage of the unit tests (no threshold; the numbers go into the audit). Generated code is left out.
kover {
    reports {
        filters {
            excludes {
                classes(
                    "*Hilt_*",
                    "*_HiltModules*",
                    "*_Factory*",
                    "*_MembersInjector",
                    "*_Impl*",
                    "*.BuildConfig",
                    "*ComposableSingletons*",
                    "dagger.hilt.*",
                    "hilt_aggregated_deps.*",
                )
                annotatedBy("dagger.Module", "androidx.compose.ui.tooling.preview.Preview")
            }
        }
    }
}
