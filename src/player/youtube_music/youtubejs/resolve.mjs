// O worker de reprodução: resolve o vídeo e serve a faixa ao MPV pelo proxy local.
// Só isto roda aqui. Comentários, conta, chat e o resto vivem em outro processo
// (actions.mjs), para que nada que demore ou falhe lá interrompa a música que toca.

import { Platform } from "youtubei.js";
import { clientFor, configureClients } from "./lib/clients.mjs";
import { serve } from "./lib/rpc.mjs";
import { visitorData } from "./lib/visionos.mjs";
import { resolve } from "./playback/resolve_stream.mjs";

// Os formatos de áudio dos clientes YTMUSIC e MWEB vêm com a assinatura cifrada; o
// YouTube.js pede ao app um avaliador de JavaScript para decifrá-la.
Platform.shim.eval = async (data) => new Function(data.output)();

configureClients({ cacheDirectory: process.argv[2] });
// A sessão já fica pronta quando a primeira faixa for pedida.
clientFor();
// E a sessão de visitante do visionOS também, para a primeira faixa não esperar por ela.
visitorData().catch(() => {});

await serve({ handlers: { resolve }, defaultAction: "resolve" });
// A entrada fechou: o KeyTune saiu, e o proxy local sozinho seguraria o processo.
process.exit(0);
