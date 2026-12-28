# Câmeras: lista de conferência antes de liberar, com comandos

A lista "Antes de liberar" de [media.md](media.md), na ordem de execução, com o comando de cada item. Os motivos estão lá e no ADR 0033 D15. Os valores reais de `<domínio>`, `<IP da VPS>`, `<IP Tailscale do vídeo>` e `<IP Tailscale do EP>` ficam no ambiente dos servidores e no cofre de senhas, nunca aqui. Marque cada item; o que falhar volta ao arquiteto antes de liberar. **VPS** = servidor de vídeo (`cd /opt/scvc-media`); **EP** = servidor do EasyPanel.

## 1. Base (antes das `MEDIA_*`)

- [ ] **EP, rede:** `docker network inspect scvc-system_compose_media-link --format '{{range .Containers}}{{.Name}} {{.IPv4Address}}{{"\n"}}{{end}}'`: a `api` em `172.31.255.2/29` e o `scvc-tailscale` dentro de `172.31.255.4/30`, nada mais.
- [ ] **EP, tailscale só na media-link:** `docker inspect scvc-tailscale --format '{{json .NetworkSettings.Networks}}'`.
- [ ] **EP, serve:** `docker exec scvc-tailscale tailscale serve status` mostra só TCP 8082; `docker exec scvc-tailscale tailscale funnel status` desligado.
- [ ] **Relógios:** `timedatectl | grep synchronized` dá `yes` na VPS e no EP.
- [ ] **VPS, processos:** `mount | grep ' /proc '` mostra `hidepid=2`; `sudo -u nobody ps aux | grep -c '[f]fmpeg'` dá `0`.
- [ ] **VPS, sysctl:** `sysctl net.ipv4.ip_nonlocal_bind` dá `1`.
- [ ] **VPS, DOCKER-USER:** `sudo iptables -S DOCKER-USER`: a regra `--ctorigdstport 9996:9997 --ctdir ORIGINAL ! -i tailscale0 -j DROP`, as duas da 1935 e o `RETURN` no fim, uma vez cada.
- [ ] **VPS, portas publicadas:** `docker port scvc-mediamtx` (1935 e 8189 só em `0.0.0.0`, 9997 só em `<IP Tailscale do vídeo>`) e `docker port scvc-media-caddy` (80 e 443 só em `0.0.0.0`).
- [ ] **Rede do Docker:** `docker network inspect scvc-media_media --format '{{range .Containers}}{{.Name}} {{end}}'` mostra só `scvc-mediamtx` e `scvc-media-caddy`; `docker compose config | grep -E 'network_mode|8554'` não mostra nada.
- [ ] **Portas da internet**, de uma máquina fora das duas: `nmap -Pn -p 22,80,443,1935,8554,8888,8889,9996,9997 media.<domínio>` (só 22, 80, 443 e 1935 abertas) e `sudo nmap -Pn -sU -p 8189 media.<domínio>`; `ssh -o PubkeyAuthentication=no <admin>@media.<domínio>` é recusado.
- [ ] **DNS:** `dig +short A media.<domínio>` dá `<IP da VPS>`; `dig +short AAAA media.<domínio>` vazio.
- [ ] **Configuração do MediaMTX**, do EP: `docker exec scvc-tailscale wget -qO- http://<IP Tailscale do vídeo>:9997/v3/config/global/get` mostra `hlsCDNSecret` vazio, `rtspAddress` `127.0.0.1:8554` e `apiAllowOrigins` `[]` (se a imagem não tiver `wget`, use `curl` de dentro da `api`, que sai pelo proxy `http://tailscale:1055`).
- [ ] **Endurecimento:** `docker inspect -f '{{.Name}} ro={{.HostConfig.ReadonlyRootfs}} pids={{.HostConfig.PidsLimit}} mem={{.HostConfig.Memory}} tmpfs={{.HostConfig.Tmpfs}}' scvc-mediamtx scvc-media-caddy`; `docker compose exec caddy wget -qO- http://127.0.0.1:2019/config/` falha.
- [ ] **Imagens:** `docker compose exec caddy caddy list-modules | grep rate_limit`; `docker run --rm --entrypoint ffmpeg bluenviron/mediamtx:1.21.4-ffmpeg@sha256:1fa0abbefb6f181bf0da075c65a75505ee43bb9996e4a4b5fd30a4ab7dea01e6 -hide_banner -buildconf | grep -c -- --enable-nonfree` dá `0`.
- [ ] **Logs:** `docker inspect -f '{{.HostConfig.LogConfig.Type}}' scvc-mediamtx scvc-media-caddy` dá `journald` duas vezes; `systemctl list-timers scvc-journal-vacuum.timer` ativo; `grep -c -e scvc-mediamtx -e scvc-media-caddy /var/log/syslog` dá `0`.

## 2. Ligar no EasyPanel

- [ ] `FEATURE_CAMERAS=true`, as sete `MEDIA_*` e `MEDIA_PROXY_URL` ([easypanel.md](easypanel.md), "Câmeras"); **Deploy**; `backup-gate` ok, `api` saudável, `/health` 200.
- [ ] **Isolamento no EP:** de dentro de `web`, `mcp`, `rustfs` e `backup`, nenhum responde: `http://tailscale:1055`, `http://172.31.255.2:8082`, `http://api:8082`. Dentro da `api`: `docker exec <api> cat /proc/net/tcp | grep ':1F92'` mostra `02FF1FAC:1F92`, nunca `00000000:1F92`.
- [ ] **Rede privada:** da VPS, `curl -s -o /dev/null -w '%{http_code}\n' -X POST http://<IP Tailscale do EP>:8082/internal/media/auth` dá `401`.

## 3. Câmera de teste (OBS) e câmera real

- [ ] Cadastre a câmera em **Câmeras → Nova câmera**; copie a URL mostrada uma vez.
- [ ] **OBS, forma da chave no caminho:** Servidor `rtmp://media.<domínio>:1935/in/<id>`, Chave `<chave>`. **Forma da query:** Servidor `rtmp://media.<domínio>:1935/in`, Chave `<id>?user=scvc&pass=<chave>`. As duas tocam em `cam/<id>` (a tela "Ao vivo" fica Online em até 10 s).
- [ ] Com áudio no OBS: `/v3/paths/get/cam%2F<id>` (pela 9997) não mostra faixa de áudio.
- [ ] **Gerar nova chave** derruba o envio; **Remover** também; um envio com a chave errada é recusado.
- [ ] Atraso abaixo de 2 s; desligar o OBS deixa Offline em até 30 s.
- [ ] **Queda para HLS:** bloqueando a UDP 8189 na máquina que assiste, o player passa para HLS em até 5 s.
- [ ] **Limite da 443:** `for i in $(seq 121); do curl -s -o /dev/null -w '%{http_code}\n' "https://media.<domínio>/cam/$(cat /proc/sys/kernel/random/uuid)/index.m3u8"; done | sort | uniq -c` mostra `429` no fim, e os registros da rota `/internal/media/auth` na API não passam de 120.
- [ ] **Logs sem token:** `docker logs scvc-media-caddy 2>&1 | grep -c 'vt='` dá `0`.
- [ ] **Medição:** com o maior número de câmeras previsto publicando, `docker stats --no-stream scvc-mediamtx`; anote na tabela de "Subir" de [media.md](media.md).
- [ ] **Câmera real** (teste de campo A9/Q7): forma de URL aceita, H.265 ou H.264, 512 kbps, sem B-frames, microfone desligado, RTMPS; resultado em `backend/crates/monitoring/docs/media-server.md`.

## 4. Reinícios

- [ ] **Deploy do EasyPanel:** depois que a `api` reinicia, a câmera volta a Online sozinha.
- [ ] **`sudo reboot` da VPS:** sem passo manual, `sysctl net.ipv4.ip_nonlocal_bind` dá `1`, `docker ps` mostra os dois serviços, `docker port scvc-mediamtx` mostra a 9997 no IP Tailscale, `journalctl -b -u docker | grep -c 'cannot assign requested address'` dá `0`, as regras `DOCKER-USER` uma vez cada, e a câmera volta a publicar.
