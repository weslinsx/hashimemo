plugins {
    id("com.android.application")
}

android {
    namespace = "com.wlx.hashimemo"
    compileSdk {
        version = release(37)
    }

    defaultConfig {
        applicationId = "com.wlx.hashimemo"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.2.0"
        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    buildTypes {
        release {
            optimization {
                enable = false
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].jniLibs.srcDirs("src/main/jniLibs")
}
