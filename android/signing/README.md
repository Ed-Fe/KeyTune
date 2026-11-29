# Chave dos APKs de teste

`debug.keystore` assina só os APKs de teste (debug). Ela fica no repositório de propósito:
assim todo APK do GitHub Actions sai com a mesma assinatura e instala por cima do anterior.
A senha é a padrão do Android para chaves de teste (`android`), então não é segredo.

Ela não serve para uma versão publicada. Uma chave de release não entra neste repositório.
