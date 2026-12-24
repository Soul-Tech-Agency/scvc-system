#!/usr/bin/env bash
# Conferência dos modelos de documento antes de um Deploy (ADR 0035, emenda 3, A3.11).
#
# O que faz: compara a versão que está no ar com a versão nova. As duas geram, em memória, as
# páginas de todos os modelos publicados e dos documentos já emitidos. No fim aparece
# "IGUAL <commit>" ou "NÃO CONFERIDO: <motivo>". Só o commit que aparece depois de IGUAL pode ir
# para o ar. Se algum documento emitido não puder ser gerado de novo, um aviso diz quantos.
#
# O que lê: os modelos publicados e os documentos emitidos no banco, e os PDFs guardados.
# O que mostra e grava: só ids, quantidades e códigos de conferência, em arquivos .txt e
# after.log nesta pasta. Nenhum nome, texto ou valor. Mande esses arquivos só ao Maestro, em
# particular, nunca ao GitHub, e apague-os no fim.
#
# Não muda nada: a sessão do banco é somente leitura, nenhum PDF guardado é regravado, o sistema
# continua no ar e nenhuma migração roda. A única coisa criada fora desta pasta é uma imagem do
# Docker, "scvc-check", apagada no fim, e o cache de compilação do Docker, que fica.
#
# Quando e como usar: fora do horário de trabalho, no terminal do servidor, numa pasta nova e vazia:
#   bash printable-templates.sh <nome do contêiner da API> <commit completo, 40 caracteres>
# Depois do Deploy, na mesma pasta:
#   bash printable-templates.sh <nome do contêiner da API> depois
# O Maestro preenche os valores.
#
# Quanto demora e o que ocupa: medido em 4 núcleos, uns 15 minutos na primeira vez, quase tudo
# compilação, e poucos segundos para conferir 320 documentos. Com menos núcleos demora mais. A
# compilação usa uns 3 GB de memória e uns 7 GB de disco, e deixa o servidor mais lento. O script
# exige 5 GB de memória e 12 GB de disco livres. A conferência usa uns 150 MB a mais dentro do
# contêiner da API.
#
# Se o servidor não tiver isso: o script para antes de compilar e diz o que faltou. Não apague nada
# do servidor para abrir espaço e não use "docker system prune": avise o Maestro. Há outro caminho,
# sem compilar no servidor, descrito na ADR 0035, A3.11.
#
# Se aparecer NÃO CONFERIDO: não faça o Deploy e mande ao Maestro o que apareceu na tela.
# Se aparecer na conferência de depois do Deploy: avise o Maestro na hora, para voltar a versão.
set -euo pipefail
umask 077

MIN_DISK_GB=12
MIN_MEMORY_GB=5

fail() { echo "NÃO CONFERIDO: $1"; exit 1; }
trap 'docker image rm scvc-check > /dev/null 2>&1 || true' EXIT
trap 'echo "NÃO CONFERIDO: parou na linha $LINENO"' ERR

[[ $# -eq 2 ]] || fail "faltou o nome do contêiner ou o commit"
SERVICE="$1"; COMMIT="$2"
REPO=Soul-Tech-Agency/scvc-system

find_api() {
  docker ps --format '{{.Names}}' > containers.txt || fail "não consegui falar com o Docker"
  mapfile -t FOUND < <(grep -F -- "$SERVICE" containers.txt)
  rm containers.txt
  [[ ${#FOUND[@]} -eq 1 ]] || fail "encontrei ${#FOUND[@]} contêineres com esse nome"
  API="${FOUND[0]}"
}
show_errors() { grep ' ERROR$' "$1" | head -10 || true; }
show_differences() { diff "$1" "$2" | grep '^[<>]' | head -10 || true; }

if [[ "$COMMIT" == depois ]]; then
  [[ -s running.txt ]] || fail "use a mesma pasta da conferência que terminou em IGUAL"
  find_api
  LIVE="$(docker exec "$API" sha256sum /usr/local/bin/app)"
  [[ "$LIVE" != "$(cat running.txt)" ]] || fail "a versão antiga ainda está no ar"
  docker exec "$API" /usr/local/bin/app check-printable-templates --until "$(cat until.txt)" > deployed.txt \
    || { show_errors deployed.txt; fail "a versão que está no ar não passou"; }
  cmp -s before.txt deployed.txt || { show_differences before.txt deployed.txt; fail "o resultado mudou depois do Deploy"; }
  echo "IGUAL depois do Deploy"
  exit 0
fi

[[ -z "$(ls -A . | grep -vx 'printable-templates.sh')" ]] || fail "use uma pasta nova e vazia"
[[ "$COMMIT" =~ ^[0-9a-f]{40}$ ]] || fail "o commit precisa ter 40 caracteres"
curl -fsS "https://api.github.com/repos/$REPO/compare/$COMMIT...main" > main.json || fail "não achei o commit"
grep -Eq '^  "status": "(ahead|identical)"' main.json || fail "o commit não está na main"
rm main.json

find_api

DISK_GB="$(df --output=avail -BG "$(docker info --format '{{.DockerRootDir}}')" | tail -1 | tr -dc 0-9)"
[[ "$DISK_GB" -ge "$MIN_DISK_GB" ]] || fail "há $DISK_GB GB livres no disco e são precisos $MIN_DISK_GB GB"
MEMORY_GB="$(awk '/^MemAvailable/ { print int($2 / 1048576) }' /proc/meminfo)"
[[ "$MEMORY_GB" -ge "$MIN_MEMORY_GB" ]] || fail "há $MEMORY_GB GB de memória livres e são precisos $MIN_MEMORY_GB GB"

UNTIL="$(date -u -d '-5 minutes' +%Y-%m-%dT%H:%M:%SZ)"
echo "$UNTIL" > until.txt
echo "1/3 Conferindo a versão que está no ar"
docker exec "$API" /usr/local/bin/app check-printable-templates --until "$UNTIL" > before.txt \
  || { show_errors before.txt; fail "a versão que está no ar não passou"; }
tail -1 before.txt | grep -q '^end ok [1-9]' || fail "a versão que está no ar não encontrou modelo publicado"

echo "2/3 Compilando a versão nova"
docker build --quiet --target api -t scvc-check "https://github.com/$REPO.git#$COMMIT:backend" > /dev/null || fail "a versão nova não compilou"
OLD="$(docker exec "$API" sha256sum /usr/local/bin/app)"
NEW="$(docker run --rm --network none --entrypoint sha256sum scvc-check /usr/local/bin/app)"
[[ "$OLD" != "$NEW" ]] || fail "é a mesma versão que está no ar"

echo "3/3 Conferindo a versão nova"
DATABASE_URL="$(docker exec "$API" printenv DATABASE_URL)" \
  docker run --rm --network "container:$API" --read-only --cap-drop ALL \
  --security-opt no-new-privileges --memory 1g --cpus 2 -e DATABASE_URL \
  scvc-check check-printable-templates --until "$UNTIL" --skip-files > after.txt 2> after.log \
  || { show_errors after.txt; show_differences <(grep '^version ' before.txt) <(grep '^version ' after.txt); tail -3 after.log; fail "a versão nova não passou"; }

tail -1 after.txt | grep -q '^end ok [1-9]' || fail "a versão nova não encontrou modelo publicado"
grep -v '^files' before.txt > old.txt
grep -v '^files' after.txt > new.txt
cmp -s old.txt new.txt || { show_differences old.txt new.txt; fail "as duas versões deram resultados diferentes"; }
rm old.txt new.txt
echo "$OLD" > running.txt
read -r _ ISSUED EQUAL _ NOT_CHECKED < <(grep '^rerender' before.txt)
echo "Documentos emitidos: $ISSUED. Gerados de novo e iguais: $EQUAL."
if [[ "$NOT_CHECKED" -gt 0 ]]; then
  echo "ATENÇÃO: documentos emitidos que não puderam ser conferidos: $NOT_CHECKED. Avise o Maestro antes do Deploy."
fi
echo "IGUAL $COMMIT"
