// O Kotlin vem embutido no plugin do Android desde o AGP 9: não se aplica o kotlin-android.
plugins {
    alias(libs.plugins.android.application) apply false
    // O Kotlin embutido no AGP usa a mesma versão dos metadados do fork do yt-dlp.
    alias(libs.plugins.kotlin.jvm) apply false
}
