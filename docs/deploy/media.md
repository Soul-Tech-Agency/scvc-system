# Servidor de vídeo (câmeras ao vivo)

Guia do servidor de vídeo das câmeras (ADR 0033). As câmeras das fazendas e da cerealista enviam o vídeo (RTMP) para este servidor; o navegador assiste direto dele (WebRTC, ou HLS quando o WebRTC não passa), com uma autorização curta emitida pela API. **Cada envio e cada visualização é autorizado pela API**, que fica no EasyPanel; os dois servidores conversam só pela rede privada Tailscale. O lado do EasyPanel está em [easypanel.md](easypanel.md), seção "Câmeras".

**Ainda não validado em produção:** os arquivos de `deploy/media/` passaram em `docker compose config`, o `Caddyfile` em `caddy validate`, e o MediaMTX carregou o `mediamtx.yml` com as variáveis; nada disso rodou com câmeras. A primeira subida é no próprio servidor de vídeo, com câmeras de teste, antes de liberar, e só com o "pode aplicar" do responsável.

## O que sobe

| Serviço | O que é | Exposto? |
|---|---|---|
| `mediamtx` | MediaMTX 1.21.4 com FFmpeg (imagem `bluenviron/mediamtx:1.21.4-ffmpeg`, fixada por digest). Recebe o RTMP das câmeras, tira o áudio (cópia só do vídeo, sem recompressão, de `in/<câmera>` para `cam/<câmera>`) e entrega WebRTC e HLS | 1935/tcp (RTMP, só IPv4) e 8189/udp (WebRTC, só IPv4) na internet; 9997 (API de controle) só no endereço Tailscale do servidor; 8554, 8888 e 8889 só na rede interna do Docker |
| `caddy` | HTTPS automático em `media.<domínio>`; só repassa `/cam/<câmera>/whep` (e as sessões WHEP) e os arquivos HLS de `/cam/<câmera>/`; o resto é 404 | 80 e 443/tcp |

Na rede interna do Docker (`media`, faixa `172.30.10.0/24`) ficam **só** `mediamtx` e `caddy`. A API de controle do MediaMTX (9997) não tem senha própria (a API do sistema é a única que a usa, protegida pela rede): **antes de qualquer outro serviço entrar nessa rede** (o detector futuro, por exemplo), o ADR 0033 D4 ("What the exclusion risks") é cumprido primeiro. O espaço do `detector` no compose fica comentado até lá.

## Servidor

- VPS dedicada (ADR 0033 A7): 4 vCPU, 8 GB, 100 GB SSD, Ubuntu 24.04, em São Paulo se houver. Só este compose, o Tailscale e o sistema operacional; nenhum usuário de login além do administrador, nenhum agente de terceiros.
- **Relógio:** NTP ligado (`timedatectl` mostra `System clock synchronized: yes`). O mesmo no servidor do EasyPanel: a troca de chave de uma câmera conta com no máximo 30 s de diferença entre os dois.
- **Processos escondidos:** `/proc` com `hidepid=2` (a linha de comando do FFmpeg leva a senha da cópia interna). Em `/etc/fstab`: `proc /proc proc defaults,hidepid=2 0 0`, e `sudo mount -o remount,hidepid=2 /proc`. Confira: um `ps aux` de um usuário que não é root não mostra nenhuma linha `ffmpeg`.
- **Docker** e **Docker Compose** instalados pelo repositório oficial.

## Tailscale

1. No servidor de vídeo: instale o Tailscale e entre na rede com a tag `tag:media` (`sudo tailscale up --advertise-tags=tag:media`). Anote o endereço dele (`tailscale ip -4`, `100.x.y.z`): é o `MEDIA_TAILSCALE_IP` daqui e entra no `MEDIA_API_URL` do EasyPanel.
2. **Política da rede privada** (painel do Tailscale → Access controls). A política padrão do Tailscale libera tudo: ela é **substituída**, não acrescentada. Fica exatamente assim:

   ```json
   {
     "tagOwners": {
       "tag:media": ["autogroup:admin"],
       "tag:scvc-api": ["autogroup:admin"]
     },
     "acls": [
       {"action": "accept", "src": ["tag:media"], "dst": ["tag:scvc-api:8082"]},
       {"action": "accept", "src": ["tag:scvc-api"], "dst": ["tag:media:9996,9997"]}
     ]
   }
   ```

   Nenhuma regra `*:*` e nenhuma outra regra que chegue a `tag:media`: um aparelho sem tag (o notebook do administrador) nunca alcança 9996 nem 9997. Qualquer mudança nessa política volta ao ADR 0033 antes.
3. Gere a chave de autenticação do lado do EasyPanel: uso único, pré-aprovada, tag `tag:scvc-api` (vai em `TS_AUTHKEY`, veja [easypanel.md](easypanel.md)).
4. Depois que o `tailscale` do EasyPanel subir, o nome dele é `scvc-api.<tailnet>.ts.net`. O `MEDIA_API_AUTH_HOST` daqui é esse nome **completo com o ponto final** (`scvc-api.<tailnet>.ts.net.`), ou o IP Tailscale dele; nunca um nome curto.

## Firewall

- **SSH só com chave.** Antes de tudo, instale a sua chave pública (`ssh-copy-id <administrador>@<servidor>`) e confirme que entra com ela numa **segunda** sessão: com a senha desligada, quem não tem a chave fica de fora. Se isso acontecer, o caminho de volta é o console do provedor da VPS. Depois, crie `/etc/ssh/sshd_config.d/10-scvc.conf`:

  ```
  PasswordAuthentication no
  KbdInteractiveAuthentication no
  PermitRootLogin no
  ```

  e `sudo systemctl reload ssh`. Teste de novo, numa sessão nova, antes de fechar a atual. O administrador entra com a chave e usa `sudo`. Não use o SSH do Tailscale: ele exigiria uma regra na política chegando a `tag:media`, o que a política acima proíbe.
- `ufw` deixa entrar só SSH (com limite de tentativas), 80/tcp, 443/tcp, 1935/tcp e 8189/udp:

  ```sh
  sudo ufw default deny incoming
  sudo ufw limit OpenSSH
  sudo ufw allow 80/tcp
  sudo ufw allow 443/tcp
  sudo ufw allow 1935/tcp
  sudo ufw allow 8189/udp
  sudo ufw enable
  ```

- O Docker passa por cima do `ufw` nas portas publicadas, por isso o próprio compose é o controle: 1935 e 8189 só em IPv4 (`0.0.0.0:1935`, `0.0.0.0:8189`) e 9997 só no endereço Tailscale. Não habilite IPv6 na 1935 sem refazer o limite abaixo para IPv6 (por /64): é uma mudança à parte, que volta ao ADR.
- **Limite por origem na 1935** (cadeia `DOCKER-USER`). As câmeras de uma fazenda saem todas pelo mesmo endereço da Starlink, então o limite é **por local, não por câmera**: `C = 2 × câmeras do maior local` conexões simultâneas por endereço e `R = 6 × câmeras do maior local` conexões novas por minuto. Outro valor só com o motivo registrado na tabela abaixo.

  ```sh
  C=4; R=12
  sudo iptables -I DOCKER-USER -p tcp -m conntrack --ctorigdstport 1935 --ctstate NEW -m hashlimit --hashlimit-name rtmp --hashlimit-mode srcip --hashlimit-above ${R}/minute --hashlimit-burst ${R} -j DROP
  sudo iptables -I DOCKER-USER -p tcp -m conntrack --ctorigdstport 1935 --ctstate NEW -m connlimit --connlimit-above ${C} --connlimit-mask 32 -j DROP
  ```

  As regras precisam voltar depois de cada reinício, depois que o Docker sobe (uma unidade systemd com `After=docker.service` que roda esses comandos, ou o `iptables-persistent`); confira com `sudo iptables -L DOCKER-USER -n` depois de reiniciar.

  | Data | Câmeras do maior local | C | R | Motivo, se diferente da regra |
  |---|---|---|---|---|
  | (a preencher na primeira subida) | | | | |

  Revise a tabela a cada câmera nova.

## Logs

- A linha mais antiga tem de ter menos de 90 dias (a retenção dos eventos das câmeras). Por isso os serviços usam o driver `journald` do Docker (cada linha marcada com o nome do contêiner; `docker compose logs` continua funcionando), e o journald do servidor é a única retenção, dos contêineres e do sistema.
- Instale os arquivos de `deploy/media/host/` (uma vez, e de novo quando mudarem no repositório):

  ```sh
  sudo install -d /etc/systemd/journald.conf.d
  sudo install -m 0644 host/journald.conf.d/scvc-retention.conf /etc/systemd/journald.conf.d/
  sudo install -m 0644 host/scvc-journal-vacuum.service host/scvc-journal-vacuum.timer /etc/systemd/system/
  sudo systemctl restart systemd-journald
  sudo systemctl daemon-reload
  sudo systemctl enable --now scvc-journal-vacuum.timer
  ```

  O journald guarda em disco (`Storage=persistent`), cada arquivo cobre no máximo um dia (`MaxFileSec=1day`), nada passa de 88 dias (`MaxRetentionSec=88d`) e o total fica em até 5 GB (`SystemMaxUse=5G`; pode apagar antes, nunca depois). O timer roda todo dia (`Persistent=true`: também ao ligar, se perdeu a hora) `journalctl --rotate --vacuum-time=88d`, então a linha mais antiga que sobra tem menos de 90 dias, mesmo num dia sem nenhum log.
- Os logs ficam só no servidor, nunca são enviados para fora e são tratados como segredo: os do MediaMTX podem ter a chave das câmeras que usam a forma com a chave no caminho, e os dois têm IPs de câmeras e de quem assiste. O Caddy apaga dos logs a query inteira (onde vai a autorização de quem assiste) e os cabeçalhos `Authorization` e `Cookie`.

## Subir

1. Copie a pasta `deploy/media/` do repositório para o servidor (por exemplo `/opt/scvc-media`).
2. `cp env.example .env`, `chmod 600 .env`, e preencha:

   | Variável | Valor |
   |---|---|
   | `MEDIA_DOMAIN` | `media.<domínio>` (registro A para o IP deste servidor, não para o do EasyPanel) |
   | `MEDIA_PUBLIC_IP` | o IPv4 público deste servidor |
   | `MEDIA_TAILSCALE_IP` | o endereço Tailscale deste servidor (`100.x.y.z`) |
   | `MEDIA_API_AUTH_HOST` | `scvc-api.<tailnet>.ts.net.` (com o ponto final) ou o IP Tailscale do `tailscale` do EasyPanel |
   | `WEB_PUBLIC_URL` | `https://app.<domínio>` |
   | `MEDIA_AUTH_SECRET`, `MEDIA_REMUX_SECRET` | os **mesmos** valores do Environment do EasyPanel |

3. `docker compose up -d` e `docker compose logs -f`. O Caddy pede o certificado sozinho na primeira subida (as portas 80 e 443 precisam estar abertas).

Os segredos ficam só nesse `.env` e no cofre de senhas; nunca no repositório.

## Imagens e licenças

As imagens estão fixadas por digest em `deploy/media/docker-compose.yml` (e o `tailscale` em `deploy/docker-compose.yml`):

| Imagem | Versão | Digest |
|---|---|---|
| `bluenviron/mediamtx` | `1.21.4-ffmpeg` | `sha256:1fa0abbefb6f181bf0da075c65a75505ee43bb9996e4a4b5fd30a4ab7dea01e6` |
| `caddy` | `2.11.9` | `sha256:4851e54a46b206517c574821bb5cc67f170d2156041e9fbc4c9193b45e84a75b` |
| `tailscale/tailscale` | `v1.104.7` | `sha256:72c1e19e0aedca96b8533bbb0b4368564410ff20b17e53b804eb6c1f04a31be4` |

**FFmpeg (licença):** a imagem do MediaMTX só é aceita se o FFmpeg dela não tiver `--enable-nonfree`. Confira com `docker run --rm --entrypoint ffmpeg <imagem@digest> -hide_banner -buildconf | grep -c -- --enable-nonfree` (tem de dar `0`); a saída completa fica registrada, com o digest, em `backend/crates/monitoring/docs/media-server.md`.

**Atualizar uma imagem** é uma tarefa à parte: ler as notas da versão e o `mediamtx.yml` de referência dela, repetir a conferência do FFmpeg e rever os CVEs do pacote FFmpeg do Alpine dessa imagem, conferir as licenças, trocar versão e digest e refazer a lista "Antes de liberar".

## Antes de liberar

Com câmeras de teste e com o "pode aplicar" do responsável; marque cada item. A lista completa e os motivos estão no ADR 0033 D15.

- [ ] **Ordem do EasyPanel:** a `api` já estava em `172.31.255.2` na rede `media-link` antes de qualquer `MEDIA_*` ser preenchida ([easypanel.md](easypanel.md), "Câmeras").
- [ ] **Relógios:** NTP sincronizado aqui e no servidor do EasyPanel.
- [ ] **1935:** `docker port scvc-mediamtx` mostra 1935 só em `0.0.0.0`; de um endereço IPv6, a 1935 não responde.
- [ ] **Portas da internet** (`nmap` de fora): só 22 (com limite de tentativas e só com chave: um login com senha é recusado), 80, 443/tcp, 1935/tcp e 8189/udp respondem; a 8189 não responde em IPv6 (`docker port scvc-mediamtx` mostra só `0.0.0.0`); 8888, 8889, 8554, 9996 e 9997 não. O servidor do EasyPanel continua sem porta publicada e sem domínio para a 8082.
- [ ] **Rede privada:** a API alcança a 9997; o MediaMTX alcança `/internal/media/auth`; uma chamada sem a senha recebe 401. Política sem `*:*`; de um aparelho sem tag, 9996 e 9997 não respondem.
- [ ] **Nome:** de dentro do `mediamtx`, o nome de `MEDIA_API_AUTH_HOST` resolve para `100.64.0.0/10` (ou é o IP).
- [ ] **Rede do Docker:** só `caddy` e `mediamtx` na rede `media` (`docker network inspect scvc-media_media`), e o Caddy não tem rota para 9996/9997.
- [ ] **Isolamento da cópia interna:** `docker compose config` mostra o `mediamtx` na rede `media`, sem `network_mode: host`, sem `network_mode: service:mediamtx`, e 8554 não publicada.
- [ ] **Câmeras de teste:** as duas formas de endereço (chave na query e chave no caminho) → cópia → `cam/<câmera>` toca; um envio com áudio AAC deixa `cam/<câmera>` sem faixa de áudio (`/v3/paths/get`); CPU, memória e atraso da cópia medidos; a cópia sem `MEDIA_REMUX_SECRET` é recusada em `in/` e em `cam/`; o MediaMTX expande a senha no comando (se não expandir, o comando passa a rodar por `sh -c`, e isso volta ao ADR).
- [ ] **Teste de campo (A9 e Q7):** colar o endereço com a chave na query na câmera (com a chave no caminho, se falhar); a câmera envia H.265 por RTMP, e Chrome, Edge e Safari tocam (WebRTC e HLS)? `MEDIA_H265_ENABLED` conforme o resultado; 512 kbps, sem B-frames, microfone desligado; suporte a RTMPS. O resultado é registrado em `backend/crates/monitoring/docs/media-server.md`.
- [ ] **Critérios AC-1 a AC-22 na pilha real:** Online em até 10 s, atraso abaixo de 2 s, Offline em até 30 s, a troca de chave derruba o envio, um codec recusado, isolamento entre empresas, renovação a cada 15 minutos; um player que não renova é cortado em 15 minutos, por WHEP e por HLS.
- [ ] **Comportamento da autorização no MediaMTX 1.21.4:** para RTMP (envio), RTSP (cópia), WHEP e HLS, o que acontece num 401 e num 403 da API; e quantas autorizações por sessão WHEP e por sessão HLS (hls.js e o player do Safari): tem de ser **uma por sessão**. Se não for, volta ao arquiteto antes de liberar.
- [ ] **Queda para HLS:** com a UDP 8189 bloqueada, o player passa para HLS em até 5 s.
- [ ] **Sem segredo no repositório;** `docker compose up` num servidor limpo só com o `.env` funciona.
- [ ] **Processos:** `hidepid=2` ativo; só este compose, o Tailscale e o sistema no servidor; nenhum usuário além do administrador.
- [ ] **Limite da 1935:** N câmeras de teste (o número do maior local) atrás de um mesmo endereço conectam, e reconectam depois de uma queda simulada (cortar e voltar a internet) e depois de um `docker compose up -d` desta pilha; desse endereço, conexões além de `C` e conexões novas além de `R` por minuto são descartadas; valores na tabela de "Firewall".
- [ ] **Configuração do MediaMTX:** `hlsCDNSecret` vazio na configuração em uso (`/v3/config/global/get`, pela API de controle).
- [ ] **Logs:** os dois serviços no driver `journald` (`docker inspect -f '{{.HostConfig.LogConfig.Type}}' scvc-mediamtx scvc-media-caddy`); `systemd-analyze cat-config systemd/journald.conf` mostra os valores de `scvc-retention.conf`; `systemctl list-timers scvc-journal-vacuum.timer` mostra o timer ativo; depois que ele rodar, `journalctl -o short-iso --no-pager | head -1` não mostra nenhuma entrada com mais de 90 dias; uma linha de acesso do Caddy de um pedido HLS não tem `vt` nem query nenhuma.
- [ ] **Imagens:** `mediamtx` e `caddy` fixadas por digest em `deploy/media/docker-compose.yml`.
- [ ] **FFmpeg:** `-buildconf` da imagem fixada sem `--enable-nonfree`, registrado em `backend/crates/monitoring/docs/media-server.md`.
