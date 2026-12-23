# Estado da migração

Cada etapa do `PLANO.md`, com o que já foi conferido e como. "Conferido" quer
dizer que um teste automático passou. O teste com o NVDA é de uma pessoa e fica
em `TESTES_NVDA.md`.

| Etapa | Estado | Como foi conferido |
| --- | --- | --- |
| 1. Medir e listar | Feita, menos a medida em computador real | Lista em `FUNCOES.md`; tempos do Python medidos no Windows do GitHub |
| 2. Provar a base | Feita, falta o NVDA | Janela aberta em menos de 0,1 s no Windows do GitHub; teclas, fala pedida e nome dos controles |
| 3. Dados | Feita | Configurações, atalhos, playlists e sessão comparados com o Python; banco da biblioteca lido e gravado pelos dois |
| 4. Player | Quase toda | Uso pelo teclado em teste automático e teclas ao acaso |
| 5. Biblioteca | Quase toda | Testes do banco e uso pelo teclado |
| 6. Rádio, podcasts e letras | Quase toda | Leitura das respostas testada; consulta de verdade no GitHub |
| 7. YouTube | Busca, link, reprodução e a parte principal da conta | Busca conferida de verdade, no YouTube e no YouTube Music; o endereço para tocar também, embora o YouTube às vezes bloqueie os servidores do GitHub. A conta foi testada só com respostas de exemplo: falta uma conta de verdade |
| 8. Downloads, conversão e AutoDJ | Downloads e conversão quase prontos; AutoDJ não começou | Todas as conversões feitas com o FFmpeg de verdade; os pedidos ao yt-dlp conferidos, sem um download de verdade |
| 9. Plugins | Não começou | |
| 10. Instalador e atualização | Não começou; há um pacote portátil de teste | |

## O que falta em cada etapa

- **Player**: bandeja do sistema, locutor, saída de monitoração,
  player rápido, controles de mídia do Windows, aba "Fora da playlist",
  explorador de pastas ao lado das abas, letra sincronizada, editor de presets
  do equalizador e salvar cópia com efeitos.
- **Sons de aviso**: escolher um arquivo no lugar de um som (o já escolhido no Python vale) e
  os sons do que ainda não existe aqui: chat, notificações, SponsorBlock, atualização e
  boas-vindas.
- **Biblioteca**: no editor de tags, escolher uma faixa só de dentro da seleção.
- **Rádio**: cadastrar no diretório e juntar as grafias de um mesmo idioma.
- **YouTube**: tirar faixas de uma playlist, excluir playlist, gravar no histórico
  da conta, busca de canais e playlists do YouTube, inscrições, comentários, detalhes, chat ao vivo,
  transcrição, notificações, rádio da faixa e SponsorBlock. O YouTube.js já toca as
  faixas; o que ele faz além disso (comentários, chat, notificações) ainda não foi ligado.
- **Tarefas**: modelo do nome do arquivo e três downloads ao mesmo tempo; AutoDJ.
- **Preferências**: só aparecem as opções que já valem. As outras continuam no
  `settings.json`, intactas.
- **Ajuda**: tela de boas-vindas, histórico de mudanças e diagnóstico.

Um comando que ainda não existe diz isso quando é usado, em vez de não fazer nada.
