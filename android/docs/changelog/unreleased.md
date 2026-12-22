## [Não lançado]

Esta versão conserta os downloads do KeyTube, principalmente com a conta do YouTube conectada, e mostra o que acontece com cada música enquanto ela baixa.

### Adicionado

- **Andamento dos downloads**: o **Baixar tudo** abre uma tela com uma linha por música: na fila, a etapa e a porcentagem, concluída ou não concluída, com o motivo. Se você fechar a tela enquanto baixa, volte a ela pela notificação.
- **Barra do download atual**: fica acima do mini player e, ao ser tocada, o TalkBack lê o nome, a etapa e a porcentagem.
- **Etapas faladas**: o KeyTune fala a preparação, a porcentagem e a conversão. Para ouvir só o resultado, desligue **Etapas e porcentagem do download** em **Preferências > Acessibilidade > Avisos falados**.
- **Baixar as que falharam**: em **Ações**, tenta de novo só os downloads que deram erro, na mesma pasta e com as mesmas opções. A opção some quando não sobra nenhum, e **Tirar da lista** descarta os que o YouTube não libera.

### Corrigido

- **Downloads do KeyTube que falhavam**: quando o YouTube pedia para confirmar que não é um robô, o download podia terminar em erro de conexão mesmo com a conta conectada. Agora o KeyTune usa a conta nesses casos, também para tocar.
- **Áudio na qualidade original**: em alguns celulares, o Android recusava os arquivos WebM e a música não era salva. Agora ela é salva em Opus, sem recodificar.
