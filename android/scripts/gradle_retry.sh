#!/usr/bin/env bash
# Roda o Gradle e tenta de novo quando a falha foi a rede ao baixar dependências (o Maven
# Central às vezes responde 429 aos servidores do GitHub, e a compilação caía sem erro no
# código). Qualquer outra falha sai na hora, com o código do Gradle.
set -uo pipefail

attempts=3
log="$(mktemp)"
trap 'rm -f "$log"' EXIT

for attempt in $(seq 1 "$attempts"); do
  ./gradlew --no-daemon "$@" 2>&1 | tee "$log"
  status=${PIPESTATUS[0]}
  if [ "$status" = "0" ]; then
    exit 0
  fi
  if [ "$attempt" = "$attempts" ] || ! grep -Eq "Could not (resolve|find|GET|HEAD|download)|Received status code (429|5[0-9][0-9])|Read timed out|Connection reset|Remote host terminated" "$log"; then
    exit "$status"
  fi
  wait=$((attempt * 45))
  echo "::warning::O Gradle falhou ao baixar dependências (tentativa $attempt de $attempts); tentando de novo em ${wait}s."
  sleep "$wait"
done
