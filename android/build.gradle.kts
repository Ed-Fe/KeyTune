// O Kotlin vem embutido no plugin do Android desde o AGP 9: não se aplica o kotlin-android.
plugins {
    alias(libs.plugins.android.application) apply false
}
