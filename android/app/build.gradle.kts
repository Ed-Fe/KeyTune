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

// A chave das versões publicadas nunca fica no repositório. O workflow de release decodifica
// o secret KEYTUNE_ANDROID_KEYSTORE_BASE64 num arquivo temporário e passa o caminho e as
// senhas nestas variáveis. Sem elas, a compilação de release para (ver o fim do arquivo).
fun releaseSigning(name: String): String? = providers.environmentVariable(name).orNull?.ifEmpty { null }
val releaseKeystore: String? = releaseSigning("KEYTUNE_ANDROID_KEYSTORE_FILE")
val releaseKeystorePassword: String? = releaseSigning("KEYTUNE_ANDROID_KEYSTORE_PASSWORD")
val releaseKeyAlias: String? = releaseSigning("KEYTUNE_ANDROID_KEY_ALIAS")
val releaseKeyPassword: String? = releaseSigning("KEYTUNE_ANDROID_KEY_PASSWORD")
val missingReleaseSigning: List<String> = listOf(
    "KEYTUNE_ANDROID_KEYSTORE_FILE" to releaseKeystore,
    "KEYTUNE_ANDROID_KEYSTORE_PASSWORD" to releaseKeystorePassword,
    "KEYTUNE_ANDROID_KEY_ALIAS" to releaseKeyAlias,
    "KEYTUNE_ANDROID_KEY_PASSWORD" to releaseKeyPassword,
).filter { it.second == null }.map { it.first }

android {
    namespace = "io.github.edfe.keytune"
    compileSdk = 37

    // Fixture-only isolated JavaScript demo. r28 generates 16 KB-compatible ELF segments.
    ndkVersion = "28.2.13676358"
    externalNativeBuild {
        cmake {
            path = file("src/main/cpp/portable_demo/CMakeLists.txt")
            version = "3.22.1"
        }
    }

    defaultConfig {
        applicationId = "io.github.edfe.keytune"
        minSdk = 26
        targetSdk = 36
        versionCode = appVersionCode
        versionName = appVersionName
        buildConfigField("String", "UPDATE_REPOSITORY_OWNER", "\"$updateOwner\"")
        buildConfigField("String", "UPDATE_REPOSITORY_NAME", "\"$updateName\"")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        // FFmpegKit supports these ABIs; do not create a misleading 32-bit APK via yt-dlp's payload.
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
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
        if (missingReleaseSigning.isEmpty()) {
            create("release") {
                storeFile = file(releaseKeystore!!)
                storePassword = releaseKeystorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
            }
        }
    }

    buildTypes {
        release {
            // Nunca a chave de testes: sem a de release, o APK não é gerado.
            signingConfig = signingConfigs.findByName("release")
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

    packaging {
        // Python is an executable in nativeLibraryDir, not a JNI library loaded from inside the APK.
        jniLibs.useLegacyPackaging = true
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
    implementation("io.github.edfe.ytdlp:resolver")
    runtimeOnly("io.github.edfe.ytdlp:natives-x86_64")

    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.appcompat)
    implementation(libs.androidx.recyclerview)
    implementation(libs.androidx.activity.ktx)
    implementation(libs.androidx.fragment.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    // O login do YouTube: tira o cabeçalho que denuncia o navegador embutido ao Google.
    implementation(libs.androidx.webkit)
    implementation(libs.material)
    implementation(libs.media3.exoplayer)
    implementation(libs.media3.exoplayer.hls)
    implementation(libs.media3.datasource.okhttp)
    // O índice do cache das músicas do KeyTube (StreamCache).
    implementation(libs.media3.database)
    implementation(libs.media3.session)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.newpipe.extractor)
    implementation(libs.ffmpeg.kit)
    // As tags dos arquivos (o Ctrl+I do Windows, que lá usa a mutagen).
    implementation(libs.jaudiotagger)

    coreLibraryDesugaring(libs.desugar.jdk.libs.nio)

    testImplementation(libs.junit)
    // O org.json de verdade nos testes: o do android.jar só devolve valores vazios.
    testImplementation(libs.json)

    androidTestImplementation(libs.androidx.test.core)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.junit)
}

// Um APK de release sem a chave de release sairia sem assinatura (ou, por engano, com a de
// testes). A tarefa que monta o APK falha antes, dizendo o que falta.
tasks.configureEach {
    if (name == "packageRelease" || name == "packageReleaseBundle" || name == "signReleaseBundle") {
        // Uma cópia local, para a ação não guardar o script inteiro.
        val releaseSigningGaps = missingReleaseSigning.toList()
        doFirst {
            if (releaseSigningGaps.isNotEmpty()) {
                throw GradleException(
                    "A compilação de release precisa da chave de release do KeyTune. Faltam: " +
                        releaseSigningGaps.joinToString(", ") +
                        ". No GitHub, elas vêm dos secrets KEYTUNE_ANDROID_* (ver docs/releases.md).",
                )
            }
        }
    }
}
