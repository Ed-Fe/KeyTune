# O Media3 e o AndroidX trazem as próprias regras.

# A NewPipeExtractor roda o JavaScript do YouTube com o Rhino, que é carregado por reflexão.
-keep class org.mozilla.javascript.** { *; }
-keep class org.mozilla.classfile.ClassFileWriter
-dontwarn org.mozilla.javascript.tools.**
