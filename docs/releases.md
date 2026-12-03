# Publicar uma versão

O workflow [`release-windows.yml`](../.github/workflows/release-windows.yml) gera os dois tipos de versão do KeyTune:

| Canal | O que dispara | O que sai | Quem recebe |
| --- | --- | --- | --- |
| Estável | push de uma tag `vX.Y.Z` | release normal, que vira a "Latest" do GitHub | todo mundo |
| Alfa | cada push no branch `alpha` | pré-release `vX.Y.Z-alpha.N` | só quem escolheu **Alfa (versões de teste)** em **Preferências > Geral > Atualizações** |

As duas levam os mesmos arquivos (`KeyTune-Setup.exe`, `KeyTune-Portable.zip`, o `KeyTune-Android.apk`, os `.sha256` e os recursos adicionais), então o atualizador do app trata as duas do mesmo jeito, no Windows e no Android. Para testar o atualizador de ponta a ponta, veja [Testando o sistema de atualização](update-testing.md).

## Antes da primeira alfa

1. Cadastre a chave de release do Android nos secrets do repositório (veja [App Android](#app-android)). **Sem os quatro secrets `KEYTUNE_ANDROID_*`, nenhuma alfa é publicada**, nem a do Windows.
2. O branch `alpha` já existe no GitHub, criado a partir de `main`. Se precisar recriá-lo:

   ```
   git switch -c alpha origin/main
   git push -u origin alpha
   ```

   Cada push nele gera uma alfa. Se a execução falhou porque faltavam os secrets, depois de cadastrá-los abra a execução em **Actions > Build Windows Release** e use **Re-run failed jobs**: o Windows já compilado é aproveitado e a alfa sai com o mesmo número.
3. No GitHub, em **Settings > Actions > General**, as releases estáveis já saem pelo Actions, então o que elas usam vale para a alfa. Se algo falhar por permissão, confira duas coisas: em **Actions permissions**, as actions usadas pelo workflow precisam estar liberadas (`actions/checkout`, `astral-sh/setup-uv`, `actions/setup-node`, `actions/setup-java`, `gradle/actions/setup-gradle`, `actions/upload-artifact`, `actions/download-artifact` e `softprops/action-gh-release`); em **Workflow permissions**, o job que publica pede permissão de gravar (`contents: write`) no próprio workflow, porque cria a tag e a release.

Para o Windows, nenhum segredo é necessário: o workflow usa o token que o próprio Actions fornece. O APK do Android precisa da chave de release em quatro secrets; veja [App Android](#app-android).

## Proteção dos branches

`main` e `alpha` têm a regra **Proteger main e alpha** no GitHub (**Settings > Rules > Rulesets**): ninguém, nem o administrador, pode apagar esses branches ou reescrever o histórico deles (force push). Enviar commits normalmente (`git push`) continua liberado para quem tem acesso de escrita, então cada push em `alpha` ainda vira uma versão que quem está no canal alfa instala.

O workflow [`tests.yml`](../.github/workflows/tests.yml) roda os testes em todo pull request e em todo push em `main` e `alpha`. Ele não bloqueia nada hoje; se um dia quiser exigir pull request com os testes verdes, crie outro ruleset com a verificação **Python tests**.

Se precisar mesmo reescrever o histórico de um desses branches, desative a regra por um momento e ative de novo em seguida.

## Publicar uma alfa

1. Leve as mudanças para o branch `alpha`. O mais comum é trazer o que já está em `main`, direto:

   ```
   git switch alpha
   git merge origin/main
   git push
   ```

   Ou por pull request: `gh pr create --base alpha --head main --title "Alfa: trazer main"`, e mescle quando os testes passarem.

   Também dá para mesclar o branch de uma funcionalidade que ainda não entrou em `main`, para testar antes (um pull request com base `alpha`).
2. O workflow calcula o número da alfa: a versão de `APP_VERSION` em `src/player/constants.py`, seguida de `-alpha.` e do número da execução do workflow, que só cresce. Se essa versão já saiu como estável, a alfa fica logo acima da última estável. Por exemplo, com `APP_VERSION = "2.6.0"` e a `v2.6.0` publicada, sai `2.6.1-alpha.12`. Para que as alfas já tenham o número da próxima versão grande, suba `APP_VERSION` no branch `alpha` (por exemplo para `2.7.0`); elas passam a sair `2.7.0-alpha.N`.
3. O workflow grava esse número no código antes de gerar o executável, cria a tag `v<número>` no commit do push e publica a pré-release. As notas vêm de `docs/changelog/unreleased.md`, `unreleased.en.md` e `unreleased.es.md`, com uma linha no topo dizendo que é uma versão de testes e de qual commit ela saiu. As do app do celular vêm de `android/docs/changelog/unreleased*.md` (veja [App Android](#app-android)).
4. Quem está no canal alfa recebe a versão na próxima verificação, ao abrir o KeyTune ou em **Ajuda > Verificar atualizações**.

Observações:

- A pré-release nunca vira a "Latest" do GitHub. O link de download do README e o canal estável continuam na última estável.
- Vários pushes seguidos no `alpha` esperam um ao outro. Se chegarem muitos enquanto um build roda, o GitHub pode pular os intermediários e gerar só o mais recente.
- Para tirar do ar uma alfa com problema, apague a release e a tag dela no GitHub, ou envie uma correção: a alfa mais nova é a que o app oferece.
- Não crie tags com `-alpha` à mão. Uma tag enviada por você segue o caminho da versão estável, que para por não achar `docs/changelog/<versão>.md`.

## Publicar uma estável

O caminho é o mesmo de antes:

1. Em `main`, suba `APP_VERSION` em `src/player/constants.py` e o `AppVersion` padrão de `installer/keytune.iss` (o workflow usa o número da tag, mas o build local usa esse).
2. Renomeie `docs/changelog/unreleased.md`, `unreleased.en.md` e `unreleased.es.md` para `X.Y.Z.md`, `X.Y.Z.en.md` e `X.Y.Z.es.md`, e troque o título de cada um para `## [X.Y.Z] - AAAA-MM-DD`. Crie `unreleased*.md` novos para a próxima versão. Faça o mesmo com os `unreleased*.md` de `android/docs/changelog`, que são as notas que o app do celular mostra.
3. Faça o commit, crie a tag e envie a tag:

   ```
   git tag v2.7.0
   git push origin v2.7.0
   ```

4. O workflow publica a release normal. Quem está no canal alfa com uma `2.7.0-alpha.N` também recebe a `2.7.0`, que é mais nova.
5. Traga `main` para o `alpha` (`git switch alpha`, `git merge origin/main`, `git push`), para que as próximas alfas partam da estável nova. Elas passam a sair `2.7.1-alpha.N`, ou com o número que você puser em `APP_VERSION`.

## App Android

O job `build-android` do mesmo workflow compila o app da pasta `android/` e põe o `KeyTune-Android.apk` e o `KeyTune-Android.apk.sha256` na release estável e na alfa. O APK leva a mesma versão do Windows (a da tag, ou a da alfa) e, como `versionCode`, o número da execução do workflow, que só cresce. O Android só instala uma versão por cima de outra com `versionCode` maior e assinada com a mesma chave.

As notas que o app do celular mostra na atualização são as do Android, de `android/docs/changelog`, e não as do Windows: a alfa publica as de `unreleased*.md`, e a versão estável as de `<versão>.md` (com `.en` e `.es`), quando existem, como `release-notes.android.md`, `release-notes.android.en.md` e `release-notes.android.es.md`. Sem elas, o app mostra as notas do Windows.

### A chave de release

O APK publicado é assinado com uma chave que é sua e não fica no repositório. Ela precisa existir antes da primeira versão com APK. **Sem os quatro secrets, o job para e a publicação inteira não sai, a do Windows inclusive.** O job nunca assina com a chave de testes de `android/signing/`.

Guarde a chave com cuidado. Uma versão assinada com outra chave não instala por cima: se a chave se perder, cada pessoa vai ter que desinstalar o KeyTune do celular, perdendo os ajustes e as listas, para instalar a próxima. Quem já usa o APK de teste do GitHub passa por isso uma vez, na primeira versão publicada; o app avisa na caixa de versão nova.

1. Crie a chave no seu computador. O `keytool` vem com o JDK; no Windows, se ele não estiver no caminho, use o do Android Studio, em `C:\Program Files\Android\Android Studio\jbr\bin\keytool.exe`. Fora do repositório, por exemplo na pasta Documentos:

   ```
   keytool -genkeypair -v -storetype PKCS12 -keystore keytune-release.jks -alias keytune -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=KeyTune"
   ```

   Ele pede uma senha duas vezes. Nesse formato (PKCS12), a senha da chave é a mesma do arquivo.
2. Faça a cópia de segurança agora: o arquivo `keytune-release.jks` e a senha em dois lugares fora do computador, como um gerenciador de senhas e um pen drive. Nunca envie o arquivo para o repositório.
3. Gere o texto em base64 do arquivo. No PowerShell, este comando já põe o texto na área de transferência:

   ```
   [Convert]::ToBase64String([IO.File]::ReadAllBytes("keytune-release.jks")) | Set-Clipboard
   ```

   No Linux, `base64 -w0 keytune-release.jks`; no macOS, `base64 -i keytune-release.jks`.
4. No GitHub, em **Settings > Secrets and variables > Actions**, use **New repository secret** para criar os quatro, com estes nomes:

   | Secret | Valor |
   | --- | --- |
   | `KEYTUNE_ANDROID_KEYSTORE_BASE64` | o texto em base64 do passo 3 |
   | `KEYTUNE_ANDROID_KEYSTORE_PASSWORD` | a senha do passo 1 |
   | `KEYTUNE_ANDROID_KEY_ALIAS` | `keytune` (o `-alias` do passo 1) |
   | `KEYTUNE_ANDROID_KEY_PASSWORD` | a mesma senha do passo 1 |

5. Limpe a área de transferência depois de colar o base64 (copie qualquer outro texto).

Para conferir sem publicar, rode o workflow à mão em **Actions > Build Windows Release > Run workflow**: sem tag nem branch `alpha`, ele só compila, e o artefato `KeyTune-android` traz o APK assinado.

O workflow "Android", que roda em todo push na pasta `android/`, também compila o APK de release, mas com uma chave descartável criada na própria execução, só para testar a compilação com o R8. Esse APK não é guardado.
