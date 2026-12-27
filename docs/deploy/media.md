# Servidor de vídeo (câmeras ao vivo)

Guia do servidor de vídeo das câmeras (ADR 0033). As câmeras das fazendas e da cerealista enviam o vídeo (RTMP) para este servidor; o navegador assiste direto dele (WebRTC, ou HLS quando o WebRTC não passa), com uma autorização curta emitida pela API. **Cada envio e cada visualização é autorizado pela API**, que fica no EasyPanel; os dois servidores conversam só pela rede privada Tailscale. O lado do EasyPanel está em [easypanel.md](easypanel.md), seção "Câmeras".

**Ainda não validado em produção.** O que já foi conferido, em 2026-11-26, no servidor de desenvolvimento (Ubuntu 24.04.5, Docker 29.10.0, Docker Compose 5.8.0, systemd 255), não no servidor de vídeo: os arquivos de `deploy/media/` passaram em `docker compose config`; a imagem do Caddy foi construída uma vez (Caddy 2.11.9 com `caddy-ratelimit` v0.1.0) e, dentro dela, o `Caddyfile` passou em `caddy validate`, o 121º pedido de sessão recebeu 429 e nenhuma linha de log trouxe o `vt`; as unidades systemd passaram em `systemd-analyze verify` (sem instalar o script); e o MediaMTX 1.21.4 carregou o `mediamtx.yml` com as variáveis, com o sistema de arquivos só de leitura. Nada disso rodou com câmeras, e tudo isso é conferido de novo no servidor de vídeo ("Antes de liberar"). A primeira subida é no próprio servidor de vídeo, com câmeras de teste, antes de liberar, e só com o "pode aplicar" do responsável.

## Ordem

1. **EasyPanel primeiro** ([easypanel.md](easypanel.md), "Câmeras"): o Deploy com a rede `media-link`, os três segredos gerados (`MEDIA_AUTH_SECRET`, `MEDIA_REMUX_SECRET`, `MEDIA_VIEWER_TOKEN_SECRET`) e o `tailscale` de pé, para ler o endereço Tailscale dele (vai em `MEDIA_API_AUTH_HOST` daqui).
2. **Este servidor:** "Servidor", "Tailscale", "Firewall", "Logs" e "Subir", nessa ordem.
3. As `MEDIA_*` no EasyPanel e o Deploy com o perfil `media`.
4. "Antes de liberar".

## O que sobe

| Serviço | O que é | Exposto? |
|---|---|---|
| `mediamtx` | MediaMTX 1.21.4 com FFmpeg (imagem `bluenviron/mediamtx:1.21.4-ffmpeg`, fixada por digest). Recebe o RTMP das câmeras, tira o áudio (cópia só do vídeo, sem recompressão, de `in/<câmera>` para `cam/<câmera>`) e entrega WebRTC e HLS | 1935/tcp (RTMP) e 8189/udp (WebRTC) na internet, só IPv4; 9997 (API de controle) só no endereço Tailscale do servidor; 8888 e 8889 só na rede interna do Docker; o RTSP (8554) só no loopback do próprio contêiner |
| `caddy` | HTTPS automático em `media.<domínio>`; só repassa `/cam/<câmera>/whep` (e as sessões WHEP) e os arquivos HLS de `/cam/<câmera>/`; o resto é 404. Limita por endereço os pedidos que abrem uma sessão (veja "Limites"). Imagem construída aqui, de `deploy/media/caddy/Dockerfile` (Caddy 2.11.9 com o módulo `rate_limit`) | 80 e 443/tcp, só IPv4 |

Na rede interna do Docker (`media`, faixa `172.30.10.0/24`) ficam **só** `mediamtx` e `caddy`. A API de controle do MediaMTX (9997) não tem senha própria (a API do sistema é a única que a usa, protegida pela rede): **antes de qualquer outro serviço entrar nessa rede** (o detector futuro, por exemplo), o ADR 0033 D4 ("What the exclusion risks") é cumprido primeiro. O espaço do `detector` no compose fica comentado até lá.

Os dois contêineres rodam sem capacidades (o Caddy só com a de abrir as portas 80 e 443), com `no-new-privileges`, sistema de arquivos só de leitura (`/tmp` pequeno, sem execução) e limites de processos e de memória.

## Servidor

- VPS dedicada (ADR 0033 A7): 4 vCPU, 8 GB, 100 GB SSD, Ubuntu 24.04, em São Paulo se houver. Só este compose, o Tailscale e o sistema operacional; nenhum usuário de login além do administrador, nenhum agente de terceiros.
- **DNS:** `media.<domínio>` tem **só registro A** (o IPv4 deste servidor), nunca AAAA: pelo IPv6 o Caddy veria todos os clientes com um endereço só, e o limite por endereço deixaria de funcionar. **Na Cloudflare, o registro fica em "DNS only" (nuvem cinza)**: com o proxy ligado, o Caddy não obtém o certificado (visto em 2026-12-02), o RTMP (1935) e o WebRTC (8189/udp) não passam pelo proxy, e o Caddy veria só os endereços da Cloudflare. Produção: `media.<domínio>`, A para o IP da VPS, DNS only.
- **Relógio:** NTP ligado (`timedatectl` mostra `System clock synchronized: yes`). O mesmo no servidor do EasyPanel: a troca de chave de uma câmera conta com no máximo 30 s de diferença entre os dois.
- **Processos escondidos:** `/proc` com `hidepid=2` (a linha de comando do FFmpeg leva a senha da cópia interna). Em `/etc/fstab`: `proc /proc proc defaults,hidepid=2 0 0`, e `sudo mount -o remount,hidepid=2 /proc`. Confira: um `ps aux` de um usuário que não é root não mostra nenhuma linha `ffmpeg`.
- **Docker** e **Docker Compose** instalados pelo script oficial da Docker, que configura o repositório oficial: `curl -fsSL https://get.docker.com -o get-docker.sh`, leia o script, e `sudo sh get-docker.sh` (usado em 2026-12-02). Confira com `docker --version` e `docker compose version`.
- **Arquivos:** copie a pasta `deploy/media/` do repositório para `/opt/scvc-media` (dono root). Todos os comandos deste guia rodam de dentro dela (`cd /opt/scvc-media`).

## Tailscale

1. **Política da rede privada primeiro** (painel do Tailscale → Access controls), antes de qualquer `tailscale up` com tag: uma tag só pode ser anunciada depois que a política salva a declara em `tagOwners`; sem isso o `--advertise-tags` é recusado. A política padrão do Tailscale libera tudo: ela é **substituída**, não acrescentada. Fica exatamente assim:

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
2. No servidor de vídeo, com a política já salva: instale o Tailscale e entre na rede com a tag `tag:media` (`sudo tailscale up --advertise-tags=tag:media`). No painel, a máquina aparece com a tag `tag:media`. Anote o endereço dele (`tailscale ip -4`, `100.x.y.z`): é o `MEDIA_TAILSCALE_IP` daqui e entra no `MEDIA_API_URL` do EasyPanel.
3. Gere a chave de autenticação do lado do EasyPanel: uso único, pré-aprovada, tag `tag:scvc-api` (vai em `TS_AUTHKEY`, veja [easypanel.md](easypanel.md)).
4. **Endereço do `tailscale` do EasyPanel** (`MEDIA_API_AUTH_HOST` daqui): o **IPv4 Tailscale** dele, lido no servidor do EasyPanel com `docker exec scvc-tailscale tailscale ip -4` (`100.x.y.z`). Ele não muda enquanto o volume `tsstate` existir; se o `tailscale` virar um nó novo (volume perdido ou apagado), leia o endereço de novo, troque no `.env` daqui e recrie o `mediamtx` (`docker compose up -d --force-recreate mediamtx`). O nome `scvc-api.<tailnet>.ts.net.` (completo, com o ponto final) só pode ser usado se resolver de dentro do `mediamtx` (item "Nome" de "Antes de liberar"); nunca um nome curto.

**Tailnet de produção (2026-12-02):** uma tailnet nova, só com estas duas máquinas, **sem Tailnet Lock**. A anterior tinha o Tailnet Lock ligado com a chave de assinatura num aparelho que não existe mais, o que impedia aprovar máquinas novas. Se o Tailnet Lock for ligado um dia, guarde a chave de recuperação (disablement secret) no cofre e assine cada máquina nova (`tailscale lock sign`) antes de ela conversar com as outras. Endereços: servidor de vídeo `<IP Tailscale do vídeo>` (`tag:media`), `tailscale` do EasyPanel `<IP Tailscale do EP>` (`tag:scvc-api`); os valores reais ficam no ambiente dos servidores e no cofre de senhas; a lista de conferência com comandos está em [media-go-live-checklist.md](media-go-live-checklist.md).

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

- O Docker passa por cima do `ufw` nas portas publicadas, por isso o próprio compose é o controle: 80, 443, 1935 e 8189 só em IPv4 (`0.0.0.0`) e 9997 só no endereço Tailscale. Não habilite IPv6 nessas portas: é uma mudança à parte, que volta ao ADR.
- **Publicar no endereço Tailscale mesmo antes de ele existir.** No boot, o Docker pode subir antes do Tailscale ter o endereço `100.x.y.z`; sem este ajuste, o `mediamtx` não sobe e o Docker não tenta de novo:

  ```sh
  sudo install -m 0644 host/sysctl.d/60-scvc-nonlocal-bind.conf /etc/sysctl.d/
  sudo sysctl --system
  ```

  Confira com `sysctl net.ipv4.ip_nonlocal_bind` (tem de dar `1`). O `rp_filter` fica no padrão do Ubuntu.
- **Regras da cadeia `DOCKER-USER`** (o limite por origem na 1935, e 9996/9997 aceitas só quando chegam pela interface `tailscale0`), numa unidade que roda de novo sempre que o Docker reinicia:

  ```sh
  sudo install -d -m 0700 /etc/scvc
  printf 'C=%s\nR=%s\n' 4 12 | sudo tee /etc/scvc/docker-user.env >/dev/null
  sudo chmod 0600 /etc/scvc/docker-user.env
  sudo install -m 0755 host/scvc-docker-user.sh /usr/local/sbin/
  sudo install -m 0644 host/scvc-docker-user.service /etc/systemd/system/
  sudo systemctl daemon-reload
  sudo systemctl enable --now scvc-docker-user.service
  sudo iptables -S DOCKER-USER
  ```

  Troque `4` e `12` pelos valores de `C` e `R` da tabela "Limites". A saída tem de mostrar, uma vez cada, a regra de 9996:9997 (`-p tcp -m conntrack --ctorigdstport 9996:9997 --ctdir ORIGINAL ! -i tailscale0 -j DROP`; o `--ctdir ORIGINAL` deixa passar as respostas das conexões que a API abre pelo Tailscale), as duas regras da 1935 e o `RETURN` no fim. Para mudar `C` ou `R`: edite `/etc/scvc/docker-user.env` e `sudo systemctl restart scvc-docker-user.service`.

## Limites

- **1935 (cadeia `DOCKER-USER`).** As câmeras de uma fazenda saem todas pelo mesmo endereço da Starlink, então o limite é **por local, não por câmera**: `C = 2 × câmeras do maior local` conexões simultâneas por endereço e `R = 6 × câmeras do maior local` conexões novas por minuto.
- **443 (Caddy).** Os pedidos que abrem uma sessão (`POST /cam/<câmera>/whep` e `GET /cam/<câmera>/index.m3u8`) são limitados a **120 por minuto por endereço** (janela deslizante); além disso, a resposta é 429 com `Retry-After` e nada chega ao MediaMTX nem à API. 120 cobre um escritório de fazenda atrás de um endereço só abrindo a grade de 16 câmeras em 3 computadores, todos caindo para HLS ao mesmo tempo (16 × 3 × 2 = 96). Os outros pedidos (sessão WHEP já aberta, listas, partes e segmentos do HLS) não contam.

Outro valor só com o motivo registrado. Revise a tabela a cada câmera nova ou usuário a mais num mesmo local.

| Data | Limite | Contagem usada | Valor | Motivo, se diferente da regra |
|---|---|---|---|---|
| 2026-12-02 | 1935, `C` | câmeras do maior local: 1 | 2 | |
| 2026-12-02 | 1935, `R` | câmeras do maior local: 1 | 6 | |
| 2026-11-26 | 443, sessões por minuto por endereço | 16 câmeras × 3 usuários × 2 | 120 | |

## Logs

- A linha mais antiga tem de ter menos de 90 dias (a retenção dos eventos das câmeras). Por isso os serviços usam o driver `journald` do Docker (cada linha marcada com o nome do contêiner; `docker compose logs` continua funcionando), e o journald do servidor é a única retenção, dos contêineres e do sistema.
- Instale os arquivos de `host/` (de dentro de `/opt/scvc-media`; uma vez, e de novo quando mudarem no repositório):

  ```sh
  sudo install -d /etc/systemd/journald.conf.d
  sudo install -m 0644 host/journald.conf.d/scvc-retention.conf /etc/systemd/journald.conf.d/
  sudo install -m 0644 host/scvc-journal-vacuum.service host/scvc-journal-vacuum.timer /etc/systemd/system/
  sudo systemctl restart systemd-journald
  sudo systemctl daemon-reload
  sudo systemctl enable --now scvc-journal-vacuum.timer
  ```

  O journald guarda em disco (`Storage=persistent`), cada arquivo cobre no máximo um dia (`MaxFileSec=1day`), nada passa de 88 dias (`MaxRetentionSec=88d`), o total fica em até 5 GB (`SystemMaxUse=5G`; pode apagar antes, nunca depois), e nada é copiado para o `/var/log/syslog` (`ForwardToSyslog=no`), que tem outra retenção. O timer roda todo dia (`Persistent=true`: também ao ligar, se perdeu a hora) `journalctl --rotate --vacuum-time=88d`, então a linha mais antiga que sobra tem menos de 90 dias, mesmo num dia sem nenhum log.
- Os logs ficam só no servidor, nunca são enviados para fora e são tratados como segredo: os do MediaMTX podem ter a chave das câmeras que usam a forma com a chave no caminho, e os dois têm IPs de câmeras e de quem assiste. Os do MediaMTX também podem ter o `MEDIA_REMUX_SECRET` (quando a cópia interna falha, o FFmpeg escreve o endereço dela): se o journal sair do servidor, troque o `MEDIA_REMUX_SECRET` nos dois lugares (`.env` daqui e Environment do EasyPanel) e reinicie as duas pilhas. O Caddy apaga dos seus logs (de acesso e de erro) a query inteira (onde vai a autorização de quem assiste) e os cabeçalhos `Authorization` e `Cookie`.

## Subir

1. `cp env.example .env`, `chmod 600 .env`, e preencha:

   | Variável | Valor |
   |---|---|
   | `MEDIA_DOMAIN` | `media.<domínio>` (só registro A, para o IP deste servidor, não para o do EasyPanel) |
   | `MEDIA_PUBLIC_IP` | o IPv4 público deste servidor |
   | `MEDIA_TAILSCALE_IP` | o endereço Tailscale deste servidor (`100.x.y.z`) |
   | `MEDIA_API_AUTH_HOST` | o IPv4 Tailscale do `tailscale` do EasyPanel (veja "Tailscale", passo 4) |
   | `WEB_PUBLIC_URL` | `https://app.<domínio>` |
   | `MEDIA_AUTH_SECRET`, `MEDIA_REMUX_SECRET` | os **mesmos** valores do Environment do EasyPanel |
   | `MEDIA_MTX_PIDS_LIMIT`, `MEDIA_MTX_MEM_LIMIT` | opcionais (`1024` e `6g`); depois da medição da cópia interna ("Antes de liberar", "Câmeras de teste"), 2 × o pico de processos e 2 × o pico de memória do contêiner `mediamtx` |

2. `docker compose up -d --build` e `docker compose logs -f`. A primeira subida constrói a imagem do Caddy (alguns minutos) e o Caddy pede o certificado sozinho (as portas 80 e 443 precisam estar abertas).
3. **Mudou o `Caddyfile`?** `docker compose up -d --force-recreate caddy`. Nunca `caddy reload`: o endpoint de administração do Caddy fica desligado.

Os segredos ficam só nesse `.env` e no cofre de senhas; nunca no repositório.

| Data | Câmeras publicando | Pico de memória | Pico de processos | `MEDIA_MTX_MEM_LIMIT` | `MEDIA_MTX_PIDS_LIMIT` |
|---|---|---|---|---|---|
| (a preencher na medição) | | | | | |

## Imagens e licenças

As imagens estão fixadas por digest em `deploy/media/docker-compose.yml`, em `deploy/media/caddy/Dockerfile` e (o `tailscale`) em `deploy/docker-compose.yml`:

| Imagem | Versão | Digest |
|---|---|---|
| `bluenviron/mediamtx` | `1.21.4-ffmpeg` | `sha256:1fa0abbefb6f181bf0da075c65a75505ee43bb9996e4a4b5fd30a4ab7dea01e6` |
| `caddy` (base) | `2.11.9` | `sha256:4851e54a46b206517c574821bb5cc67f170d2156041e9fbc4c9193b45e84a75b` |
| `caddy` (construção) | `2.11.9-builder` | `sha256:cda07fe9d82728c7ac44d844306d435e98131423dc7b114f05a8a8ecfff94707` |
| `tailscale/tailscale` | `v1.104.7` | `sha256:72c1e19e0aedca96b8533bbb0b4368564410ff20b17e53b804eb6c1f04a31be4` |

**Caddy com limite de pedidos:** a imagem `scvc-media-caddy:2.11.9-ratelimit` é construída aqui com `xcaddy build v2.11.9 --with github.com/mholt/caddy-ratelimit@v0.1.0` (Apache-2.0). O Go confere o checksum do módulo no `sum.golang.org`. Trocar a versão do módulo é uma atualização como as outras: uma tag, ou um commit com pelo menos duas semanas.

**FFmpeg (licença):** a imagem do MediaMTX só é aceita se o FFmpeg dela não tiver `--enable-nonfree`. Confira com `docker run --rm --entrypoint ffmpeg <imagem@digest> -hide_banner -buildconf | grep -c -- --enable-nonfree` (tem de dar `0`); a saída completa fica registrada, com o digest, em `backend/crates/monitoring/docs/media-server.md`.

**Atualizar uma imagem** é uma tarefa à parte: ler as notas da versão e o `mediamtx.yml` de referência dela, repetir a conferência do FFmpeg e rever os CVEs do pacote FFmpeg do Alpine dessa imagem, conferir as licenças, trocar versão e digest e refazer a lista "Antes de liberar".

## Antes de liberar

Com câmeras de teste e com o "pode aplicar" do responsável; marque cada item. A lista completa e os motivos estão no ADR 0033 D15.

- [ ] **Ordem do EasyPanel:** a `api` já estava em `172.31.255.2` na rede `media-link` antes de qualquer `MEDIA_*` ser preenchida ([easypanel.md](easypanel.md), "Câmeras").
- [ ] **Relógios:** NTP sincronizado aqui e no servidor do EasyPanel.
- [ ] **1935:** `docker port scvc-mediamtx` mostra 1935 só em `0.0.0.0`; de um endereço IPv6, a 1935 não responde.
- [ ] **Portas da internet** (`nmap` de fora): só 22 (com limite de tentativas e só com chave: um login com senha é recusado), 80, 443/tcp, 1935/tcp e 8189/udp respondem; a 8189 não responde em IPv6 (`docker port scvc-mediamtx` mostra só `0.0.0.0`); 8888, 8889, 8554, 9996 e 9997 não. O servidor do EasyPanel continua sem porta publicada e sem domínio para a 8082.
- [ ] **Rede privada:** a API alcança a 9997; o MediaMTX alcança `/internal/media/auth`; uma chamada sem a senha recebe 401. Política sem `*:*`; de um aparelho sem tag, 9996 e 9997 não respondem.
- [ ] **Nome:** `MEDIA_API_AUTH_HOST` é o IPv4 Tailscale do `tailscale` do EasyPanel; se for o nome, ele resolve de dentro do `mediamtx` para `100.64.0.0/10`.
- [ ] **Rede do Docker:** só `caddy` e `mediamtx` na rede `media` (`docker network inspect scvc-media_media`), e o Caddy não tem rota para 9996/9997.
- [ ] **Isolamento da cópia interna:** `docker compose config` mostra o `mediamtx` na rede `media`, sem `network_mode: host`, sem `network_mode: service:mediamtx`, e 8554 não publicada.
- [ ] **Câmeras de teste:** as duas formas de endereço (chave na query e chave no caminho) → cópia → `cam/<câmera>` toca; um envio com áudio AAC deixa `cam/<câmera>` sem faixa de áudio (`/v3/paths/get`); a cópia sem `MEDIA_REMUX_SECRET` é recusada em `in/` e em `cam/`; o MediaMTX expande a senha no comando (se não expandir, o comando passa a rodar por `sh -c`, e essa troca é registrada em `backend/crates/monitoring/docs/media-server.md`).
  - CPU, memória e atraso da cópia medidos com o maior número de câmeras previsto publicando; `MEDIA_MTX_MEM_LIMIT` = 2 × o pico de memória e `MEDIA_MTX_PIDS_LIMIT` = 2 × o pico de processos do contêiner, no `.env` e na tabela de "Subir".
- [ ] **Teste de campo (A9 e Q7):** colar o endereço com a chave na query na câmera (com a chave no caminho, se falhar); a câmera envia H.265 por RTMP, e Chrome, Edge e Safari tocam (WebRTC e HLS)? `MEDIA_H265_ENABLED` conforme o resultado; 512 kbps, sem B-frames, microfone desligado; suporte a RTMPS. O resultado é registrado em `backend/crates/monitoring/docs/media-server.md`.
- [ ] **Critérios AC-1 a AC-22 na pilha real:** Online em até 10 s, atraso abaixo de 2 s, Offline em até 30 s, a troca de chave derruba o envio, um codec recusado, isolamento entre empresas, renovação a cada 15 minutos; um player que não renova é cortado em 15 minutos, por WHEP e por HLS.
- [ ] **Comportamento da autorização no MediaMTX 1.21.4:** para RTMP (envio), RTSP (cópia), WHEP e HLS, o que acontece num 401 e num 403 da API; quantas autorizações por sessão WHEP e por sessão HLS (hls.js e o player do Safari): tem de ser **uma por sessão**; e a sessão WHEP já aberta (`PATCH`/`DELETE`), as listas, partes e segmentos do HLS não pedem autorização. Se algo for diferente, volta ao arquiteto antes de liberar.
- [ ] **Limite da 443:** de um mesmo endereço, o 121º pedido que abre sessão dentro de um minuto recebe 429 e não gera chamada a `/internal/media/auth` (os registros da rota na API não aumentam); ids de câmera desconhecidos também contam (`POST /cam/<uuid aleatório>/whep` e `GET /cam/<uuid aleatório>/index.m3u8`: o 121º recebe 429); a grade de 16 câmeras aberta em 3 navegadores atrás de um mesmo endereço toca; `media.<domínio>` não tem registro AAAA (`dig AAAA media.<domínio>` vazio); `docker port scvc-media-caddy` mostra 80 e 443 só em `0.0.0.0`.
- [ ] **Pedidos fora da contagem não chegam à API:** para cada um dos nomes que o limite não conta (`/cam/<id>/x.m3u8`, `/cam/<id>/x.mp4`, um `PATCH` WHEP para uma sessão inventada), em qualquer ritmo: conte os registros da rota `/internal/media/auth` na API antes e depois de uma rajada desses pedidos; o número não pode aumentar. Se algum deles aumentar, o Caddy passa a recusar esses nomes antes do MediaMTX, ou o alcance do limite volta ao arquiteto antes de liberar.
- [ ] **Queda para HLS:** com a UDP 8189 bloqueada, o player passa para HLS em até 5 s.
- [ ] **Sem segredo no repositório;** `docker compose up -d --build` num servidor limpo só com o `.env` funciona.
- [ ] **Processos:** `hidepid=2` ativo; só este compose, o Tailscale e o sistema no servidor; nenhum usuário além do administrador.
- [ ] **Limite da 1935:** N câmeras de teste (o número do maior local) atrás de um mesmo endereço conectam, e reconectam depois de uma queda simulada (cortar e voltar a internet) e depois de um `docker compose up -d` desta pilha; desse endereço, conexões além de `C` e conexões novas além de `R` por minuto são descartadas; valores na tabela de "Limites".
- [ ] **Configuração do MediaMTX:** `hlsCDNSecret` vazio na configuração em uso (`/v3/config/global/get`, pela API de controle).
- [ ] **Logs:** os dois serviços no driver `journald` (`docker inspect -f '{{.HostConfig.LogConfig.Type}}' scvc-mediamtx scvc-media-caddy`); `systemd-analyze cat-config systemd/journald.conf` mostra os valores de `scvc-retention.conf`; `systemctl list-timers scvc-journal-vacuum.timer` mostra o timer ativo; depois que ele rodar, `journalctl -o short-iso --no-pager | head -1` não mostra nenhuma entrada com mais de 90 dias; `grep -c -e scvc-mediamtx -e scvc-media-caddy /var/log/syslog` dá `0`; uma linha de acesso do Caddy de um pedido HLS não tem `vt` nem query nenhuma; com o `mediamtx` parado (`docker compose stop mediamtx`), um pedido HLS com `?vt=...` recebe 502 e nenhuma linha do Caddy (acesso ou erro) tem `vt` (depois, `docker compose start mediamtx`).
- [ ] **Imagens:** `mediamtx` fixada por digest em `deploy/media/docker-compose.yml`; no `deploy/media/caddy/Dockerfile`, as imagens de construção e de base por digest e o `caddy-ratelimit` numa versão exata; `docker run --rm caddy:2.11.9-builder@sha256:cda07fe9d82728c7ac44d844306d435e98131423dc7b114f05a8a8ecfff94707 go env GOSUMDB GOFLAGS GOPROXY` mostra `sum.golang.org`, nada em `GOFLAGS` e `https://proxy.golang.org,direct` (o Go confere o checksum do módulo); `docker compose exec caddy caddy list-modules` mostra `http.handlers.rate_limit`.
- [ ] **Endurecimento:** `docker inspect` dos dois serviços mostra `ReadonlyRootfs: true`, o `tmpfs` em `/tmp` e os valores de `PidsLimit` e `Memory`; `/v3/config/global/get` mostra `rtspAddress` `127.0.0.1:8554` e `apiAllowOrigins` `[]`; `docker compose exec caddy wget -qO- http://127.0.0.1:2019/config/` falha (administração desligada).
- [ ] **9996/9997 só pelo Tailscale:** `sudo iptables -S DOCKER-USER` mostra a regra `-p tcp -m conntrack --ctorigdstport 9996:9997 --ctdir ORIGINAL ! -i tailscale0 -j DROP` e as duas regras da 1935, uma vez cada, antes do `RETURN` final; com ela ativa, a API continua recebendo as respostas da 9997.
- [ ] **FFmpeg:** `-buildconf` da imagem fixada sem `--enable-nonfree`, registrado em `backend/crates/monitoring/docs/media-server.md`.
- [ ] **Deploy do EasyPanel com o perfil `media`** ([easypanel.md](easypanel.md), "Câmeras"): `backup-gate` ok, `api` saudável, `tailscale` de pé, câmeras de novo Online depois que a `api` reinicia.
- [ ] **Reinício deste servidor:** `sudo reboot` e, sem nenhum passo manual: `sysctl net.ipv4.ip_nonlocal_bind` dá `1`; `docker ps` mostra `scvc-mediamtx` e `scvc-media-caddy` de pé; `docker port scvc-mediamtx` mostra a 9997 no endereço Tailscale; `journalctl -b -u docker` não tem `cannot assign requested address`; `sudo iptables -S DOCKER-USER` mostra as regras uma vez cada; a API alcança a API de controle pela rede privada; uma câmera de teste volta a publicar e `cam/<câmera>` toca.
