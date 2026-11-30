# O Media3 e o AndroidX trazem as próprias regras.

# A NewPipeExtractor roda o JavaScript do YouTube com o Rhino, que é carregado por reflexão.
-keep class org.mozilla.javascript.** { *; }
-keep class org.mozilla.classfile.ClassFileWriter
-dontwarn org.mozilla.javascript.tools.**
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
