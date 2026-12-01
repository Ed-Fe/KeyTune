import java.io.File

plugins {
    alias(libs.plugins.android.application)
}

// A versão do app é a mesma do Windows (APP_VERSION em src/player/constants.py), para o
// atualizador comparar com as releases do GitHub, que os dois apps dividem. O workflow de
// release pode trocar as duas com -Pkeytune.versionName=2.7.0-alpha.12 -Pkeytune.versionCode=12.
val appVersionName: String = providers.gradleProperty("keytune.versionName").orNull
    ?: Regex("""(?m)^APP_VERSION = "([^"]+)"$""")
        .find(rootProject.file("../src/player/constants.py").readText())
        ?.groupValues?.get(1)
    ?: "0.0.0"
val appVersionCode: Int = providers.gradleProperty("keytune.versionCode").orNull?.toIntOrNull() ?: 1
// O repositório das atualizações; as mesmas variáveis do Windows apontam para outro, para testes.
val updateOwner: String = providers.environmentVariable("MEDIA_PLAYER_UPDATE_REPOSITORY_OWNER").orNull?.trim()?.ifEmpty { null } ?: "ed-fe"
val updateName: String = providers.environmentVariable("MEDIA_PLAYER_UPDATE_REPOSITORY_NAME").orNull?.trim()?.ifEmpty { null } ?: "KeyTune"

android {
    namespace = "io.github.edfe.keytune"
    compileSdk = 36

    defaultConfig {
        applicationId = "io.github.edfe.keytune"
        minSdk = 26
        targetSdk = 36
        versionCode = appVersionCode
        versionName = appVersionName
        buildConfigField("String", "UPDATE_REPOSITORY_OWNER", "\"$updateOwner\"")
        buildConfigField("String", "UPDATE_REPOSITORY_NAME", "\"$updateName\"")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    signingConfigs {
        // A chave de testes do repositório (signing/debug.keystore). Sem ela, cada máquina do
        // GitHub cria uma chave nova e o Android recusa instalar um APK por cima do outro.
        getByName("debug") {
            storeFile = rootProject.file("signing/debug.keystore")
            storePassword = "android"
            keyAlias = "androiddebugkey"
            keyPassword = "android"
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
        // A NewPipeExtractor usa APIs do Java (java.nio, java.time) que o Android só tem do 13
        // em diante; o desugaring as traz para o Android 8.
        isCoreLibraryDesugaringEnabled = true
    }

    buildFeatures {
        viewBinding = true
        buildConfig = true
    }

    androidResources {
        // Só os idiomas que o app traduz: português (padrão), inglês e espanhol.
        localeFilters += listOf("pt", "en", "es")
        // Deixa escolher o idioma do app nos ajustes do Android 13+ (a pasta values/ é pt-BR).
        generateLocaleConfig = true
    }

    lint {
        abortOnError = true
        checkDependencies = false
        // A pasta values/ é o português (a língua de origem do KeyTune); as outras vêm dos .po.
        disable += setOf("MissingTranslation")
        // A checagem de observers do androidx.fragment segue cada chamada de método da tela
        // sem guardar o que já viu, e nas telas de lista do KeyTune (linhas com lambdas que
        // refazem a lista) ela não termina: o lint passava de 40 minutos. As três checagens
        // dela são sobre LiveData (o app não usa), menus (não usa addMenuProvider) e o
        // botão voltar, cujos dois usos já seguem a regra (onCreate e viewLifecycleOwner).
        disable += setOf("FragmentLiveDataObserve", "FragmentBackPressedCallback", "FragmentAddMenuProvider")
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
    }
}

/**
 * Põe no APK o manual e o histórico de mudanças do Android (android/docs) e os créditos do
 * KeyTune para Windows (a pasta docs da raiz), que Preferências, Geral, Sobre mostram como na
 * Ajuda do Windows. O histórico vai inteiro, com as notas da próxima versão (unreleased), que
 * aparecem primeiro, como no Windows.
 */
abstract class CopyKeyTuneDocs : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.NAME_ONLY)
    abstract val changelog: ConfigurableFileCollection

    @get:InputFiles
    @get:PathSensitive(PathSensitivity.NAME_ONLY)
    abstract val credits: ConfigurableFileCollection

    @get:InputFiles
    @get:PathSensitive(PathSensitivity.NAME_ONLY)
    abstract val manual: ConfigurableFileCollection

    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    @TaskAction
    fun copy() {
        val out = outputDir.get().asFile
        out.deleteRecursively()
        for ((folder, files) in listOf("changelog" to changelog, "credits" to credits, "manual" to manual)) {
            val dir = File(out, folder).apply { mkdirs() }
            for (file in files.files) file.copyTo(File(dir, file.name), overwrite = true)
        }
    }
}

val copyKeyTuneDocs = tasks.register<CopyKeyTuneDocs>("copyKeyTuneDocs") {
    changelog.from(fileTree(rootProject.file("docs/changelog")) { include("*.md") })
    credits.from(fileTree(rootProject.file("../docs")) { include("credits*.md") })
    manual.from(fileTree(rootProject.file("docs")) { include("manual.md", "manual.*.md") })
}

androidComponents {
    onVariants { variant ->
        variant.sources.assets?.addGeneratedSourceDirectory(copyKeyTuneDocs, CopyKeyTuneDocs::outputDir)
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.appcompat)
    implementation(libs.androidx.recyclerview)
    implementation(libs.androidx.activity.ktx)
    implementation(libs.androidx.fragment.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.material)
    implementation(libs.media3.exoplayer)
    implementation(libs.media3.exoplayer.hls)
    implementation(libs.media3.session)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.newpipe.extractor)
    // As tags dos arquivos (o Ctrl+I do Windows, que lá usa a mutagen).
    implementation(libs.jaudiotagger)

    coreLibraryDesugaring(libs.desugar.jdk.libs.nio)

    testImplementation(libs.junit)

    androidTestImplementation(libs.androidx.test.core)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.junit)
}
