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
