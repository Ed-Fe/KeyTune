#!/usr/bin/env bash
# Só para a integração contínua: cria uma chave de release descartável na pasta temporária
# da execução, para a compilação de release (com R8) ser testada em todo push. A chave e a
# senha somem com a máquina do GitHub e nunca vão para artefato, repositório ou release.
# A chave de verdade vem dos secrets, no workflow de release (ver docs/releases.md).
set -euo pipefail

dir="${RUNNER_TEMP:?Só roda no GitHub Actions}/throwaway-release-key"
mkdir -p "$dir"
keystore="$dir/throwaway.p12"
password="$(openssl rand -hex 24)"
echo "::add-mask::$password"

keytool -genkeypair -noprompt -storetype PKCS12 -keystore "$keystore" \
  -storepass "$password" -keypass "$password" -alias throwaway \
  -keyalg RSA -keysize 2048 -validity 2 -dname "CN=KeyTune CI throwaway" > /dev/null

{
  echo "KEYTUNE_ANDROID_KEYSTORE_FILE=$keystore"
  echo "KEYTUNE_ANDROID_KEYSTORE_PASSWORD=$password"
  echo "KEYTUNE_ANDROID_KEY_ALIAS=throwaway"
  echo "KEYTUNE_ANDROID_KEY_PASSWORD=$password"
} >> "$GITHUB_ENV"
