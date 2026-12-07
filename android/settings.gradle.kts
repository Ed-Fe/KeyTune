pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
        // A NewPipeExtractor (busca e áudio do KeyTube) só é publicada no JitPack.
        maven("https://jitpack.io") {
            content { includeGroupByRegex("(?i)com\\.github\\.teamnewpipe(\\..*)?") }
        }
    }
}

rootProject.name = "KeyTune"
include(":app")


// Checkout with git submodule update --init. Using source keeps the audited fork commit
// and all of its native payloads pinned without a second artifact repository.
includeBuild("vendor/youtubedl-android-next") {
    dependencySubstitution {
        substitute(module("io.github.edfe.ytdlp:resolver")).using(project(":main-lib"))
        substitute(module("io.github.edfe.ytdlp:natives-x86_64")).using(project(":natives-x86_64"))
    }
}
