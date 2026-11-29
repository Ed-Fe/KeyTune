# Publicar uma versão

O workflow [`release-windows.yml`](../.github/workflows/release-windows.yml) gera os dois tipos de versão do KeyTune:

| Canal | O que dispara | O que sai | Quem recebe |
| --- | --- | --- | --- |
| Estável | push de uma tag `vX.Y.Z` | release normal, que vira a "Latest" do GitHub | todo mundo |
| Alfa | cada push no branch `alpha` | pré-release `vX.Y.Z-alpha.N` | só quem escolheu **Alfa (versões de teste)** em **Preferências > Geral > Atualizações** |

As duas levam os mesmos arquivos (`KeyTune-Setup.exe`, `KeyTune-Portable.zip`, os `.sha256` e os recursos adicionais), então o atualizador do app trata as duas do mesmo jeito. Para testar o atualizador de ponta a ponta, veja [Testando o sistema de atualização](update-testing.md).

## Antes da primeira alfa

1. Mescle em `main` a mudança que trouxe os canais. O workflow e o app com a opção de canal precisam estar no branch `alpha`.
2. Crie o branch `alpha` a partir de `main` e envie:

   ```
   git switch -c alpha origin/main
   git push -u origin alpha
   ```

   Esse primeiro push já gera a primeira alfa.
3. No GitHub, em **Settings > Actions > General**, as releases estáveis já saem pelo Actions, então o que elas usam vale para a alfa. Se algo falhar por permissão, confira duas coisas: em **Actions permissions**, as actions usadas pelo workflow precisam estar liberadas (`actions/checkout`, `astral-sh/setup-uv`, `actions/setup-node`, `actions/upload-artifact`, `actions/download-artifact` e `softprops/action-gh-release`); em **Workflow permissions**, o token precisa poder gravar (**Read and write permissions**), porque o workflow cria a tag e a release.

Nenhum segredo novo é necessário: o workflow usa o token que o próprio Actions fornece.

Recomendado: proteja o branch `alpha` em **Settings > Branches** (ou **Rules**), para que só quem você escolher possa enviar para ele. Cada push vira uma versão que quem está no canal alfa instala no computador.

## Publicar uma alfa

1. Leve as mudanças para o branch `alpha` e envie. O mais comum é trazer o que já está em `main`:

   ```
   git switch alpha
   git merge origin/main
   git push
   ```

   Também dá para mesclar direto o branch de uma funcionalidade que ainda não entrou em `main`, para testar antes.
2. O workflow calcula o número da alfa: a versão de `APP_VERSION` em `src/player/constants.py`, seguida de `-alpha.` e do número da execução do workflow, que só cresce. Se essa versão já saiu como estável, a alfa fica logo acima da última estável. Por exemplo, com `APP_VERSION = "2.6.0"` e a `v2.6.0` publicada, sai `2.6.1-alpha.12`. Para que as alfas já tenham o número da próxima versão grande, suba `APP_VERSION` no branch `alpha` (por exemplo para `2.7.0`); elas passam a sair `2.7.0-alpha.N`.
3. O workflow grava esse número no código antes de gerar o executável, cria a tag `v<número>` no commit do push e publica a pré-release. As notas vêm de `docs/changelog/unreleased.md`, `unreleased.en.md` e `unreleased.es.md`, com uma linha no topo dizendo que é uma versão de testes e de qual commit ela saiu.
4. Quem está no canal alfa recebe a versão na próxima verificação, ao abrir o KeyTune ou em **Ajuda > Verificar atualizações**.

Observações:

- A pré-release nunca vira a "Latest" do GitHub. O link de download do README e o canal estável continuam na última estável.
- Vários pushes seguidos no `alpha` esperam um ao outro. Se chegarem muitos enquanto um build roda, o GitHub pode pular os intermediários e gerar só o mais recente.
- Para tirar do ar uma alfa com problema, apague a release e a tag dela no GitHub, ou envie uma correção: a alfa mais nova é a que o app oferece.
- Não crie tags com `-alpha` à mão. Uma tag enviada por você segue o caminho da versão estável, que para por não achar `docs/changelog/<versão>.md`.

## Publicar uma estável

O caminho é o mesmo de antes:

1. Em `main`, suba `APP_VERSION` em `src/player/constants.py` e o `AppVersion` padrão de `installer/keytune.iss` (o workflow usa o número da tag, mas o build local usa esse).
2. Renomeie `docs/changelog/unreleased.md`, `unreleased.en.md` e `unreleased.es.md` para `X.Y.Z.md`, `X.Y.Z.en.md` e `X.Y.Z.es.md`, e troque o título de cada um para `## [X.Y.Z] - AAAA-MM-DD`. Crie `unreleased*.md` novos para a próxima versão.
3. Faça o commit, crie a tag e envie a tag:

   ```
   git tag v2.7.0
   git push origin v2.7.0
   ```

4. O workflow publica a release normal. Quem está no canal alfa com uma `2.7.0-alpha.N` também recebe a `2.7.0`, que é mais nova.
5. Traga `main` para o `alpha` (`git switch alpha`, `git merge origin/main`, `git push`), para que as próximas alfas partam da estável nova. Elas passam a sair `2.7.1-alpha.N`, ou com o número que você puser em `APP_VERSION`.
