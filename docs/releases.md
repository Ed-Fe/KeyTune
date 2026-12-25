# Publicar uma versão

O workflow [`release-windows.yml`](../.github/workflows/release-windows.yml) gera os dois tipos de versão do KeyTune:

| Canal | O que dispara | O que sai | Quem recebe |
| --- | --- | --- | --- |
| Estável | push de uma tag `vX.Y.Z` | release normal, que vira a "Latest" do GitHub | todo mundo |
| Alfa | push no branch `alpha` com alteração para pelo menos uma plataforma | pré-release `vX.Y.Z-alpha.N` com os arquivos das plataformas afetadas | só quem escolheu **Alfa (versões de teste)** em **Preferências > Geral > Atualizações** |

A estável leva Windows e Android. A alfa pode levar só Windows (instalador, portátil, hashes e recursos adicionais), só Android (APK e hash), ou ambos. Cada atualizador oferece a versão mais recente com o arquivo e o checksum da própria plataforma. Para testar o atualizador de ponta a ponta, veja [Testando o sistema de atualização](update-testing.md).

## Antes da primeira alfa

1. Cadastre a chave de release do Android nos secrets do repositório (veja [App Android](#app-android)). Os quatro secrets `KEYTUNE_ANDROID_*` são obrigatórios para uma publicação que inclua o Android. Uma alfa só de Windows não precisa deles.
2. O branch `alpha` já existe no GitHub, criado a partir de `main`. Se precisar recriá-lo:

   ```
   git switch -c alpha origin/main
   git push -u origin alpha
   ```

   Se uma execução falhar por falta dos secrets, depois de cadastrá-los use **Re-run failed jobs** em **Actions > Build Windows Release**. Uma publicação que inclua as duas plataformas aguarda os dois builds.
3. No GitHub, em **Settings > Actions > General**, as releases estáveis já saem pelo Actions, então o que elas usam vale para a alfa. Se algo falhar por permissão, confira duas coisas: em **Actions permissions**, as actions usadas pelo workflow precisam estar liberadas (`actions/checkout`, `astral-sh/setup-uv`, `actions/setup-node`, `actions/setup-java`, `gradle/actions/setup-gradle`, `actions/upload-artifact`, `actions/download-artifact` e `softprops/action-gh-release`); em **Workflow permissions**, o job que publica pede permissão de gravar (`contents: write`) no próprio workflow, porque cria a tag e a release.

Para o Windows, nenhum segredo é necessário: o workflow usa o token que o próprio Actions fornece. O APK do Android precisa da chave de release em quatro secrets; veja [App Android](#app-android).

## Proteção dos branches

`main` e `alpha` têm a regra **Proteger main e alpha** no GitHub (**Settings > Rules > Rulesets**): ninguém, nem o administrador, pode apagar esses branches ou reescrever o histórico deles (force push). Enviar commits normalmente (`git push`) continua liberado para quem tem acesso de escrita, e mudanças de produto em `alpha` continuam chegando a quem está no canal alfa.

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
2. O workflow compara o código com a última alfa publicada com os arquivos de cada plataforma. Alterações de Android não reempacotam o Windows, e vice-versa; arquivos compartilhados, como traduções ou a versão do app, podem gerar os dois. Sem mudanças de produto, não publica. Para forçar um build no branch `alpha`, use **Run workflow** e escolha `windows`, `android` ou `both`.
3. O workflow calcula o número da alfa: a versão de `APP_VERSION` em `src/player/constants.py`, seguida de `-alpha.` e do número da execução do workflow, que só cresce. Se essa versão já saiu como estável, a alfa fica logo acima da última estável. Por exemplo, com `APP_VERSION = "2.6.0"` e a `v2.6.0` publicada, sai `2.6.1-alpha.12`. Para que as alfas já tenham o número da próxima versão grande, suba `APP_VERSION` no branch `alpha` (por exemplo para `2.7.0`); elas passam a sair `2.7.0-alpha.N`.
4. O workflow grava esse número no código antes de gerar o executável, cria a tag `v<número>` no commit do push e publica a pré-release. As notas vêm de `docs/changelog/unreleased.md`, `unreleased.en.md` e `unreleased.es.md`, com uma linha no topo dizendo que é uma versão de testes e de qual commit ela saiu. As do app do celular vêm de `android/docs/changelog/unreleased*.md` (veja [App Android](#app-android)).
5. Quem está no canal alfa recebe a versão na próxima verificação, ao abrir o KeyTune ou em **Ajuda > Verificar atualizações**.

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

## Versão em Rust

A versão em Rust sai pelo workflow [`release-rust.yml`](../.github/workflows/release-rust.yml), que só roda quando alguém pede (**Actions > Release Rust (rascunho) > Run workflow**). Nenhum push, tag ou branch dispara esse workflow, e ele não mexe no `release-windows.yml` do Python. Os arquivos são os mesmos nomes de sempre (`KeyTune-Setup.exe`, `KeyTune-Portable.zip` e os dois `.sha256`), mais a marca `KeyTune-Rust.txt`, que o app em Rust exige para oferecer uma release (veja [Testando o sistema de atualização](update-testing.md#versão-em-rust)). **Sem a marca, o KeyTune em Rust nunca vê a release.**

A versão é a de `rust/Cargo.toml` (`[workspace.package]`), a mesma que o programa leva compilada:

- estável: `3.0.0`;
- alfa: `3.1.0-alpha.1`, que o app trata como pré-release (aparece só para quem escolheu o canal **Alfa**).

Para publicar:

1. Suba a versão em `rust/Cargo.toml` e rode `cargo update --workspace` em `rust/`, para o `Cargo.lock` acompanhar (o build usa `--locked`).
2. Deixe `docs/changelog/<versão>.md`, `.en.md` e `.es.md` prontos. Uma versão alfa usa os `unreleased*.md`, com uma linha avisando que é de testes, como no Python.
3. Rode o workflow. O campo **version** é opcional e só confere o número. **publish** vem desmarcado: assim ele só gera os arquivos (guardados por 30 dias como artefato `KeyTune-Rust-release`) para você baixar e testar.
4. Com **publish** marcado, o workflow cria um **rascunho** de release `vX.Y.Z` no GitHub. Rascunho não aparece para ninguém e ainda não cria a tag. Confira os arquivos e as notas e publique pelo GitHub. Se a tag já existir, o workflow para antes de criar.
5. Ao publicar uma estável, escolha se ela é a **Latest release**: o canal estável do app em Python lê `/releases/latest`, e só chega à versão em Rust quem o encontra ali. O app em Rust lê a lista de releases e não depende disso.

Para montar a mesma release no seu computador, sem publicar nada, use `scripts\build_rust_release.ps1` (veja a mesma página de testes).

## App Android

O job `build-android` compila o app da pasta `android/` sem depender do build Windows. Publica `KeyTune-Android.apk` e `KeyTune-Android.apk.sha256` na estável e nas alfas que incluam Android. O APK usa o número calculado pelo mesmo workflow (o da tag, ou o da alfa) e, como `versionCode`, o número da execução do workflow, que só cresce. O Android só instala uma versão por cima de outra com `versionCode` maior e assinada com a mesma chave.

As notas que o app do celular mostra na atualização são as do Android, de `android/docs/changelog`, e não as do Windows: a alfa publica as de `unreleased*.md`, e a versão estável as de `<versão>.md` (com `.en` e `.es`), quando existem, como `release-notes.android.md`, `release-notes.android.en.md` e `release-notes.android.es.md`. Sem elas, o app mostra as notas do Windows.

### A chave de release

O APK publicado é assinado com uma chave que é sua e não fica no repositório. Ela precisa existir antes da primeira versão com APK. **Sem os quatro secrets, a publicação que inclui o Android não sai.** O job nunca assina com a chave de testes de `android/signing/`.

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
