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
