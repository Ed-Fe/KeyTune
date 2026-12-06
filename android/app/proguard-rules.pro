# O Media3 e o AndroidX trazem as próprias regras.

# A NewPipeExtractor roda o JavaScript do YouTube com o Rhino, que é carregado por reflexão.
-keep class org.mozilla.javascript.** { *; }
-keep class org.mozilla.classfile.ClassFileWriter
-dontwarn org.mozilla.javascript.tools.**

# A jaudiotagger cria os quadros das tags (ID3, MP4, Vorbis) por reflexão, pelo nome da classe.
-keep class org.jaudiotagger.** { *; }
# As partes de imagem dela usam o java.awt e o javax.imageio, que o Android não tem; o app
# grava e lê a capa como bytes, sem passar por elas.
-dontwarn java.awt.**
-dontwarn javax.imageio.**
-dontwarn javax.swing.**

# O otimizador do Rhino gera bytecode da JVM e liga chamadas pelo jdk.dynalink, que não existe
# no Android. No Android o Rhino só interpreta, então esse caminho nunca roda.
-dontwarn jdk.dynalink.**

# A NewPipeExtractor monta os serviços e os extratores pelo nome e lê respostas do YouTube
# que mudam sem aviso; um erro de R8 ali só apareceria no celular, então ela fica inteira.
-keep class org.schabi.newpipe.extractor.** { *; }

# Classes que a NewPipeExtractor e o Rhino citam, mas que o Android não tem e que eles só
# usam quando existem (javax.script, java.beans, anotações de compilação).
-dontwarn javax.script.**
-dontwarn java.beans.**
-dontwarn javax.annotation.**
-dontwarn org.jetbrains.annotations.**
-dontwarn com.google.errorprone.annotations.**

# Statically named JNI entry points for the isolated portable view worker.
-keep class io.github.edfe.keytune.plugins.exec.PortablePluginViewNative {
    public static native byte[] evaluateView(byte[], byte[]);
}
