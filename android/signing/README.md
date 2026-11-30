# Chave dos APKs de teste

`debug.keystore` assina só os APKs de teste (debug). Ela fica no repositório de propósito:
assim todo APK do GitHub Actions sai com a mesma assinatura e instala por cima do anterior.
A senha é a padrão do Android para chaves de teste (`android`), então não é segredo.

Ela não serve para uma versão publicada. Uma chave de release não entra neste repositório:
ela fica com quem publica, com uma cópia de segurança, e chega ao GitHub pelos secrets
`KEYTUNE_ANDROID_*` (ver [docs/releases.md](../../docs/releases.md#app-android)). A
compilação de release se recusa a assinar com esta chave.
