# Publicar no EasyPanel

Guia para quem publica o SCVC Sistemas pela primeira vez. O que roda e como o MCP (assistente de IA) se encaixa está em [mcp.md](mcp.md); este guia cobre a pilha inteira.

**Não foi validado:** os arquivos `backend/Dockerfile`, `frontend/Dockerfile` e `deploy/docker-compose.yml` foram revisados e o compose passou em `docker compose config`, mas nenhuma imagem foi construída (o servidor de desenvolvimento não tem acesso ao Docker). O primeiro build no EasyPanel é o primeiro teste real: leia os logs dele. O `backup-gate` (backup automático no Deploy, seção "Backups") também **ainda não rodou no EasyPanel**: a lista do que confirmar no primeiro Deploy de produção está no fim de "Backup automático no Deploy".

## O que sobe

| Serviço | O que é | Exposto? |
|---|---|---|
| `postgres` | PostgreSQL 16, volume `pgdata` | não, só na rede interna |
| `api` | binário `app` (Rust), porta 8080 | sim, domínio `api.<domínio>` |
| `mcp` | binário `mcp` (Rust), porta 8081 | sim, domínio `mcp.<domínio>` |
| `web` | Next.js (standalone), porta 3000 | sim, domínio `app.<domínio>` |
| `rustfs` + `rustfs-setup` | armazenamento S3 próprio (RustFS), volume `rustfsdata`; o `rustfs-setup` só cria o bucket e sai. Ativo com `COMPOSE_PROFILES=rustfs` | só a porta 9000, em `s3.<domínio>` com HTTPS (a API exige `https://`) |
| `backup` + `backup-role` | backup diário do Postgres, criptografado, para um bucket privado do Cloudflare R2 (imagem `itbm/postgres-backup-s3`, com o papel só de leitura `backup`); o `backup-role` só cria ou atualiza esse papel e sai (veja "Backups") | não, nenhuma porta; só fala com o `postgres` pela rede interna e com o R2 pela internet |
| `backup-gate` | roda **a cada Deploy**: faz o backup do Postgres para o R2 (mesma imagem e script do `backup`, modo `gate`) e só então deixa a `api` iniciar; `Exited (0)` é normal. Se falhar, a `api` não inicia e nenhuma migração roda (veja "Backup automático no Deploy") | não, nenhuma porta; fala com o `postgres` e com o R2 |
| `backup-files` | cópia diária, criptografada, do bucket de arquivos (fotos, vídeos, PDFs, exportações) para o mesmo bucket do R2, guardando por 30 dias o que foi apagado ou trocado (imagem `rclone/rclone`; veja "Backups") | não, nenhuma porta; lê o `rustfs` pela rede interna |
| `tailscale` | câmeras ao vivo: liga a `api` ao servidor de vídeo pela rede privada Tailscale (imagem `tailscale/tailscale`). Ativo só com `media` em `COMPOSE_PROFILES` (veja "Câmeras") | não, nenhuma porta nem domínio; fica só na rede `media-link`, com a `api` |

Nenhuma porta é publicada no host: o proxy do EasyPanel (Traefik) encontra os serviços pelo nome e cuida do HTTPS.

## Antes de começar (bloqueios)

1. **Certificados da ICP-Brasil.** A API em produção não inicia sem os `*.pem` de `backend/crates/fiscal/certs/icp-brasil/`. As raízes v5, v10, v11, v12 e v13 já estão no repositório, com a origem e os hashes registrados no `README.md` da pasta. O ITI só publica o SHA-512 dos ZIPs (no mesmo servidor dos arquivos), então vale conferir os SHA-256 do README contra um download independente, e a cadeia da SEFAZ só é confirmada em homologação.
2. **Repositório público.** O EasyPanel lê o código pelo endereço `https://github.com/Soul-Tech-Agency/scvc-system.git`, sem chave e sem token. Um serviço criado antes com o endereço SSH (`git@github.com:...`) continua precisando da chave de deploy cadastrada em GitHub → Settings → Deploy keys: não a apague enquanto a origem do serviço não for trocada para o endereço `https://`. Como qualquer pessoa lê o repositório, nenhum segredo nem dado real entra nele.
3. **Domínios.** Quatro nomes apontando (registro A) para o IP do servidor: `app.<domínio>`, `api.<domínio>`, `mcp.<domínio>` e `s3.<domínio>` (o armazenamento).
4. **E-mail (Resend).** Crie a conta em resend.com, adicione o domínio de envio em **Domains** e crie os registros DNS que ele mostrar (SPF e DKIM; opcionalmente DMARC) no provedor do seu domínio. Espere o domínio ficar **Verified**: sem isso o Resend recusa o envio. Depois crie uma chave em **API Keys** (permissão de envio) e guarde-a: ela é o `SMTP_PASSWORD`. O `SMTP_FROM` é um endereço desse domínio verificado (por exemplo `SCVC Sistemas <nao-responda@seudominio.com.br>`).
5. **WhatsApp (Evolution API).** A Evolution API pode ser outro serviço do EasyPanel (há um template no catálogo): instale-o em seu próprio projeto ou serviço, com um domínio próprio em HTTPS (por exemplo `evolution.<domínio>`). Abra o painel dele, crie uma instância e conecte-a ao WhatsApp lendo o **QR code** com o celular do número que vai enviar as mensagens. Anote o nome da instância e o **token da instância**; a chave global (`AUTHENTICATION_API_KEY` do serviço) nunca vai para este sistema. Se o celular desconectar, a instância precisa ler o QR code de novo.

## Passo a passo

1. No EasyPanel: **Create Project** (por exemplo `scvc`).
2. **+ Service → Compose.** Origem **Git**: o repositório, a branch de produção e o caminho do arquivo `deploy/docker-compose.yml`. (Se a sua versão do EasyPanel só aceitar colar o YAML, o `build:` não funciona sem o código: use a alternativa de serviços App, abaixo.)
3. Aba **Environment**: cole os nomes de `deploy/env.example` e preencha (tabela a seguir). **O R2 dos backups tem de estar pronto antes do primeiro Deploy** ("Criar o bucket e o token no R2", com as variáveis `BACKUP_*`): o `backup-gate` roda em todo Deploy e, sem backup, a `api` não inicia.
4. **Domains** (na aba do serviço Compose, um por serviço): `app.<domínio>` → `web`, porta 3000; `api.<domínio>` → `api`, porta 8080; `mcp.<domínio>` → `mcp`, porta 8081; `s3.<domínio>` → `rustfs`, porta 9000. HTTPS ligado nos quatro (Let's Encrypt do EasyPanel).
5. **Deploy.** A ordem é automática: `postgres` saudável → `backup-role` (papel só de leitura) → `backup-gate` (backup do banco para o R2) → `api` (roda as migrações ao iniciar) saudável → `mcp` e `web`. No primeiro Deploy o `backup-gate` guarda o primeiro dump (ainda não há backup anterior com que comparar) e termina em `Exited (0)`.
6. **Bloqueie `POST /oauth/introspect` em `api.<domínio>` (obrigatório, veja "Ajustes no proxy"): não publique o sistema para os usuários antes de passar no teste de lá.**
7. Confira o primeiro boot (abaixo).

**Alternativa: um serviço App por contêiner.** `api`: origem Git, build Dockerfile `backend/Dockerfile`, contexto `backend`, argumento de build `--target api` (se a tela não aceitar `target`, use o Compose). `mcp`: o mesmo com `--target mcp`. `web`: Dockerfile `frontend/Dockerfile`, contexto `frontend`, argumento de build `NEXT_PUBLIC_API_URL`. `postgres`: serviço Postgres do EasyPanel (versão 16). As variáveis são as do `docker-compose.yml`; troque `postgres` por o nome interno que o EasyPanel mostrar no `DATABASE_URL`.

## Variáveis

Todas ficam só na aba Environment do EasyPanel. Nada disso vai para o Git, para chat ou para log.

| Variável | Como obter |
|---|---|
| `WEB_PUBLIC_URL` | `https://app.<domínio>` (sem barra no final). Também é a origem permitida pelo CORS. |
| `API_PUBLIC_URL` | `https://api.<domínio>` |
| `MCP_PUBLIC_URL` | `https://mcp.<domínio>/mcp` (termina em `/mcp`, em minúsculas) |
| `POSTGRES_PASSWORD` | `openssl rand -hex 24` (use hex: a senha vai dentro de uma URL) |
| `AUTH_CODE_SECRET` | `openssl rand -base64 48` |
| `CERTIFICATE_KEY` | `openssl rand -base64 32`. **Guarde uma cópia fora do servidor:** perdê-la obriga a reenviar todos os certificados A1 das empresas. |
| `NFE_SUPPLIER_CNPJ`, `NFE_SUPPLIER_CONTACT`, `NFE_SUPPLIER_EMAIL`, `NFE_SUPPLIER_PHONE`, `NFE_CSRT_PR_HOMOLOGATION_ID`, `NFE_CSRT_PR_HOMOLOGATION_CODE`, `NFE_CSRT_PR_PRODUCTION_ID`, `NFE_CSRT_PR_PRODUCTION_CODE` | opcionais: o responsável técnico e o código (CSRT) que a Receita do Paraná exige na NF-e. Sem elas, só as notas de empresas do Paraná são recusadas. Veja "CSRT do Paraná". |
| `MCP_INTROSPECTION_SECRET` | `openssl rand -base64 48` (a mesma, nos dois serviços; o compose já usa uma só variável) |
| `APP_NAME` | opcional; o padrão é `SCVC Sistemas` (nome nas mensagens aos usuários) |
| `SMTP_PASSWORD` | a chave de API do Resend (passo 4). |
| `SMTP_FROM` | endereço em um domínio verificado no Resend. |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_USERNAME` | já vêm prontos para o Resend (`smtp.resend.com`, `465` com TLS direto, `resend`); só mude se trocar de provedor. |
| `EVOLUTION_API_URL` | `https://evolution.<domínio>` (tem de ser `https://` em produção, senão a API não inicia). |
| `EVOLUTION_INSTANCE`, `EVOLUTION_INSTANCE_TOKEN` | nome e token **da instância** (passo 5), nunca a chave global. |
| `COMPOSE_PROFILES` | `rustfs` para subir o RustFS junto (padrão deste guia). Vazio se usar um S3 externo (e então apague os serviços `rustfs*` ou deixe-os sem uso). |
| `RUSTFS_ACCESS_KEY` | `openssl rand -hex 16` (a chave do administrador do RustFS). |
| `RUSTFS_SECRET_KEY` | `openssl rand -hex 32` |
| `S3_ENDPOINT` | com RustFS: `https://s3.<domínio>`. Externo: veja "Armazenamento". |
| `S3_REGION` | com RustFS: `us-east-1`. |
| `S3_BUCKET` | o nome do bucket, por exemplo `scvc` (letras minúsculas, números e hífens). O `rustfs-setup` o cria. |
| `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` | com RustFS: os mesmos valores de `RUSTFS_ACCESS_KEY` e `RUSTFS_SECRET_KEY` (as duas variáveis precisam ser iguais). Externo: a chave do provedor. |
| `TRUSTED_PROXY_HOPS` | `1` (padrão): só o Traefik do EasyPanel está na frente. |
| `CLIENT_IP_HEADER`, `CLOUDFLARE_IP_RANGES` | só se o Cloudflare estiver na frente (nuvem laranja): `CLIENT_IP_HEADER=cf-connecting-ip` e as faixas publicadas em cloudflare.com/ips, separadas por vírgula. |
| `ASSISTANT_MULTI_COMPANY` | opcional, `false` por padrão. `true` para conectar o assistente a várias empresas. |
| `SCALE_APP_DOWNLOAD_BASE_URL` | opcional, vazio por padrão. `https://github.com/Soul-Tech-Agency/scvc-system/releases` para o botão de download do app da balança. Só muda depois de publicar a versão no endereço novo (`desktop/scale-app/docs/release.md`, passo 7). |
| `AWAITING_ALERT_MODE` | opcional, `hourly` (padrão) ou `immediate`. Só é lido a partir da int-wave2; antes disso é ignorado. |
| `BACKUP_S3_ENDPOINT` | endpoint S3 da conta do R2: `https://<id da conta>.r2.cloudflarestorage.com` (veja "Backups"). |
| `BACKUP_S3_BUCKET` | o bucket **privado** só de backups no R2, por exemplo `scvc-backups` (não use o bucket de arquivos da API). |
| `BACKUP_S3_ACCESS_KEY_ID`, `BACKUP_S3_SECRET_ACCESS_KEY` | o token do R2 restrito a esse bucket (Object Read & Write). |
| `BACKUP_ENCRYPTION_PASSPHRASE` | `openssl rand -base64 48`. **Guarde no cofre de senhas antes do primeiro deploy:** sem ela os backups não servem para nada. |
| `BACKUP_SCHEDULE` | opcional, `0 6 * * *` (padrão): todo dia às 06:00 UTC, 03:00 em Brasília. Formato cron de 5 campos. |
| `BACKUP_KEEP_DAYS` | opcional, `30` (padrão): o `backup` apaga os backups com mais dias que isso (veja as proteções em "Backups"). Tem de ser **maior** que o bloqueio do R2 (28 dias) e **no máximo** `BACKUP_FILES_KEEP_DAYS`. |
| `BACKUP_KEEP_MIN` | opcional, `7` (padrão): os backups mais novos que nunca são apagados por idade. |
| `BACKUP_MIN_SIZE_PERCENT` | opcional, `50` (padrão): um backup com menos que essa porcentagem do tamanho do anterior faz a execução falhar sem apagar nada. |
| `BACKUP_HEARTBEAT_URL` | opcional: URL de um monitor externo chamada a cada backup do banco (`/fail` no fim quando falha). Veja "Alerta de backup parado". |
| `BACKUP_GATE_TIMEOUT` | opcional, `300` (padrão), em segundos: o tempo máximo do backup que roda em todo Deploy (`backup-gate`); passou disso, o backup é interrompido e a `api` não inicia. O mínimo é 60 (valores menores sobem para 60). Mantenha **pelo menos 5 vezes** o último `took Ns` do log. |
| `BACKUP_PREDEPLOY_SKIP`, `BACKUP_PREDEPLOY_FORCE` | **só em emergência e só para um Deploy** (veja "Emergência: Deploy com o backup falhando"): a data de hoje em UTC, `AAAA-MM-DD`. Só o `backup-gate` os lê. **Apague logo depois do Deploy; não os grave em `env.example`.** |
| `BACKUP_POSTGRES_PASSWORD` | `openssl rand -hex 24`: a senha do papel só de leitura `backup`, que o serviço `backup-role` cria. Não é a `POSTGRES_PASSWORD`. |
| `BACKUP_S3_PREFIX` | opcional, `scvc` (padrão): a "pasta" dos backups dentro do bucket. |
| `BACKUP_FILES_ENCRYPTION_PASSPHRASE` | `openssl rand -base64 48`, **diferente** da do Postgres. Também vai para o cofre antes do primeiro deploy: sem ela a cópia dos arquivos não serve para nada. |
| `BACKUP_FILES_TIME` | opcional, `06:30` (padrão): hora diária da cópia dos arquivos, em UTC (03:30 em Brasília), no formato `HH:MM`. |
| `BACKUP_FILES_KEEP_DAYS` | opcional, `30` (padrão): por quantos dias um arquivo apagado ou substituído continua no backup. Tem de ser **pelo menos** `BACKUP_KEEP_DAYS` (para restaurar um backup do banco antigo é preciso os arquivos daquela época) e **maior** que o bloqueio do R2 (28 dias); se mudar, mude também as regras de ciclo de vida de 35 dias. |
| `BACKUP_FILES_MAX_DELETE_PERCENT` | opcional, `10` (padrão): se a cópia perderia mais que essa porcentagem dos arquivos de uma vez, a execução falha sem mexer em nada. |
| `BACKUP_FILES_HEARTBEAT_URL` | opcional: URL de um monitor externo chamada a cada cópia dos arquivos (`/fail` no fim quando falha). |
| `BACKUP_FILES_S3_PREFIX` | opcional, `files` (padrão): a "pasta" da cópia dos arquivos no bucket. |
| `BACKUP_FILES_SOURCE_ENDPOINT` | opcional, `http://rustfs:9000` (padrão, o RustFS pela rede interna). Com um bucket S3 externo, o mesmo valor de `S3_ENDPOINT`. O bucket e a chave lidos são os da API (`S3_BUCKET`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY`). |
| `BACKUP_STATUS_ACCESS_KEY_ID`, `BACKUP_STATUS_SECRET_ACCESS_KEY` | opcionais (as duas ou nenhuma): um **segundo** token do R2, só **Object Read**, no mesmo bucket de backups. É o único token que o `api` recebe, para mostrar o estado dos backups no painel administrativo; o `api` também recebe `BACKUP_S3_ENDPOINT`, `BACKUP_S3_BUCKET` e os dois prefixos, nunca o token de escrita nem as senhas de criptografia. |
| `FEATURE_CAMERAS` | opcional, `false` (padrão): as câmeras ao vivo (#85) ficam desligadas no `api` e no `mcp`. Só mude para `true` depois que o usuário aprovar a funcionalidade; com `false`, nenhuma `MEDIA_*` é lida. |
| `MEDIA_INTERNAL_BIND_ADDRESS`, `MEDIA_AUTH_SECRET`, `MEDIA_REMUX_SECRET`, `MEDIA_VIEWER_TOKEN_SECRET`, `MEDIA_PUBLIC_URL`, `MEDIA_RTMP_URL`, `MEDIA_API_URL` | opcionais, vazias por padrão; só lidas com `FEATURE_CAMERAS=true`, e então as sete juntas ou nenhuma. Formatos em `backend/app/CLAUDE.md` ("Environment variables"); os três segredos com `openssl rand -hex 32`, todos diferentes. |
| `MEDIA_PROXY_URL` | opcional, vazia por padrão; com as câmeras ligadas, obrigatória: o proxy do Tailscale (`http://tailscale:1055`). |
| `MEDIA_ALERT_URL`, `MEDIA_AUTH_ALERT_PER_MINUTE` | opcionais: monitor externo (`https://`) avisado quando a rota interna passa de `MEDIA_AUTH_ALERT_PER_MINUTE` chamadas por minuto (`600` por padrão). |
| `MEDIA_H265_ENABLED` | opcional, `false` (padrão): aceitar H.265 além de H.264. |
| `MEDIA_INTERNAL_READER_ENABLED`, `MEDIA_INTERNAL_READER_TOKEN`, `MEDIA_INTERNAL_NETWORKS` | opcionais, desligadas por padrão: o leitor interno de vídeo; ligado (`true`), o token (`openssl rand -hex 32`) e as redes (endereços únicos, separados por vírgula) são obrigatórios. |

Para gerar um valor: `openssl rand -base64 48` em qualquer terminal (inclusive o console do EasyPanel). Para a `MCP_INTROSPECTION_SECRET`, a mínima é 32 caracteres. Se faltar uma variável obrigatória, o compose (ou a API) para dizendo qual.

### CSRT do Paraná

O CSRT é um código secreto que a Receita do Paraná dá ao fornecedor do sistema, não às empresas que emitem. Ele é pedido no portal Receita/PR (serviço UPD), que aceita até 5 códigos válidos ao mesmo tempo. Cada código tem um número de identificação (id).

**Preencher** (aba Environment, uma variável por linha, `NOME=valor`, sem aspas e sem espaço antes ou depois do `=`):

| Variável | O que digitar |
|---|---|
| `NFE_SUPPLIER_CNPJ` | o CNPJ do fornecedor, o mesmo do cadastro na Receita/PR |
| `NFE_SUPPLIER_CONTACT` | o nome da pessoa de contato, de 2 a 60 caracteres |
| `NFE_SUPPLIER_EMAIL` | o e-mail do contato, até 60 caracteres |
| `NFE_SUPPLIER_PHONE` | DDD e número, só números, sem parênteses, espaço ou traço |
| `NFE_CSRT_PR_HOMOLOGATION_ID`, `NFE_CSRT_PR_PRODUCTION_ID` | o id do código em cada ambiente, com 2 números (o zero da frente conta) |
| `NFE_CSRT_PR_HOMOLOGATION_CODE`, `NFE_CSRT_PR_PRODUCTION_CODE` | o código de cada ambiente, exatamente como o portal mostra, de 16 a 36 caracteres |

Se o código tiver `$`, escreva só esse valor entre aspas simples: `NOME='valor'`. Sem elas, o compose trata o `$` como o começo de uma variável e o código chega cortado, às vezes sem aviso no log, e a SEFAZ recusa as notas com 978. **Isto ainda não foi testado no EasyPanel:** com um código assim, confira primeiro uma nota em homologação.

Depois do Deploy, procure `NFE_` no log da `api`. Cada linha `missing or invalid` traz o nome de uma variável que falta ou está errada, nunca o valor. A API sobe mesmo assim, e só as notas do Paraná daquele ambiente são recusadas. Com todas vazias, não há aviso.

**Trocar um código**, nesta ordem:

1. Crie o código novo no portal. **Não revogue o antigo ainda.** Se já houver 5 válidos, o portal pede para revogar um: escolha um que não esteja em uso.
2. Guarde o novo no cofre de senhas.
3. Mude o id **e** o código do mesmo ambiente, juntos, e faça um só Deploy.
4. Confira que o log não tem aviso de `NFE_` e que uma nota de uma empresa do Paraná foi autorizada.
5. Confira que nenhuma nota do Paraná está "Processando": ela já foi assinada com o código antigo.
6. Só então revogue o antigo no portal.

O código nunca vai para o Git, para chat, para print de tela ou para log. Se ele vazar, faça a troca na hora.

## Armazenamento (S3)

A API guarda fotos, vídeos de tarefas e os arquivos de exportação em um bucket S3 **privado**. O banco não guarda endereço nem URL de arquivo, só ids (a chave do objeto é `modulo/<empresa>/<arquivo>`, montada pelo código, e as exportações são `company-exports/<id>.zip`); por isso o armazenamento pode ser trocado depois (veja "Migrar para o Cloudflare R2 depois"). Em produção o `S3_ENDPOINT` **precisa ser `https://`**, senão a API não inicia, e usa endereçamento por caminho (`endpoint/bucket/chave`).

### Opção 1 (padrão): RustFS no próprio compose

O RustFS é um armazenamento compatível com S3 (imagem `rustfs/rustfs`, versão fixada no compose). O console web dele fica **desligado** (`RUSTFS_CONSOLE_ENABLE=false`) e só a porta S3 (9000) é exposta, por `s3.<domínio>` em HTTPS.

1. Defina `COMPOSE_PROFILES=rustfs`, `RUSTFS_ACCESS_KEY`, `RUSTFS_SECRET_KEY`, `S3_BUCKET`, `S3_REGION=us-east-1`, `S3_ENDPOINT=https://s3.<domínio>` e `S3_ACCESS_KEY_ID`/`S3_SECRET_ACCESS_KEY` iguais às do RustFS.
2. Crie o domínio `s3.<domínio>` → serviço `rustfs`, porta 9000, HTTPS.
3. No deploy, o `rustfs-setup` (rclone) cria o bucket e termina (`Exited (0)` é normal; rodar de novo não faz mal).
4. Teste: depois do primeiro upload de foto numa tarefa, o arquivo aparece no bucket. Se o RustFS não subir com "permission denied" no `/data`, o volume `rustfsdata` precisa pertencer ao usuário `10001`: `docker run --rm -v <volume>:/data busybox chown -R 10001:10001 /data`.
5. A API usa a chave de administrador. Quando quiser mais cuidado, crie no RustFS uma chave restrita ao bucket e troque só `S3_ACCESS_KEY_ID`/`S3_SECRET_ACCESS_KEY` (o console precisa ser ligado temporariamente para isso).

O RustFS é um projeto novo (versão 1.0); o plano é migrar para o Cloudflare R2 depois. **Faça backup do volume** (seção Backups).

### Opção 2: S3 externo

Crie um bucket **privado** e uma chave que só acesse esse bucket, e preencha as cinco variáveis `S3_*`:

| Provedor | `S3_ENDPOINT` | `S3_REGION` | Chave |
|---|---|---|---|
| Cloudflare R2 | `https://<id-da-conta>.r2.cloudflarestorage.com` | `auto` | R2 → Manage API Tokens → token de leitura e escrita limitado ao bucket (Access Key ID e Secret) |
| Backblaze B2 | o endpoint S3 do bucket, ex.: `https://s3.us-west-004.backblazeb2.com` | a região do endpoint, ex.: `us-west-004` | Application Key restrita ao bucket (keyID = `S3_ACCESS_KEY_ID`, applicationKey = `S3_SECRET_ACCESS_KEY`) |
| AWS S3 | `https://s3.<região>.amazonaws.com` | ex.: `sa-east-1` | usuário IAM com permissão só nesse bucket (`s3:GetObject`, `PutObject`, `DeleteObject`, `ListBucket`, `AbortMultipartUpload`, `ListBucketMultipartUploads`) |

Confira os valores na tela do próprio provedor: endpoints e nomes mudam. Nesse caso deixe `COMPOSE_PROFILES` vazio e não crie o domínio `s3`. `S3_SERVER_SIDE_ENCRYPTION=true` só se o provedor suportar SSE-S3 (AES256), como a AWS.

**Regra de ciclo de vida.** Onde o provedor suportar, crie uma regra que **cancela uploads multipart incompletos após 1 dia** (AWS S3: `AbortIncompleteMultipartUpload` com `DaysAfterInitiation: 1`; R2 e B2 têm a opção nas configurações do bucket). Um upload cortado deixa partes que continuam cobradas até serem canceladas. No RustFS 1.0.1, medido em 24/12/2026 num contêiner local: ele aceita a regra de 1 dia e, sem nada configurado, apagou um upload incompleto de 25 h e manteve os de 0 h e 23 h (idades simuladas). Não foi medido se a regra em si apaga, nem de quanto em quanto tempo a varredura dele roda. Veja também [mcp.md](mcp.md), "The bucket".

### Migrar para o Cloudflare R2 depois

Pode ser feito com o sistema no ar, em janela curta. Pré-requisitos: um bucket R2 privado e um token R2 de leitura e escrita; `rclone` instalado em uma máquina que alcance os dois (o próprio servidor serve).

1. Configure dois remotos S3 no rclone (`rclone config`, ou variáveis `RCLONE_CONFIG_<NOME>_*`): `rustfs` (provider `Other`, endpoint `https://s3.<domínio>`, a chave do RustFS) e `r2` (provider `Cloudflare`, endpoint `https://<id-da-conta>.r2.cloudflarestorage.com`, o token do R2).
2. Cópia inicial, com o sistema no ar: `rclone sync rustfs:<bucket> r2:<bucket-r2> --progress --transfers 8`.
3. Conferência: `rclone check rustfs:<bucket> r2:<bucket-r2> --one-way` (sem diferenças e sem erros).
4. Janela de troca: pare o `api` (EasyPanel: Stop) para ninguém gravar mais; rode `sync` e `check` de novo para pegar o que mudou; em seguida **deixe o RustFS somente leitura/sem uso** (basta não ter mais nenhum cliente apontando para ele).
5. Troque as variáveis do `api`: `S3_ENDPOINT` (endpoint do R2), `S3_REGION=auto`, `S3_BUCKET` (bucket do R2), `S3_ACCESS_KEY_ID` e `S3_SECRET_ACCESS_KEY` (token do R2), e `COMPOSE_PROFILES` vazio. Faça o deploy e inicie o `api`.
6. Teste: baixe uma foto e uma exportação antigas pelo sistema; envie uma nova foto.
7. Mantenha o RustFS e o volume por alguns dias como reserva; depois remova os serviços `rustfs` e `rustfs-setup`, o domínio `s3.<domínio>` e o volume `rustfsdata`.

Cuidado: o `sync` apaga no destino o que não existe na origem; use sempre a origem certa, e `--dry-run` na primeira vez.

## Primeiro boot

- Em **Logs** da `api`: as migrações rodam na subida e o log termina com o servidor escutando. Se parar com "ICP-Brasil", veja "Antes de começar".
- `curl https://api.<domínio>/health` → `{"data":{"status":"ok"}}`.
- `curl https://mcp.<domínio>/.well-known/oauth-protected-resource` → JSON com `resource` igual a `MCP_PUBLIC_URL`.
- Abra `https://app.<domínio>` e crie o primeiro cadastro.
- **Migração do e-mail (#46):** o usuário do banco que roda as migrações precisa de `SELECT` em `audit.change_records`, senão todos os e-mails existentes ficam "não comprovados". Neste compose o usuário é `scvc`, dono do banco, então já tem esse acesso; só importa se você trocar por um usuário restrito.

## Ajustes no proxy do EasyPanel

O compose não consegue configurar estes pontos; são do Traefik do EasyPanel:

1. **OBRIGATÓRIO: bloquear `POST /oauth/introspect` no domínio público da API.** Só o `mcp` o chama, por dentro (`http://api:8080`). Aberto na internet, qualquer pessoa gasta o limite compartilhado de tentativas com segredo errado e pode atrapalhar o assistente. **Não publique o sistema antes de bloquear e passar no teste:**
   `curl -s -o /dev/null -w "%{http_code}\n" -X POST https://api.<domínio>/oauth/introspect -d token=x` → tem de responder **403 ou 404**. Se responder 400 ou 401, a rota ainda está aberta.
   Como bloquear: se o EasyPanel não tiver regra por caminho na tela de domínios, use a configuração personalizada do Traefik dele (arquivo de configuração dinâmica) com um roteador de prioridade alta que barra o caminho. Exemplo a adaptar (nomes de entrypoint e de middlewares dependem da versão do EasyPanel, **não foi testado**):
   ```yaml
   http:
     routers:
       scvc-block-introspect:
         rule: "Host(`api.<domínio>`) && PathPrefix(`/oauth/introspect`)"
         entryPoints: ["https"]
         priority: 10000
         middlewares: ["scvc-deny"]
         service: noop@internal
         tls: {}
     middlewares:
       scvc-deny:
         ipAllowList:
           sourceRange: ["127.0.0.1/32"]
   ```
   O teste do `curl` acima é a prova; repita-o depois de cada mudança no EasyPanel.
2. **`idleConnTimeout` do Traefik abaixo de 10 s** (por exemplo 5 s) nas conexões para a API; o padrão (90 s) pode causar 502 intermitentes (`backend/app/docs/startup.md`).
3. **Upload lento** (`POST /observations/{id}/attachments`): limite de tempo do corpo da requisição e taxa mínima, para um cliente lento não segurar um slot por 10 minutos.
   - Vale também para os uploads de documentos financeiros (ADR 0016): `POST /documents`, `POST /documents/xml-preview` e `POST /documents/{id}/replace`. Eles usam o mesmo limite de 21 MB de corpo, o mesmo timeout de 10 minutos e os mesmos slots de upload dos anexos de contrato; acima do limite a API responde 503 `busy`, e se o proxy cortar a conexão antes (corpo lento) o usuário vê um 502/503 do proxy, sem corpo JSON.
   - Depois do deploy, confira: `curl -s -o /dev/null -w '%{http_code}' https://api.<domínio>/documents` deve responder **401** (404 significa que as rotas de documentos não foram montadas).
4. **Uma instância de cada serviço.** Não aumente as réplicas (os limites de taxa são em memória).

## Backups

O volume `pgdata` e o bucket de arquivos são as únicas cópias dos dados. Dois serviços do compose mandam uma cópia criptografada de cada um, todo dia, para o **mesmo** bucket privado do Cloudflare R2, em prefixos separados (`scvc/` e `files/`; o desenho completo está em "Organização do bucket de backups").

O serviço `backup` do compose faz um `pg_dump` do banco `scvc` todo dia, compacta (gzip), criptografa com a `BACKUP_ENCRYPTION_PASSPHRASE` (AES-256-CBC com PBKDF2, pelo `openssl`) e envia para um bucket privado do Cloudflare R2. Nenhuma porta do Postgres é aberta: o `backup` fica na mesma rede interna do compose. Ele roda no fuso UTC; o padrão `0 6 * * *` é 03:00 em Brasília.

O `backup` entra no banco como o papel **só de leitura** `backup`, nunca como o dono `scvc`. Quem cria esse papel (e atualiza a senha dele a cada deploy) é o serviço `backup-role`, que roda uma vez a cada subida e termina (`Exited (0)` é normal). A senha é a `BACKUP_POSTGRES_PASSWORD`. A senha do dono só aparece na hora de restaurar, digitada por você.

A limpeza dos backups antigos é feita pelo script do `backup`, não por regra do R2, e é cautelosa:

- apaga só os backups com mais de `BACKUP_KEEP_DAYS` dias (30), e nunca os `BACKUP_KEEP_MIN` (7) mais novos, mesmo que os backups parem de ser feitos;
- se o backup novo tiver menos de `BACKUP_MIN_SIZE_PERCENT` (50 %) do tamanho do anterior (banco vazio, volume perdido, banco recriado pelas migrações), a execução **falha** e não apaga nada;
- um backup antigo muito maior que o novo também não é apagado (a execução falha e diz qual ficou). Se a queda for esperada (por exemplo, uma empresa grande removida), confira e rode uma vez `docker exec scvc-backup sh /backup-db.sh once force`.

Cada execução termina com `postgres backup: ok` ou `failed` no log. Com a `BACKUP_HEARTBEAT_URL` preenchida, o `backup` avisa um monitor externo a cada execução (veja "Alerta de backup parado").

### Criar o bucket e o token no R2 (uma vez)

1. No painel da Cloudflare: **R2 Object Storage → Create bucket**. Nome, por exemplo, `scvc-backups`; localização automática; classe Standard. **Não** ligue o acesso público (nem `r2.dev`, nem domínio próprio): o bucket fica privado.
2. **Bloqueio contra apagar (Bucket lock).** No bucket: **Settings → Bucket lock rules → Add rule**, duas regras:
   - nome `scvc-db`, prefixo `scvc/`, reter por **28 dias**;
   - nome `scvc-files-deleted`, prefixo `files/deleted/`, reter por **28 dias**.

   Enquanto o objeto tem menos de 28 dias, **ninguém** consegue apagá-lo ou sobrescrevê-lo, nem com o token do servidor. Assim, quem invadir o servidor (ou o EasyPanel) não consegue destruir os backups das últimas quatro semanas. O prazo precisa ser **menor** que `BACKUP_KEEP_DAYS` e `BACKUP_FILES_KEEP_DAYS` (30), senão a limpeza normal falha. Pela linha de comando, o equivalente é `npx wrangler r2 bucket lock add scvc-backups scvc-db --prefix scvc/ --retention-days 28` (confira as opções com `npx wrangler r2 bucket lock add --help`). **Não** crie bloqueio em `files/current/` nem em `files/runs/`: a cópia diária precisa mover e trocar esses objetos. Uma regra de bloqueio só sai com um token de administrador da conta, que nunca fica no servidor.
3. **Regras de ciclo de vida.** No bucket: **Settings → Object lifecycle rules → Add rule**:
   - para o **bucket inteiro**: só **abortar uploads incompletos depois de 1 dia** (sem apagar nada); vale para os uploads grandes interrompidos de `scvc/` e `files/current/`;
   - prefixo `files/deleted/`: apagar objetos depois de **35 dias** (`BACKUP_FILES_KEEP_DAYS` + 5);
   - prefixo `files/runs/`: apagar objetos depois de **35 dias**.

   **Nunca** crie regra que apague objetos em `scvc/` ou em `files/current/`. Em `scvc/` ela apagaria até o último backup bom se os backups parassem de funcionar por um mês sem ninguém notar (quem limpa ali é o `backup`, e só depois de um backup novo bom). Em `files/current/` fica a cópia atual dos arquivos, que precisa ficar enquanto o arquivo existir no sistema. Se mudar `BACKUP_FILES_KEEP_DAYS`, mude também as duas regras de 35 dias.
4. **R2 → Manage API tokens → Create API token**: permissão **Object Read & Write**, **Apply to specific buckets only** → `scvc-backups`, sem validade (ou anote a data de renovação) e **Client IP Address Filtering → In** com o IP público do servidor (obrigatório: um token copiado não funciona de outro lugar). Copie o **Access Key ID** e o **Secret Access Key** (só aparecem uma vez) e o endpoint S3 da conta, `https://<id da conta>.r2.cloudflarestorage.com`.
   Para o painel administrativo, crie um segundo token igual, mas com permissão **Object Read only**: ele vai em `BACKUP_STATUS_ACCESS_KEY_ID`/`BACKUP_STATUS_SECRET_ACCESS_KEY` e só lista o bucket.
5. Gere as duas senhas de criptografia, uma para o banco e outra para os arquivos (`openssl rand -base64 48` cada), e a senha do papel `backup` (`openssl rand -hex 24`), e **guarde-as no cofre de senhas primeiro**. Sem as de criptografia nenhum backup pode ser lido, e elas não ficam em nenhum outro lugar além do Environment do EasyPanel.
6. Na aba **Environment** do serviço Compose: `BACKUP_S3_ENDPOINT`, `BACKUP_S3_BUCKET`, `BACKUP_S3_ACCESS_KEY_ID`, `BACKUP_S3_SECRET_ACCESS_KEY`, `BACKUP_ENCRYPTION_PASSPHRASE`, `BACKUP_FILES_ENCRYPTION_PASSPHRASE` e `BACKUP_POSTGRES_PASSWORD` (obrigatórias: sem elas o compose inteiro não sobe, não só os backups). Opcionais: `BACKUP_SCHEDULE`, `BACKUP_KEEP_DAYS`, `BACKUP_KEEP_MIN`, `BACKUP_MIN_SIZE_PERCENT`, `BACKUP_HEARTBEAT_URL`, `BACKUP_S3_PREFIX` e as `BACKUP_FILES_*`. **Deploy.**

### Alerta de backup parado

Um backup que para de funcionar em silêncio só é descoberto no dia em que se precisa dele. Até o painel administrativo mostrar o estado dos backups, use um monitor externo do tipo "dead man's switch" (por exemplo healthchecks.io, plano gratuito, ou o Uptime Kuma em modo Push):

1. Crie duas verificações: `scvc-backup-db` com período de 1 dia e tolerância de 2 horas, e `scvc-backup-files` igual. Ligue o aviso por e-mail (ou WhatsApp/Telegram, se o serviço oferecer).
2. Copie a URL de ping de cada uma para `BACKUP_HEARTBEAT_URL` e `BACKUP_FILES_HEARTBEAT_URL` e faça o deploy.

Cada execução boa chama a URL; uma execução que falha chama a URL com `/fail` no fim (o formato do healthchecks.io), e o monitor avisa na hora. Se nenhuma chamada chegar no período (contêiner parado, token vencido, servidor fora do ar), o monitor também avisa. A URL não leva nenhum dado do sistema; trate-a como uma senha fraca (quem a tem consegue mandar um "ok" falso).

### Postgres: primeiro backup manual

O contêiner se chama `scvc-backup` (confira com `docker ps --format '{{.Names}}'`; o EasyPanel pode ter acrescentado um prefixo). No servidor:

```
docker exec scvc-backup sh /backup-db.sh once
```

O log termina em `postgres backup: ok`, e o arquivo aparece no bucket como `scvc/scvc_AAAA-MM-DDTHH:MM:SSZ.sql.gz.enc`. Os backups agendados aparecem nos logs do serviço `backup` no EasyPanel. Use sempre o `/backup-db.sh` (nunca o `backup.sh` da imagem, que não tem as proteções acima); se um backup já estiver rodando, o comando para dizendo isso. Mesmo assim, evite rodar o manual perto das 06:00 e 06:30 UTC. Para listar o que há no bucket:

```
docker exec scvc-backup sh /backup-db.sh list
```

O backup do banco que protege cada atualização **é automático**: o serviço `backup-gate` roda a cada Deploy e a `api` só inicia depois dele (próxima seção). O comando manual `predeploy` continua existindo, mas só é necessário antes de voltar para um commit que ainda não tem o `backup-gate` (veja "Voltar para uma versão anterior").

### Backup automático no Deploy (o `backup-gate`)

O `backup-gate` é um serviço que roda uma vez a cada Deploy e termina (`Exited (0)` é normal). Ele usa a mesma imagem (mesmo digest), o mesmo `/backup-db.sh` (no modo `gate`), o mesmo papel só de leitura `backup` e a mesma chave de escrita do R2 do serviço `backup`. A `api` **não recebe** nenhuma dessas credenciais. O `backup-gate` espera o `postgres` saudável e o `backup-role` concluído; a `api` só inicia se o `backup-gate` terminar com sucesso (`depends_on: service_completed_successfully`). O `mcp` e a `web` esperam a `api` saudável e, por isso, também ficam atrás do backup.

**O que acontece num Deploy normal (a `api` mudou):**

1. O Compose recria a `api`: a antiga é parada.
2. O `backup-gate` faz o `pg_dump`, criptografa, envia ao R2, lista e confere o tamanho contra o último dump bom.
3. Só com `backup gate: ok` a `api` nova inicia, roda as migrações e fica saudável; depois sobem `mcp` e `web`.

Não há passo manual. Como a `api` antiga já está parada durante o backup, ninguém grava entre o dump e a migração: o dump é exatamente o estado antes da migração.

**Tempo fora do ar:** o que já havia (parar, iniciar a `api`, migrações, ficar saudável) **mais** a duração do backup (`took Ns` no log; medido em 2026-11-10: cerca de 8 s para um dump de 4 MB). Isso foi aceito. O backup tem um limite de tempo, para uma falha do R2 não prender o Deploy: `BACKUP_GATE_TIMEOUT` (padrão 300 s; o mínimo é 60 s, valores menores sobem para 60). Regra: mantenha o limite em **pelo menos 5 vezes** o último `took`. Com mais da metade do limite gasta, o log avisa (`WARNING: the backup took Ns, over half of BACKUP_GATE_TIMEOUT`) e o Deploy segue.

**Se uma sessão aberta no banco segurar uma tabela** (um `psql` esquecido, um `pg_dump` manual), a migração não consegue a trava. A `api` fica de pé, sem atender, e tenta de novo por até 150 s; o log dela mostra `a session holds a table the migrations need: trying again`. Medido em 2026-12-26 nas máquinas do GitHub, com o compose de produção e uma tela de teste no lugar da `web`:

| A sessão segurou a tabela, depois do backup, por | O que aconteceu |
|---|---|
| 3, 15, 40 ou 100 s | `api`, `mcp` e `web` subiram sozinhos, de 1 a 6 s depois de a sessão fechar. |
| 400 s | O Deploy falhou depois de 5 min 30 s. Fechada a sessão, a `api` voltou sozinha, mas `mcp` e `web` ficaram desligados até o mesmo Deploy ser feito de novo. |

- **Antes do Deploy:** feche toda sessão aberta no banco.
- **Hora do Deploy:** escolha uma hora calma. Não publique entre 23:30 e 00:30, nem entre 06:30 e 07:30 (Brasília).
- **Se o site não voltar:** feche a sessão e faça o **mesmo Deploy** de novo. Não volte a versão: parte das migrações pode já ter sido aplicada. Cada migração entra inteira ou não entra, com uma exceção: os índices criados sem transação (`CREATE INDEX CONCURRENTLY`). Se a criação for interrompida no meio, sobra um índice inválido, e a tentativa seguinte o pula porque o nome já existe. Duas migrações não conferem isso sozinhas: finance `20261216130100` e weighing `20261031120000`. As do inventory conferem: a `api` não inicia e o log diz o que fazer.
- **Depois de um Deploy interrompido, confira os índices.** A consulta só lê, e pode ser feita com o usuário `leitura` (veja "Console do banco"):

  ```
  SELECT i.indexrelid::regclass AS indice, i.indrelid::regclass AS tabela
  FROM pg_index i WHERE NOT i.indisvalid;
  ```

  Nenhuma linha: está tudo certo. Se aparecer um índice, nenhum dado se perdeu: o banco só não o usa nas buscas, que podem ficar mais lentas. Repita a consulta alguns minutos depois, porque um índice ainda em criação também aparece. Se continuar na lista, mande o nome ao Maestro. O conserto refaz o índice sem parar o sistema, como administrador (`scvc`) e fora de um Deploy: `REINDEX INDEX CONCURRENTLY <indice>;`. Depois, a consulta tem de voltar vazia.
- **Uma `api` com defeito continua sendo avisada:** a que sai logo ao iniciar fez o Deploy falhar em cerca de 20 s; a que trava sem responder, em 4 min 20 s.
- **Quem está usando o sistema:** o site, a `api` e o `mcp` ficam fora do ar juntos, desde que os contêineres antigos param, no começo do Deploy, até a `api` nova ficar saudável. Nesse tempo as páginas não abrem e nada é gravado; a espera pela trava soma a esse tempo.

**Depois do Deploy: espere 3 minutos**

- De 1 a 2 minutos depois de subir pode haver uns 5 segundos de demora ou um erro; depois passa sozinho. Espere 3 minutos antes de testar as telas ou decidir voltar. Vale também depois de uma volta.
- Não reinicie a `api` só por isso: cada subida repete o mesmo minuto.
- Passados os 3 minutos, procure no log da `api` a linha `job finished` com cada nome da tabela. `job stopped` não prova nada: aparece também quando a tarefa falhou.
- As tarefas tentam de novo sozinhas: `job failed` ou `job could not get a connection`, seguido de `job will be tried again`, só pede para esperar o `job finished` com o mesmo nome. Avise o Maestro, com o nome da tarefa (`job`), se `job failed` vier sem essa segunda linha ou se aparecer uma destas:
  - `job gave up trying again`: a tarefa falhou 7 vezes seguidas pelo mesmo motivo. A diária volta no próximo horário; a que roda uma vez na subida, só na próxima subida.
  - `job failed` com `limit_secs`: a tarefa passou de 2 minutos e foi interrompida, e o que ela não terminou foi desfeito. Uma vez só não é problema; repetida, é.
  - `job is taking too long; it goes on`: uma tarefa demorada (nota, arquivo ou exportação) passou do tempo esperado e continua. Ninguém reinicia a API por isso: a reinicialização pode cortar um envio no meio.

| Tarefa | Quem a cobre se falhar | O que fazer |
|---|---|---|
| `salary_launch_startup` | `salary_launch`, todo dia às 00:05; lança todos os meses que faltam | Nada à mão. |
| `employee_terminations_startup` | `employee_terminations`, todo dia às 00:05; pega todo desligamento vencido e não publicado | Só se o sistema estava fora às 00:05: confira à mão o acesso de quem foi desligado naquele dia. |
| `scale_auto_reversal_summaries_startup` | `scale_auto_reversal_summaries`, todo dia às 07:00, só para o dia anterior | Nada à mão: o resumo das 07:00 seguintes também manda o do dia que se perdeu. |
| `fiscal_note_snapshots` | Nenhuma diária; roda na próxima subida | Nada à mão, só anote. |

**Onde ler o log:** nos logs do serviço Compose no EasyPanel, no contêiner `backup-gate`; ou, no servidor, `docker ps -a --format '{{.Names}}' | grep backup-gate` e `docker logs <nome>`. (Ainda não foi visto no EasyPanel: veja a lista no fim desta seção.)

**O que a última linha do log diz e o que fazer**

| Última linha | Significa | O que fazer |
|---|---|---|
| `backup gate: ok, dump <nome> stored (N bytes, took Ns): the api can start` | O dump deste Deploy foi enviado ao R2, listado e passou na proteção de tamanho. | Nada: a `api` sobe. Anote o `took Ns` e o tamanho no registro de entrega. |
| `backup gate: WARNING: dump stored (...), retention cleanup failed: <motivo>` | O dump está guardado; só a limpeza dos backups **antigos** falhou. A `api` sobe. | Olhe a limpeza antes da próxima execução das 06:00 UTC (o agendado continua falhando e avisando). |
| `backup gate: WARNING: the backup took Ns, over half of BACKUP_GATE_TIMEOUT` | Passou, mas perto do limite. | Suba o `BACKUP_GATE_TIMEOUT` antes que o banco cresça mais. |
| `backup gate: FAILED: no dump of this deploy was stored; the api will NOT start` | Nenhum dump novo foi guardado (banco, R2, chaves ou senha de criptografia; o log acima diz qual). | Corrija a causa e clique em **Deploy** de novo. Em emergência, veja "Emergência" abaixo. |
| `backup gate: FAILED: ... another backup is running ...` | Não deve acontecer: o `backup-gate` apaga, ao iniciar, a trava que uma execução anterior interrompida deixou no contêiner dele, e o agendado tem contêiner próprio. | Clique em **Deploy** de novo. Se aparecer em Deploys seguidos, remova o contêiner do gate (`docker rm <nome do backup-gate>`) e clique em Deploy. |
| `backup gate: FAILED: a dump was uploaded but could not be validated ...` | Um dump subiu, mas a listagem falhou ou a proteção de tamanho o barrou (`is under 50% of the previous good one`): o banco encolheu. | **Confira o banco primeiro:** `docker exec scvc-backup sh /backup-db.sh counts scvc`. Se a queda é esperada, use `BACKUP_PREDEPLOY_FORCE` (abaixo). Se não, **não force**: veja "Banco vazio". |
| `backup gate: TIMEOUT after Ns (limit BACKUP_GATE_TIMEOUT=...)` | O backup passou do limite e foi interrompido; nenhum dump dele vale. | Clique em **Deploy** de novo (R2 lento); se o banco cresceu, suba o `BACKUP_GATE_TIMEOUT`. |
| `backup gate: SKIPPED by escape (...)` ou `FORCED by escape (...)` | Você usou um escape (abaixo). | Apague a variável logo depois do Deploy. |
| `... escape ignored: value must be today's UTC date` | O valor não é a data de hoje em UTC (`AAAA-MM-DD`); o backup rodou normalmente. | Corrija a data, ou apague a variável. |

Toda falha do `backup-gate` e todo escape mandam **ping `/fail`** para a `BACKUP_HEARTBEAT_URL` (se preenchida), então uma queda causada pelo backup também aparece no monitor, mesmo sem ninguém olhando o EasyPanel. Um backup bom do Deploy não manda ping (um ping extra esconderia um agendamento parado). Como o monitor do dia só volta ao verde no próximo backup agendado, ele pode ficar vermelho por algumas horas depois de um Deploy bem-sucedido que seguiu uma falha.

**Comportamentos novos que você precisa conhecer**

- **O R2 passa a ser obrigatório antes do primeiro Deploy.** Bucket, token, senhas de criptografia e `BACKUP_*` (veja "Criar o bucket e o token no R2") têm de existir antes: sem eles o compose nem sobe, e com eles errados o `backup-gate` falha e a `api` não inicia. Antes, o backup podia ser configurado depois.
- **Falha do backup é queda.** Se o `backup-gate` falha num Deploy em que a `api` foi recriada, a `api` antiga já foi parada e a nova não inicia: o sistema fica fora do ar até um Deploy que passe (ou um escape). O banco não é tocado e nenhuma migração roda. **Depois de uma falha, a `api` só volta por um Deploy** (causa corrigida, ou um escape): a `api` nova fica no estado `Created` com migrações pendentes, e **Restart, Start (do EasyPanel ou do serviço) ou `docker start` nela sobem a `api` e rodam as migrações SEM backup**. Nunca faça isso.
- **Deploy só da `web` também depende do R2.** O `backup-gate` roda em **todo** Deploy. Se ele falhar num Deploy que só mudou a `web`, a `api` continua atendendo (não foi tocada), mas a `web` nova (a antiga já foi parada) não sobe: a tela fica fora do ar até o Deploy seguinte.
- **Banco vazio bloqueia a `api`.** Se o volume foi perdido ou o banco foi recriado vazio numa instalação que já tem backups, o dump vazio fica abaixo de 50 % do último bom e é barrado: a `api` **não sobe** e **não migra** um banco vazio (antes ela subia e criava tabelas vazias sem alarme). **Não use `BACKUP_PREDEPLOY_FORCE` nesse caso.** O caminho é a recuperação de desastre: restaure o último dump bom com o `scvc-backup` (ele não depende do `backup-gate`; veja "Desastre" em "Postgres: restaurar num banco de teste") e só então faça o Deploy. Um servidor cujo banco `scvc` está **vazio** (volume perdido) segue os mesmos passos desse "Desastre"; o "nunca no servidor em uso" vale para um banco que ainda tem dados.
- **Falha do `backup-role` também bloqueia a `api`.** O `backup-gate` depende do `backup-role`; se o papel não pôde ser criado ou a senha não foi aplicada, o `backup-gate` nem inicia e a `api` não sobe. Corrija pelo log do `backup-role` e faça o Deploy.
- **O botão Restart do EasyPanel não roda o `backup-gate`.** Reiniciar não traz imagem nova nem migração, e (provavelmente) o `docker compose restart` não aplica as condições de `depends_on`. Também não roda se o Docker reinicia os contêineres sozinho (queda ou reboot do servidor). Só o **Deploy** roda o backup.
- **Convive com o backup agendado.** O `backup-gate` tem contêiner e `/tmp` próprios: não divide a trava com o `scvc-backup`, então não espera nem recusa se o agendado (06:00 UTC) estiver rodando, e os dois podem rodar ao mesmo tempo sem apagar o dump um do outro. Só um nome de arquivo igual (mesmo segundo) seria recusado pelo bloqueio do bucket e falharia o gate: nesse caso, clique em Deploy de novo. Se puder, evite o Deploy entre 05:55 e 06:10 UTC.
- **A restauração `replace` (servidor novo) derruba as sessões no `scvc`**; um Deploy durante ela falha o `pg_dump`. Termine a restauração antes.

**Emergência: Deploy com o backup falhando**

Um clique em Deploy não leva argumentos, então os dois escapes ficam na aba **Environment** do serviço Compose, **só valem com a data de hoje em UTC** (`AAAA-MM-DD`; depois das 21:00 de Brasília já é o dia seguinte) e só têm efeito no `backup-gate`. Mudar essas variáveis recria o `backup-gate`; o Compose também pode recriar a `api`, que depende dele (não verificado, veja a lista no fim da seção). Em ambos os casos o Deploy roda o backup antes da `api`. Qualquer outro valor (`true`, `yes`, outra data) é **ignorado** e o backup roda normalmente. Se as duas estiverem preenchidas, o `SKIP` vale.

- `BACKUP_PREDEPLOY_SKIP=<data de hoje UTC>`: **sem backup**. Imprime `SKIPPED by escape ... NO fresh backup`, avisa o monitor e deixa a `api` subir. É por sua conta e risco: uso típico, o R2 fora do ar e uma correção urgente a publicar.
- `BACKUP_PREDEPLOY_FORCE=<data de hoje UTC>`: desliga a proteção de tamanho só nesse Deploy. O dump e o envio **continuam obrigatórios** (não é um "pular"). Use só depois de conferir o banco e confirmar que o encolhimento é esperado (por exemplo, uma empresa grande removida). **Nunca num banco vazio ou recriado.**
- **Apague a variável logo depois do Deploy.** O valor expira às 00:00 UTC, mas um `SKIP` esquecido ainda vale para os outros Deploys do mesmo dia. Não há chave liga/desliga e nenhum escape vai no `deploy/env.example`.

**Voltar para uma versão anterior (rollback)**

Voltar o código **não desfaz as mudanças do banco** (as migrações). Se a versão nova mudou o banco, a `api` antiga pode se recusar a iniciar, e o sistema fica fora do ar. Por isso, **antes** de voltar, compare as migrações dos dois commits.

**A `api` e a `web` sobem e voltam juntas, no mesmo commit:** uma `web` nova com uma `api` antiga pode ter gravações recusadas.

**Volte sempre junto com o Maestro, nunca só com um clique.** O workflow Deploy e o EasyPanel sobem a **ponta da branch de produção** (`build/first-round`): um clique em Deploy traz a versão nova de volta, não a antiga. Para subir um commit antigo, a branch de produção precisa mudar antes, e só o Maestro faz isso, depois da ordem do responsável pelo sistema. **Nenhum jeito de subir um commit antigo pelo EasyPanel foi testado ainda.** Depois do Deploy, e antes de liberar o sistema para as pessoas, o Maestro confere no EasyPanel que o SHA que subiu é o do commit antigo.

**Depois que a primeira inutilização de números de nota for gravada, não volte só o código:** uma `api` que não conhece a situação "Inutilizada" responde erro 500 nas listas com essas notas. Corrija para a frente. Se for mesmo preciso voltar, só até a versão que já lê "Inutilizada", nunca antes dela, e com um commit próprio da volta: o código daquela versão mais os arquivos das migrações já aplicadas, ensaiado antes. As condições estão em `backend/crates/fiscal/docs/issuing.md`, em "Releases and the way back". A outra saída é trocar também o banco, com as perdas descritas no item 3.

**1. Compare.** No terminal, dentro da pasta do repositório (ou peça ao Maestro), com o commit para o qual você quer voltar e o commit no ar:

```
git fetch origin
git diff --name-only <commit antigo> <commit no ar> -- '*/migrations/*.up.sql'
```

O **commit no ar** é o último que funcionou, o da variável `PRODUCTION_REF`, e **nunca** o da tentativa de voltar. Se a versão nova falhou no próprio Deploy, a `PRODUCTION_REF` ainda aponta para o commit antigo: use então o SHA da versão nova, no resumo da execução Deploy, porque ela pode ter mudado o banco antes de falhar.

Se a lista sair vazia, mas o log da `api` mostrar `was previously applied but is missing`, você comparou o commit errado: refaça com o da versão nova.

**2. Não apareceu nenhum arquivo:** confira também o registro de entrega da versão nova (`docs/delivery/log/`). Se ele diz **"só para a frente"**, não volte: trate como o item 3. Se diz que pode voltar, volte com o Maestro, pelo Deploy do commit antigo. Se não diz nada (os registros antigos não têm essa linha), pergunte ao Maestro antes.

- Para um commit que **tem** o `backup-gate`: ele faz o backup do banco atual (já migrado) antes da `api` antiga subir, o que guarda os dados escritos pela versão nova. Normal.
- Para um commit **sem** o `backup-gate`: não há backup automático (e, se o EasyPanel usar `--remove-orphans`, o contêiner do gate é removido). Antes do Deploy, rode no servidor `docker exec scvc-backup sh /backup-db.sh predeploy` e só continue com `pre-deploy backup: ok`.

**3. Apareceu um arquivo ou mais: não volte só o código.** A `api` antiga não inicia e fica reiniciando sem parar, com esta linha no log (o número muda):

```
stopped error=migration 20261224120000 was previously applied but is missing in the resolved migrations
```

Restart não resolve. O `backup-gate` também não avisa: ele termina com `ok`, porque o backup funcionou. Há dois caminhos:

- **Corrigir para a frente (prefira este).** Faça o Deploy de um commit novo com a correção. Se a `api` já caiu porque você voltou só o código, o Deploy da versão nova outra vez põe o sistema no ar. **Nada se perde.**
- **Trocar o banco pelo de antes, junto com o commit antigo. PERDE tudo o que foi gravado depois do dump**, que passa a existir só no banco guardado. Só use se não der para corrigir para a frente. O passo a passo está logo abaixo. Além da perda:
  - **Notas fiscais:** as autorizadas depois do dump continuam valendo na SEFAZ, mas somem do sistema, e os números delas seriam usados de novo.
  - **Outros números:** os de documentos emitidos, romaneios manuais, tarefas e pedidos de compra dados depois do dump são usados de novo, e o sistema volta a sugerir os mesmos números de contrato. Antes de voltar, anote os já entregues; depois, confira o próximo número antes de emitir.
  - **Acessos:** membros removidos depois do dump voltam a ter acesso, e senhas trocadas voltam a ser as antigas.
  - **Mensagens:** as que estavam pendentes na hora do dump podem ser enviadas outra vez.

Exceção: quando todas as migrações que aparecem são de um módulo novo, cuja pasta não existe no commit antigo, a `api` antiga inicia. Na dúvida, trate como o item 3 e pergunte ao Maestro.

**Emergência: trocar o banco pelo de antes, junto com o commit antigo**

O banco de antes é restaurado ao lado, com outro nome, e só então os nomes são trocados. O banco que falhou fica guardado inteiro. É o único jeito de voltar no servidor em uso; o `restore ... replace` serve só para um servidor vazio ou perdido ("Desastre").

Regras:

- Quem decide é o responsável pelo sistema, com o Maestro acompanhando. Antes de parar qualquer serviço, o Maestro diz o que foi gravado desde o dump (passo 3). **Se houver dinheiro pago, carga que saiu ou nota autorizada, a regra é corrigir para a frente.**
- Rode `bash` antes de tudo, em toda janela nova: o `read -rs` do passo 7 falha no `sh` puro. Se depois de colar um comando aparecer só um `>`, aperte Ctrl+C e cole de novo, inteiro.
- **Nunca entre 05:55 e 06:45 UTC** (02:55 e 03:45 em Brasília), quando rodam o backup e a cópia dos arquivos. Comece com folga para terminar antes.
- O servidor pode ter outros sistemas. Todo comando que lista ou para contêineres filtra pelo projeto deste sistema; nunca procure só por `api` ou `web`.
- Se a resposta de um passo não for a esperada, pare e fale com o Maestro. Até o passo 9, o banco `scvc` não mudou. Para desistir no meio, veja "Se for preciso desistir", depois do passo 12.

**1. Confira o projeto e o espaço em disco.** O nome do projeto entra no lugar de `<projeto>` nos passos seguintes. Copie exatamente a resposta: o nome de outro sistema pararia o outro sistema.

```
docker inspect -f '{{index .Config.Labels "com.docker.compose.project"}}' scvc-postgres
```

Depois, o tamanho do banco e o espaço livre:

```
docker exec scvc-postgres psql -X -At -U scvc -d postgres -c "SELECT pg_size_pretty(pg_database_size('scvc'))"
docker exec scvc-postgres df -h /var/lib/postgresql/data
```

O espaço livre (`Avail`) precisa ser pelo menos o tamanho do banco mais 1,5 GB. Com menos, não comece.

**2. Ache o dump certo.** A lista mistura os dumps dos Deploys com os diários e os manuais, então escolha pela hora da migração. As consultas deste passo e do 3 só leem e são feitas no "Console do banco (psql, somente leitura)".

- Para **cada** arquivo que apareceu na comparação, rode a consulta abaixo. O `<módulo>` é a pasta logo depois de `backend/crates/` (para `backend/app/migrations/`, use `outbox`), e o `<número>` é o do começo do nome do arquivo:

  ```
  SELECT installed_on AT TIME ZONE 'UTC' FROM <módulo>._sqlx_migrations WHERE version = <número>;
  ```

- Sem linha no resultado, ou com o erro `does not exist`, essa migração não chegou a rodar: ignore-a. Se nenhuma rodou, pare e fale com o Maestro.
- Fique com a hora **mais antiga** de todas.
- Rode `docker exec scvc-backup sh /backup-db.sh list`. O dump certo é o **último da lista antes dessa hora**. A hora de cada dump está no nome dele, também em UTC. Qualquer dump depois dela já tem o banco mudado, e com ele a `api` antiga não inicia.

Exemplo: se a migração mais antiga rodou às `19:52:29` e a lista tem dumps das `19:52:23`, `19:52:26` e `19:52:49`, o certo é o das `19:52:26`.

**3. Veja o que se perderia e confira as notas fiscais,** com o sistema ainda no ar. Primeiro, o que foi feito desde o dump, com a data e a hora do nome dele, e as linhas de cada tabela agora:

```
docker exec scvc-postgres psql -X -U scvc -d scvc -c "SELECT action, count(*) FROM audit.change_records WHERE occurred_at >= '<AAAA-MM-DD HH:MM:SS>+00' GROUP BY 1 ORDER BY 1"
docker exec scvc-backup sh /backup-db.sh counts scvc
```

`(0 rows)` na primeira não prova que nada foi gravado: confirme com as pessoas. As contagens só têm com o que ser comparadas depois da restauração (passo 7).

Depois, as notas emitidas desde o dump, com a mesma data e hora nos três lugares:

```
SELECT i.company_id, i.series, i.number, s.status, s.environment
FROM fiscal.invoices i
JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
WHERE i.created_at >= '<AAAA-MM-DD HH:MM:SS>+00'
   OR s.processing_since >= '<AAAA-MM-DD HH:MM:SS>+00'
   OR EXISTS (
     SELECT 1 FROM fiscal.sefaz_answers a
     WHERE a.invoice_id = i.id AND a.answered_at >= '<AAAA-MM-DD HH:MM:SS>+00'
   )
ORDER BY i.company_id, i.series, i.number;
```

**Se aparecer alguma nota, não continue sem o Maestro.** Guarde a lista: depois da troca, essas notas só existem no banco que falhou, e os números delas seriam usados de novo. Se a volta seguir mesmo assim, ninguém emite nota até o Maestro acertar a numeração.

Mande as três respostas ao Maestro, em particular, e só passe ao passo 4 com a decisão tomada.

**4. Pare `api`, `mcp` e `web`,** nesta ordem, para ninguém gravar mais nada:

```
docker stop -t 45 $(docker ps -q --filter label=com.docker.compose.project=<projeto> --filter label=com.docker.compose.service=api --filter label=com.docker.compose.oneoff=False)
docker stop -t 45 $(docker ps -q --filter label=com.docker.compose.project=<projeto> --filter label=com.docker.compose.service=mcp --filter label=com.docker.compose.oneoff=False)
docker stop -t 45 $(docker ps -q --filter label=com.docker.compose.project=<projeto> --filter label=com.docker.compose.service=web --filter label=com.docker.compose.oneoff=False)
```

Confira o que continua de pé:

```
docker ps --filter label=com.docker.compose.project=<projeto> --format '{{.Label "com.docker.compose.service"}} {{.Names}}' | sort
```

Têm de aparecer `backup`, `backup-files` e `postgres` (e `rustfs` ou `tailscale`, se estiverem em uso), e **não** podem aparecer `api`, `mcp` nem `web`. Uma lista vazia quer dizer nome de projeto errado, não que tudo parou. Se um `docker stop` responder `requires at least 1 argument`, aquela linha não parou nada: o nome do projeto está errado ou o serviço já estava parado.

**5. Confira as notas de novo.** Repita a consulta do passo 3: alguma pode ter saído nesse meio-tempo. Vale a mesma regra. Depois, feche o console do banco.

**6. Guarde o banco como está agora:**

```
docker exec scvc-backup sh /backup-db.sh predeploy
```

Só continue com `pre-deploy backup: ok`. A mensagem diz que já pode clicar em Deploy: **não clique**. Anote o nome do dump; ele não é o que será restaurado.

**7. Restaure o dump do passo 2 num banco novo, ao lado.** Primeiro rode **só** esta linha, digite a `POSTGRES_PASSWORD` (ela não aparece) e tecle Enter:

```
read -rs RESTORE_POSTGRES_PASSWORD
```

Se aparecer `Illegal option -s`, **não digite a senha**: rode `bash` e repita o `read`. Depois rode o resto:

```
export RESTORE_POSTGRES_PASSWORD
docker exec -e RESTORE_POSTGRES_PASSWORD scvc-backup sh /backup-db.sh restore <nome do dump> scvc_volta
unset RESTORE_POSTGRES_PASSWORD
```

Aparecem `restore: downloading ...`, `restore: loading into scvc_volta_restoring ...` e, no fim, a linha que permite continuar: `restore: ok, <nome do dump> is now the database scvc_volta`.

- Se a janela fechar aqui, não apague nada: a restauração continua sozinha. Abra outra, rode `bash` e a lista do passo 9, de minuto em minuto. O `scvc_volta` só aparece quando ficou completo: aí, siga para a comparação. Se em 10 minutos não aparecer, fale com o Maestro.
- Com `another backup or restore is running`, ainda está rodando: espere alguns minutos e olhe a lista do passo 9 antes de repetir.
- Com `the database scvc_volta already exists`, ele já foi restaurado, ou sobrou de uma tentativa anterior: fale com o Maestro ("Se for preciso desistir"). **Nunca use o `replace`** que a mensagem sugere.

Compare os dois bancos, para confirmar que o dump foi carregado direito:

```
docker exec scvc-backup sh /backup-db.sh counts scvc > /tmp/c-atual.txt
docker exec scvc-backup sh /backup-db.sh counts scvc_volta > /tmp/c-volta.txt
diff /tmp/c-atual.txt /tmp/c-volta.txt
```

As diferenças esperadas são as tabelas novas, as `_sqlx_migrations` e o que foi gravado depois do dump. Se uma tabela tiver **menos** linhas em `scvc` do que em `scvc_volta`, ou se ninguém souber explicar uma diferença, pare.

**8. Pare o backup e confira que ninguém está ligado ao banco:**

```
docker stop scvc-backup
docker exec scvc-postgres psql -X -U scvc -d postgres -c "SELECT usename, datname, count(*) FROM pg_stat_activity WHERE datname LIKE 'scvc%' GROUP BY 1,2"
```

A consulta tem de responder `(0 rows)`.

**9. Troque os nomes,** com a data de hoje no lugar de `<AAAAMMDD>`. Um comando de cada vez; cada um responde `ALTER DATABASE`:

```
docker exec scvc-postgres psql -X -U scvc -d postgres -c 'ALTER DATABASE scvc RENAME TO scvc_failed_<AAAAMMDD>'
```

Se aparecer `is being accessed by other users`, nada mudou: repita a consulta do passo 8, feche a sessão que ela mostrar e tente de novo com `(0 rows)`.

```
docker exec scvc-postgres psql -X -U scvc -d postgres -c 'ALTER DATABASE scvc_volta RENAME TO scvc'
```

Se o segundo falhar, ou se a janela fechar entre os dois, rode primeiro a lista logo abaixo. Se ela não mostrar `scvc`, devolva o nome ao banco que falhou e pare:

```
docker exec scvc-postgres psql -X -U scvc -d postgres -c 'ALTER DATABASE scvc_failed_<AAAAMMDD> RENAME TO scvc'
```

Confira:

```
docker exec scvc-postgres psql -X -At -U scvc -d postgres -c "SELECT datname FROM pg_database WHERE datname LIKE 'scvc%' ORDER BY 1"
```

Têm de aparecer `scvc` e `scvc_failed_<AAAAMMDD>`, e não `scvc_volta`.

**10. Restaure os arquivos,** com a `api` ainda parada. O Maestro dá os comandos prontos ("Arquivos: restaurar tudo"), com as pastas `deleted/` a partir do dia do dump, inclusive. Não inicie a `api` à mão no fim: quem a inicia é o passo 11.

**11. Ponha o commit antigo no ar.** Enquanto `build/first-round` apontar para a versão nova, **não faça Deploy**: ele mudaria o banco de novo. A branch volta antes, e só o Maestro faz isso, com a ordem do responsável pelo sistema. **Este passo nunca foi testado pelo EasyPanel.** Depois do Deploy, confira:

- no EasyPanel, que o SHA que subiu é o do commit antigo;
- no log do `backup-gate`, `backup gate: ok` (`docker ps -a --filter label=com.docker.compose.project=<projeto> --filter label=com.docker.compose.service=backup-gate --format '{{.Names}}'` e `docker logs <nome>`);
- o `/health` e o login;
- com a lista do passo 4, que `api`, `mcp`, `web` e `backup` estão de pé: é o Deploy que liga o `backup` de novo.

Se o log do `backup-gate` disser `under 50% of the previous good one`, o banco restaurado tem menos da metade do tamanho do último dump bom, e a `api` não sobe. Não repita o Deploy: fale com o Maestro. Só com a ordem dele, use `BACKUP_PREDEPLOY_FORCE` com a data de hoje em UTC ("Emergência: Deploy com o backup falhando"), faça o Deploy e apague a variável logo depois.

**12. Guarde o banco que falhou.** Nunca apague o `scvc_failed_<AAAAMMDD>`: só ele tem o que foi gravado depois do dump. O backup diário cobre só o `scvc`, e o dump do passo 6 é apagado depois de `BACKUP_KEEP_DAYS` dias. Por isso, no mesmo dia, baixe o dump do passo 6 no painel do R2 (bucket → objeto → Download) e guarde o arquivo, **ainda criptografado**, num lugar privado fora do servidor e fora desse bucket. Sem a `BACKUP_ENCRYPTION_PASSPHRASE` daquele dia ele não abre: confira que ela está no cofre de senhas.

**Se for preciso desistir**

- **Antes do passo 9** (o banco não mudou), veja primeiro o que está parado. Este comando só lê:

  ```
  docker ps -a --filter label=com.docker.compose.project=<projeto> --filter label=com.docker.compose.oneoff=False --format '{{.Label "com.docker.compose.service"}} | {{.Status}} | {{.Names}}' | sort
  ```

  Tem de haver exatamente uma linha que começa com `api`, uma com `mcp` e uma com `web`, as três com `Exited`; pode haver outras linhas, como `backup-gate`, `backup-role` e `rustfs-setup`, também com `Exited`. Com duas ou nenhuma de um deles, não ligue nada e mande a lista ao Maestro. `Up` quer dizer que esse não chegou a ser parado: pule o comando dele. Depois, ligue tudo de novo, um comando de cada vez:

  ```
  docker start $(docker ps -aq --filter label=com.docker.compose.project=<projeto> --filter label=com.docker.compose.service=api --filter label=com.docker.compose.oneoff=False)
  docker start $(docker ps -aq --filter label=com.docker.compose.project=<projeto> --filter label=com.docker.compose.service=mcp --filter label=com.docker.compose.oneoff=False)
  docker start $(docker ps -aq --filter label=com.docker.compose.project=<projeto> --filter label=com.docker.compose.service=web --filter label=com.docker.compose.oneoff=False)
  docker start scvc-backup
  ```

  Com a lista do passo 4, confira que `api`, `mcp`, `web` e `backup` estão de pé.
- **Depois do passo 9 e antes do Deploy do passo 11,** rode primeiro a lista do passo 9. Se ela não mostrar `scvc`, a troca parou entre os dois comandos: use só o comando do passo 9 que devolve o nome ao banco que falhou. Se mostrar `scvc` e `scvc_failed_<AAAAMMDD>`, devolva os nomes primeiro e confira com a lista do passo 9 (`scvc` e `scvc_volta`); depois, siga o item acima, a partir da lista do que está parado. Se a branch já tinha voltado para o commit antigo, avise o Maestro: ela precisa voltar para a versão nova, e até lá ninguém faz Deploy. Os nomes:

  ```
  docker exec scvc-postgres psql -X -U scvc -d postgres -c 'ALTER DATABASE scvc RENAME TO scvc_volta'
  docker exec scvc-postgres psql -X -U scvc -d postgres -c 'ALTER DATABASE scvc_failed_<AAAAMMDD> RENAME TO scvc'
  ```

- **Depois do Deploy do passo 11,** não dá para desfazer sem mudar a branch antes: fale com o Maestro.
- **O `scvc_volta` que sobra** impede a próxima restauração. Só com a ordem do Maestro, e depois de a lista do passo 9 mostrar que o `scvc` está lá, apague-o: `docker exec scvc-postgres dropdb -U scvc scvc_volta`.

Se algo der errado depois do passo 11 e as pessoas já tiverem gravado dados, não troque de novo por conta própria: fale com o Maestro e recomece do passo 1, com outro nome para o banco guardado.

Ensaiado em 2026-12-26, numa máquina de teste fora do EasyPanel, com este compose e dados fictícios. Primeiro, os passos 6 a 9, de `26cb3b504` para `c932c3791` e de volta: as contagens e os dados de todas as tabelas ficaram iguais aos de antes, e a `api` antiga iniciou sem erros. Depois, os passos 1 a 9 em sequência e todos os caminhos de desistência, com um segundo projeto no mesmo servidor, que não foi tocado; nesse, o `mcp` e a `web` eram substitutos. Não foram ensaiados: devolver os arquivos (passo 10), os passos 11 e 12, o EasyPanel e o Cloudflare R2.

Testado em 2026-12-24, fora do EasyPanel, com este compose, o binário de cada versão e dados fictícios:

| Banco já mudado por | `api` antiga | Resultado |
|---|---|---|
| `e6bad9c0` (uma migração, em um módulo novo) | `203508ea` | iniciou, com todos os dados |
| `58393eec` (mais duas, em módulos que já existiam) | `e6bad9c0` | **não iniciou**, nem com Restart; `58393eec` outra vez: iniciou, com todos os dados |
| o mesmo | `e6bad9c0`, com o dump do Deploy de `58393eec` | iniciou; o que foi gravado depois daquele Deploy se perdeu |
| o mesmo | `e6bad9c0`, com o dump do Deploy de volta | não iniciou |
| `58393eec` | `203508ea` | **não iniciou**; com o dump do Deploy de `58393eec`, iniciou |

A escolha do dump pela hora da migração foi testada do mesmo jeito, com dumps extras (`once`, o mesmo comando do diário) antes e depois dos Deploys:

| Volta | Dump escolhido | Resultado |
|---|---|---|
| de `58393eec` para `e6bad9c0` | o do Deploy de `58393eec` | iniciou, com o que existia antes daquele Deploy |
| a mesma, com o dump extra feito depois do Deploy de `58393eec` | nenhum: serve de contraprova | **não iniciou** |
| de `58393eec` para `203508ea`, passando por `e6bad9c0` | o do Deploy de `e6bad9c0`, o primeiro que mudou o banco | iniciou, com o que existia antes daquele Deploy |

**O que ainda não foi verificado (confirme no primeiro Deploy de produção com o `backup-gate`)**

- A ordem real no Compose: `api` antiga parada → `backup-gate` → `api` nova.
- O comando exato do EasyPanel (`docker compose up -d --build`? `--remove-orphans`? `--wait`? nome do projeto).
- Como o EasyPanel mostra um `up` que falhou, e se o log do `backup-gate` aparece na tela dele.
- Se o EasyPanel tem um limite de tempo de Deploy menor que o do `backup-gate`.
- Se um novo clique em Deploy, depois de uma falha do gate, inicia a `api` que ficou só criada (o Compose faz isso; o EasyPanel deve fazer).
- A duração real do backup com a `api` parada e o dump em produção.
- Que o nome gerado do contêiner do `backup-gate` não colide com `scvc-backup`.
- Que o Restart do EasyPanel realmente não roda o `backup-gate`.
- Que o `setsid` e o `sleep` da imagem do backup funcionam como nos testes (o limite de tempo mata o grupo do backup). A leitura das camadas da imagem indica Alpine com BusyBox, onde ambos existem; nos testes o `setsid` é o do util-linux do servidor.
- Que a linha `backup gate: start <data e hora>` é **nova a cada Deploy** (um `Exited (0)` antigo, sem rodar de novo, também satisfaria a condição da `api`).
- Se o EasyPanel recria ou reaproveita o contêiner do `backup-gate` entre Deploys (o gate apaga a trava ao iniciar, então os dois casos funcionam).
- O que o Restart e o Start do EasyPanel (e o `docker start`) fazem com uma `api` em `Created` depois de uma falha do gate (esperado: sobem a `api` e migram sem backup; por isso a regra é só Deploy).
- O que acontece se um Deploy for clicado enquanto outro roda, ou se um Deploy for cancelado com o gate em execução.
- Que mudar só `BACKUP_PREDEPLOY_*` ou `BACKUP_GATE_TIMEOUT` no Environment recria só o `backup-gate`, e não a `api`.
- Que o `scvc-backup` está de pé depois de um `up` que falhou no gate.

Não há como testar a falha em produção sem derrubar a `api` de propósito; o primeiro Deploy real é o teste do caminho de sucesso, e o de falha se confirma nos logs na primeira falha natural. A falha é coberta pelos testes de `deploy/tests/backup-scripts.sh`.

**Roteiro de observação do primeiro Deploy com o `backup-gate`** (para quem faz o Deploy; as respostas vão para o registro de entrega):

Antes: (1) fora de 05:55 a 06:10 UTC, com `BACKUP_PREDEPLOY_SKIP` e `BACKUP_PREDEPLOY_FORCE` **vazios**; (2) anote a hora (UTC) do clique.

Durante: (3) a `api` antiga para, o `backup-gate` aparece rodando e a `api` nova só inicia depois dele (`docker ps -a --format '{{.Names}} {{.Status}}' | grep -E 'backup-gate|api'`); (4) o log do `backup-gate` aparece no EasyPanel (senão, `docker logs <nome do gate>`) e a última linha é `backup gate: ok, dump scvc_... stored (N bytes, took Ns)`; a linha `backup gate: start` tem a hora do clique.

Depois: (5) o `backup-gate` está em `Exited (0)` e o nome dele não colide com `scvc-backup`; (6) `docker exec scvc-backup sh /backup-db.sh list` mostra o dump novo, com a hora logo depois do clique e tamanho parecido com o anterior (cerca de 4 MB); (7) anote o `took Ns`, o tamanho, o tempo total fora do ar (do clique até `/health` 200) e quanto a migração levou; (8) o EasyPanel mostrou o Deploy como sucesso e não apareceu limite de tempo próprio dele; (9) se possível, anote o comando ou as opções que o EasyPanel mostra no log do Deploy (`up -d`, `--build`, `--remove-orphans`, `--wait`); (10) no dia seguinte, o backup agendado das 06:00 UTC termina em `postgres backup: ok` e o monitor está verde.

Não faça: Restart ou Start na `api` se o gate falhar (o caminho é corrigir e clicar em Deploy); nem provoque uma falha de propósito em produção.

### Backup manual antes do Deploy (`predeploy`)

Continua disponível no contêiner do backup agendado, com as mesmas proteções (o `backup-gate` usa a mesma lógica de dump e de veredito):

```
docker exec scvc-backup sh /backup-db.sh predeploy [<data de hoje UTC, AAAA-MM-DD>]
```

Serve para o rollback para um commit sem o `backup-gate` (acima) e como backup extra antes de uma mudança grande. Ao contrário do `backup-gate`, ele divide a trava com o backup agendado (se o agendado estiver rodando, recusa na hora; evite 05:55 a 06:10 UTC), não tem limite de tempo e só avisa o monitor quando usa um escape. A última linha diz o que fazer:

| Última linha | O que fazer |
|---|---|
| `pre-deploy backup: ok, dump <nome> stored (took Ns): you can click Deploy now` | Clique em **Deploy** logo em seguida. |
| `pre-deploy backup: WARNING: dump stored (...), retention cleanup failed: <motivo>` | Pode clicar em **Deploy**; olhe a limpeza antes das 06:00 UTC. |
| `pre-deploy backup: FAILED: ...` | **Não faça o Deploy.** Corrija pela causa no log (R2, chaves, `backup-role`, proteção de tamanho) e rode de novo. Para aceitar um encolhimento conferido, repita com a data de hoje UTC no fim. |
| o comando não volta | `docker restart scvc-backup` e rode de novo; antes do Deploy, compare o tamanho do dump novo com o anterior em `list`. Se travar de novo, não faça o Deploy. |

Os escapes do `predeploy` continuam só com a data de hoje UTC: o argumento de data desliga a proteção de tamanho (`FORCED by escape`), e `docker exec -e BACKUP_PREDEPLOY_SKIP=AAAA-MM-DD scvc-backup sh /backup-db.sh predeploy` registra que você decidiu seguir sem backup (`SKIPPED by escape`). Ambos mandam `/fail` ao monitor.

Comportamentos que valem para o `backup-gate`, o `predeploy` e o agendado (cobertos por `deploy/tests/backup-scripts.sh`):

| O que | Comportamento |
|---|---|
| Qual dump vale | O veredito é sobre **o arquivo que a própria execução enviou** (o nome vem do comando de envio, não da listagem). Se outro dump mais novo aparecer ao mesmo tempo, isso não muda o veredito; a comparação de tamanho é com o último dump bom que vem antes dele (dumps com marcador `.rejected` não contam). |
| Dump muito menor que o último bom | A proteção `BACKUP_MIN_SIZE_PERCENT` barra a execução (`FAILED`). O dump barrado **não é apagado** (o bloqueio de 28 dias do bucket não deixa) e ganha um objeto `<nome>.rejected` ao lado, com a data e o motivo; a escolha do "anterior" **ignora dumps com esse marcador** e compara sempre com o **último dump bom**, então repetir com o mesmo banco pequeno continua barrado (vale também para o `backup` agendado). Aceitar a queda é o escape `FORCE` com a data de hoje: o dump aceito assim **não** é marcado e passa a ser o novo "último bom". Se o marcador não puder ser gravado, o log avisa (`WARNING: could not write ...rejected`) e a próxima execução poderia aceitar o dump pequeno: confira o banco antes de tentar de novo. A limpeza por idade remove o dump rejeitado junto com o marcador, depois de `BACKUP_KEEP_DAYS`; dumps rejeitados não contam entre os `BACKUP_KEEP_MIN` guardados. |
| Só a limpeza falha | O dump está guardado e passou na proteção: a execução do Deploy termina com `WARNING` e sai com 0; a agendada continua falhando e avisando. |

Só o Postgres é coberto aqui; o bucket de arquivos continua na cópia diária do `backup-files`. Como a migração é o que muda o banco, o dump anterior ao deploy é o ponto de volta (restauração em "Postgres: restaurar num banco de teste"); voltar o código não desfaz migração.

O dump e a cópia criptografada dele ficam um instante juntos em `/tmp` do contêiner (no disco do servidor, fora do volume `pgdata`); na restauração, o arquivo baixado e o descriptografado também. Conte com espaço livre de duas vezes o tamanho do backup compactado.

### Postgres: restaurar num banco de teste

Só confie no backup depois de restaurá-lo (e faça isso longe das 06:00 UTC, quando o backup agendado roda: se um estiver em andamento, o comando para dizendo isso). A restauração usa o dono `scvc`, cuja senha você digita na hora (assim ela não fica no histórico nem na lista de processos do servidor), e roda pelo próprio contêiner `backup`: ele baixa, descriptografa e carrega num banco novo, sem tocar no `scvc`. Com o nome de um arquivo da listagem:

```
read -rs RESTORE_POSTGRES_PASSWORD; export RESTORE_POSTGRES_PASSWORD
docker exec -e RESTORE_POSTGRES_PASSWORD scvc-backup sh /backup-db.sh restore scvc_AAAA-MM-DDTHH:MM:SSZ.sql.gz.enc scvc_teste
unset RESTORE_POSTGRES_PASSWORD
```

(digite a `POSTGRES_PASSWORD` depois do `read` e tecle Enter; o `-e` só com o nome faz o `docker` ler o valor do ambiente, sem a senha aparecer no comando).

A carga para no **primeiro erro** e roda numa transação só: ou o banco inteiro entra, ou nada entra (a linha `transaction_timeout`, que o `pg_dump` 18 da imagem escreve e o servidor 16 não conhece, é retirada antes). O banco é carregado como `scvc_teste_restoring` e só vira `scvc_teste` no fim. Se o banco `scvc_teste` já existir, o comando para: apague-o antes ou escolha outro nome. O fim é `restore: ok, ... is now the database scvc_teste`, seguido do número de linhas de cada tabela. Compare com o banco de produção e apague o banco de teste:

```
docker exec scvc-backup sh /backup-db.sh counts scvc_teste > teste.txt
docker exec scvc-backup sh /backup-db.sh counts scvc > producao.txt
diff teste.txt producao.txt
docker exec scvc-postgres dropdb -U scvc scvc_teste
rm teste.txt producao.txt
```

As tabelas têm de ser as mesmas; os números só podem diferir pelo que foi gravado depois do horário do backup (por exemplo `audit_log` e sessões). Uma tabela com 0 no teste e muitas linhas em produção é sinal de problema.

**Sem o servidor** (por exemplo, num computador seu): baixe o arquivo no painel do R2 (bucket → objeto → Download), descriptografe e descompacte com o `openssl` (1.1.1 ou mais novo; ele pede a senha da criptografia):

```
openssl enc -aes-256-cbc -d -pbkdf2 -iter 100000 -in scvc_AAAA-MM-DDTHH:MM:SSZ.sql.gz.enc -out scvc.sql.gz
gunzip scvc.sql.gz
```

O `scvc.sql` resultante é um dump em SQL puro, **com dados pessoais em claro**. Restaure-o num banco vazio com `sed '1,60{/^SET transaction_timeout = /d;}' scvc.sql | psql -v ON_ERROR_STOP=1 --single-transaction -d <banco vazio>` (psql 16.10 ou mais novo) e apague o arquivo depois. Com a senha errada o `openssl` quase sempre para com `bad decrypt`; se passar, o `gunzip` acusa (`not in gzip format`).

**Desastre (servidor novo, nunca no servidor em uso):** faça o deploy do compose com as mesmas variáveis (o mesmo bucket do R2). O banco novo está vazio e o `backup-gate` o **barra** (o dump vazio é bem menor que o último bom do bucket; ele guarda esse dump pequeno com um marcador `.rejected`): a `api` **não sobe** e não cria tabelas vazias. Isso é o esperado; **não use `BACKUP_PREDEPLOY_FORCE`**. O `scvc-backup` deve estar de pé (depende só do `postgres` e do `backup-role`); confira com `docker ps` e, se não estiver, `docker start scvc-backup`. Troque o banco vazio pelo backup:

```
read -rs RESTORE_POSTGRES_PASSWORD; export RESTORE_POSTGRES_PASSWORD
docker exec -e RESTORE_POSTGRES_PASSWORD -e CONFIRM_REPLACE=scvc scvc-backup sh /backup-db.sh restore scvc_AAAA-MM-DDTHH:MM:SSZ.sql.gz.enc scvc replace
unset RESTORE_POSTGRES_PASSWORD
```

O `replace` só mexe no `scvc` atual **depois** que o backup inteiro carregou sem erro em `scvc_restoring`. Aí ele renomeia o `scvc` para `scvc_replaced`, o `scvc_restoring` para `scvc` e só então apaga o `scvc_replaced`; se a troca falhar no meio, ele tenta desfazê-la e diz onde está cada cópia. Se sobrar um `scvc_replaced` de uma tentativa anterior, o comando para e explica o que fazer antes de rodar de novo (nunca apaga essa cópia sozinho).

Em seguida, **com `api`, `mcp` e `web` ainda paradas**, restaure os arquivos ("Arquivos: restaurar tudo") e confira que o comando terminou. Só então clique em **Deploy**: o `backup-gate` faz o dump do banco restaurado (passa na proteção de tamanho, pois é parecido com o último dump bom), a `api` aplica as migrações mais novas que o backup, se houver, e depois sobem `mcp` e `web`: assim ninguém vê anexos faltando. Não inicie a `api` à mão: isso migraria sem backup. Não faça a restauração do banco nem a dos arquivos perto das 06:00 e 06:30 UTC (03:00 e 03:30 em Brasília), quando rodam o backup e a cópia agendados: a cópia das 06:30 pode mover para `deleted/` arquivos que ainda não voltaram. Nunca use `replace` no servidor em produção para "voltar no tempo": restaure num banco de teste e decida com calma. Para voltar para uma versão anterior quando a nova mudou o banco, use os passos de "Emergência: trocar o banco pelo de antes, junto com o commit antigo", que não usam o `replace`.

### Arquivos: como funciona

O serviço `backup-files` (imagem `rclone/rclone`) lê o bucket da API (`S3_BUCKET`; por padrão no RustFS, pela rede interna) e todo dia, às `BACKUP_FILES_TIME` (UTC), sincroniza uma cópia criptografada em `files/current/`. Um arquivo que foi apagado ou substituído desde a última cópia não some: a versão antiga é movida para `files/deleted/<data e hora da cópia>/` e fica lá por `BACKUP_FILES_KEEP_DAYS` dias (30). Cada execução deixa um marcador em `files/runs/`. O conteúdo é criptografado pelo `crypt` do rclone (XSalsa20-Poly1305, autenticado; a chave vem da `BACKUP_FILES_ENCRYPTION_PASSPHRASE`); os **nomes** ficam legíveis, com `.bin` no fim. Os nomes são ids gerados pelo sistema (`modulo/<id da empresa>/<id do arquivo>`), sem dados pessoais.

A pasta `upload/` do bucket fica **fora da cópia**: ali só há os pedaços temporários dos arquivos que ainda estão sendo enviados, e o sistema os apaga em cerca de 24 horas (o arquivo pronto é gravado na pasta do seu módulo, que é copiada). Se entrassem na cópia, os pedaços apagados de um dia para o outro contariam como remoções, poderiam passar do limite de `BACKUP_FILES_MAX_DELETE_PERCENT` e parar a cópia de todos os arquivos. Por isso a contagem das remoções também ignora `upload/`, no bucket e na cópia, e o que uma versão anterior tenha copiado para `files/current/upload/` fica como está. Depois de restaurar tudo, quem estava no meio de um envio envia o arquivo de novo.

O `backup-files` não mexe em nada e grava `files/runs/<data>.failed` quando:

- não consegue listar o bucket de origem (RustFS fora do ar, chave errada) ou a cópia;
- o bucket de origem aparece vazio enquanto a cópia não está vazia (RustFS sem o volume);
- a cópia perderia mais de `BACKUP_FILES_MAX_DELETE_PERCENT` (10 %) dos arquivos de uma vez (com mais de 10 arquivos): volume parcial, bucket ou endpoint errado. Se a remoção for esperada (por exemplo, uma empresa removida), confira e rode `docker exec scvc-backup-files sh /backup-files.sh once force`.

Se outra cópia ainda estiver rodando (por exemplo, uma manual que passou das 06:30), a execução agendada não começa: grava `files/runs/<data>.locked` (não `.failed`, porque nada deu errado nem mudou) e avisa o monitor com `/fail`, já que naquele dia não houve cópia nova.

Na limpeza, só apaga pastas de `files/deleted/` e marcadores `.ok`, `.failed` e `.locked` de `files/runs/` cujo nome é uma data de execução; qualquer outro nome fica.

### Arquivos: primeira cópia manual

O contêiner se chama `scvc-backup-files` (confira com `docker ps --format '{{.Names}}'`). No servidor:

```
docker exec scvc-backup-files sh /backup-files.sh once
```

Termina em `files backup <data>: ok` (ou `failed`, com o motivo antes). A primeira cópia envia tudo e pode demorar; as seguintes só enviam o que mudou. Se uma cópia já estiver rodando, o comando para dizendo isso; mesmo assim, evite rodá-lo perto das 06:30 UTC. Os logs das cópias agendadas aparecem no serviço `backup-files` do EasyPanel. Para ver o que foi copiado:

```
docker exec scvc-backup-files sh /backup-files.sh rclone lsf -R enc:current | head
docker exec scvc-backup-files sh /backup-files.sh rclone lsf enc:deleted
```

(`enc:` é a cópia vista já descriptografada; `/backup-files.sh rclone ...` roda o `rclone` com a senha carregada.)

### Arquivos: restaurar um arquivo

Ache o caminho do arquivo (a chave do objeto, por exemplo `inventory/<id da empresa>/<id>`) com o `lsf` acima, ou com `rclone lsf -R enc:current | grep <id>`. Para devolver ao bucket da API a versão da última cópia:

```
docker exec scvc-backup-files sh /backup-files.sh rclone copyto enc:current/<chave> "source:<S3_BUCKET>/<chave>" -v
```

Para uma versão apagada ou anterior, use a pasta da data: `enc:deleted/<AAAA-MM-DDTHHMMSSZ>/<chave>` no lugar de `enc:current/<chave>`. Confira na tela do sistema que o arquivo abre.

### Arquivos: restaurar tudo

Com o RustFS (ou o bucket externo) no ar e o bucket já criado, com a `api` e a `web` paradas (num servidor novo, antes de iniciá-las) e **longe das 06:30 UTC** (03:30 em Brasília), quando a cópia agendada roda e poderia mover para `deleted/` arquivos que ainda não voltaram:

```
docker exec scvc-backup-files sh /backup-files.sh rclone copy enc:current "source:<S3_BUCKET>" -v --stats 30s
```

`copy` só acrescenta e sobrescreve, nunca apaga nada do bucket de destino. Para voltar ao estado do dia de um backup do banco, copie depois por cima as pastas `enc:deleted/<data>` **a partir da cópia do mesmo dia do backup do banco (inclusive)**, da mais nova para a mais antiga: um arquivo apagado entre as 06:00 do backup do banco e a cópia das 06:30 só está na pasta desse mesmo dia. Copiar uma pasta a mais não faz mal (o `copy` nunca apaga). Por isso a `BACKUP_FILES_KEEP_DAYS` precisa ser **pelo menos** a `BACKUP_KEEP_DAYS`: para restaurar um backup do banco de N dias atrás, são precisas as pastas `deleted/` desses N dias. Inicie a `api` e confira alguns arquivos na tela.

**Sem o servidor:** instale o rclone num computador seu e crie as duas remotas por variáveis de ambiente (a senha nunca vai para a linha de comando; o `read` não a mostra):

```
export RCLONE_CONFIG_R2_TYPE=s3 RCLONE_CONFIG_R2_PROVIDER=Cloudflare RCLONE_CONFIG_R2_REGION=auto
export RCLONE_CONFIG_R2_ENDPOINT=https://<id da conta>.r2.cloudflarestorage.com
read -r RCLONE_CONFIG_R2_ACCESS_KEY_ID; read -rs RCLONE_CONFIG_R2_SECRET_ACCESS_KEY; export RCLONE_CONFIG_R2_ACCESS_KEY_ID RCLONE_CONFIG_R2_SECRET_ACCESS_KEY
export RCLONE_CONFIG_ENC_TYPE=crypt RCLONE_CONFIG_ENC_REMOTE=r2:<bucket de backups>/files
export RCLONE_CONFIG_ENC_FILENAME_ENCRYPTION=off RCLONE_CONFIG_ENC_DIRECTORY_NAME_ENCRYPTION=false
read -rs SENHA; export RCLONE_CONFIG_ENC_PASSWORD="$(printf '%s' "$SENHA" | rclone obscure -)"; unset SENHA
rclone copy enc:current ./arquivos -v
```

Os arquivos saem em claro em `./arquivos` (contêm fotos e documentos de clientes): apague-os quando terminar. Senha errada dá `failed to authenticate decrypted block - bad password?`. O token restrito ao IP do servidor não funciona do seu computador: crie um token temporário só de leitura para isso e apague-o depois.

### Organização do bucket de backups

Tudo em UTC. Os nomes são previsíveis, para que o painel administrativo mostre o estado dos backups só listando o bucket com o token **somente leitura** (`BACKUP_STATUS_*`), sem baixar nem descriptografar nada:

| Caminho | O que é |
|---|---|
| `scvc/scvc_AAAA-MM-DDTHH:MM:SSZ.sql.gz.enc` | um backup do Postgres (a hora é o início do `pg_dump`). O mais recente é o último em ordem alfabética; o tamanho é o do arquivo criptografado. Só existe se o backup terminou: o envio é a última etapa. Bloqueado contra apagar por 28 dias. |
| `files/current/<chave>.bin` | a cópia atual de cada arquivo do bucket da API, com a mesma chave. |
| `files/deleted/AAAA-MM-DDTHHMMSSZ/<chave>.bin` | as versões apagadas ou substituídas encontradas na cópia que começou nessa hora; a pasta some depois de `BACKUP_FILES_KEEP_DAYS` dias. Bloqueado contra apagar por 28 dias. |
| `files/runs/AAAA-MM-DDTHHMMSSZ.ok`, `.failed` ou `.locked` | uma por execução da cópia de arquivos (hora de início), com três linhas: `started=`, `finished=` e `status=` (igual ao sufixo). `.ok`: a cópia terminou; a última `.ok` é a última cópia boa. `.failed`: falha de verdade (listagem, proteção contra remoção em massa, sync, limpeza). `.locked`: não rodou porque outra cópia segurava a trava; nada mudou. A lista oficial está em `deploy/tests/fixtures/run-markers.txt`, lida pelos testes do script e do painel. |

Prefixos diferentes de `scvc` e `files` mudam só a primeira parte (`BACKUP_S3_PREFIX`, `BACKUP_FILES_S3_PREFIX`; mude também os prefixos das regras do R2). Sinais de alerta para o painel: nenhum `scvc/…` ou `files/runs/….ok` nas últimas 26 horas; um `.failed` mais novo que o último `.ok` (um `.locked` não é falha, mas também não conta como cópia boa); ou o backup mais novo de `scvc/` com menos da metade do tamanho do anterior.

### Postgres: o papel só de leitura `backup`

O `backup-role` roda, como `scvc`, o equivalente a:

```
CREATE ROLE backup;   -- só se ainda não existir
ALTER ROLE backup WITH LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION PASSWORD '<BACKUP_POSTGRES_PASSWORD>';
GRANT pg_read_all_data TO backup;
ALTER ROLE backup SET default_transaction_read_only = on;
```

Para trocar a senha: mude a `BACKUP_POSTGRES_PASSWORD` no Environment (e no cofre) e faça o deploy; o `backup-role` aplica a nova. Se o `backup` não subir, veja o log do `backup-role` (ele para no primeiro erro). Se um dia o `pg_dump` falhar com um erro de "row-level security", rode `ALTER ROLE backup BYPASSRLS;` como `scvc`.

### O que ainda depende de decisão

- **`files/current/` não tem bloqueio.** Quem tomar o servidor consegue apagar a cópia atual dos arquivos no R2 com o token de escrita (as versões em `files/deleted/` e os backups do banco ficam protegidos pelo bloqueio de 28 dias). Fechar isso exige uma cópia completa a mais, imutável (por exemplo, uma cópia semanal de `files/current/` para um prefixo com bloqueio), o que multiplica o espaço ocupado pelos arquivos no R2. É uma decisão de custo, ainda em aberto.
- **O backup do banco não tem assinatura.** O AES-256-CBC do `openssl` não detecta alteração do arquivo. O bloqueio de 28 dias impede sobrescrever os backups recentes, e a restauração carrega primeiro num banco separado, mas uma assinatura (HMAC ou `age`) de cada backup ainda está em aberto como melhoria.

### Outros backups

- **RustFS:** o `backup-files` já copia o bucket para o R2 todo dia. Uma cópia extra do volume, se quiser: o volume `rustfsdata` guarda as fotos e exportações. Copie-o fora do servidor, de preferência com o `rustfs` parado: `docker run --rm -v <volume>:/data -v $PWD:/backup busybox tar czf /backup/rustfs-$(date +%F).tgz -C /data .`; ou copie o bucket com `rclone sync rustfs:<bucket> <outro-destino>` (mais seguro com o sistema no ar). Teste a restauração em outro volume.
- **S3 externo:** ligue o versionamento ou a replicação do provedor, se o plano oferecer; a API só apaga arquivos de empresas removidas.
- **Segredos:** guarde os `NFE_CSRT_PR_*_CODE`, `CERTIFICATE_KEY`, `AUTH_CODE_SECRET`, a senha do Postgres, a `BACKUP_POSTGRES_PASSWORD`, a `BACKUP_ENCRYPTION_PASSPHRASE` e a `BACKUP_FILES_ENCRYPTION_PASSPHRASE` em um cofre de senhas.
- Reverter o código não desfaz alterações no banco: o `backup-gate` faz o backup em todo Deploy (seção "Backup automático no Deploy"); só um rollback para um commit sem ele pede o `predeploy` manual antes.

## Console do banco (psql, somente leitura)

Para consultas, use um usuário que **não consegue** escrever, em vez de confiar em cuidado. Uma vez, como administrador (`scvc`), no console do serviço `postgres` do EasyPanel ou no servidor com `docker exec -it scvc-postgres sh`:

```
psql -U scvc -d scvc
CREATE ROLE leitura LOGIN PASSWORD '<senha gerada com: openssl rand -hex 24>';
GRANT pg_read_all_data TO leitura;
ALTER ROLE leitura SET default_transaction_read_only = on;
```

Guarde a senha no cofre. Depois, no dia a dia, entre sempre com esse usuário (o `-h 127.0.0.1` força a conferência da senha):

```
psql -h 127.0.0.1 -U leitura -d scvc
```

Ele lê **todas** as tabelas, inclusive dados pessoais: use só quando precisar, e não copie resultados para fora sem necessidade. O `default_transaction_read_only` e, se quiser, `PGOPTIONS='-c default_transaction_read_only=on'` só protegem contra acidente (um usuário com permissão pode desligá-los); quem impede a escrita de verdade é o papel `leitura` não ter permissão de gravar. Os scripts de `docs/ops/` (`farm-grain-merchant-records.sql`, `weighing-stale-kg.sql`) só têm `SELECT`: `psql -h 127.0.0.1 -U leitura -d scvc -f arquivo.sql` (ou cole o conteúdo). Nunca rode `UPDATE`, `DELETE` ou `DROP` à mão em produção; correções saem pelo sistema.

## Depois da primeira subida (checklist)

Faça uma vez, na ordem, e marque cada item:

- [ ] **Introspecção bloqueada:** o teste do `curl` de "Ajustes no proxy" responde 403/404.
- [ ] **IP do cliente:** de fora do servidor, envie `curl -s -H 'X-Forwarded-For: 1.2.3.4' https://api.<domínio>/health` e confira nos logs da `api` (ou na tela de auditoria/sessões, num login de teste) que o IP registrado é o **seu**, não `1.2.3.4`. Se aparecer `1.2.3.4`, `TRUSTED_PROXY_HOPS` está menor do que o número de proxies. **Variante com Cloudflare** (`CLIENT_IP_HEADER=cf-connecting-ip`): repita com `-H 'CF-Connecting-IP: 1.2.3.4'` direto no IP do servidor (sem passar pelo Cloudflare) e confira que o cabeçalho é ignorado; só o que vem das faixas do Cloudflare vale.
- [ ] **Domínio `s3`:** `curl -s -o /dev/null -w "%{http_code}\n" https://s3.<domínio>/<bucket>/qualquer` (sem credenciais) → **403**. Listar o bucket sem credenciais também → 403. O console web não pode responder (`https://s3.<domínio>/rustfs/console/` não abre; não existe domínio para a porta 9001).
- [ ] **Segredos em cofre:** `CERTIFICATE_KEY`, `AUTH_CODE_SECRET`, `MCP_INTROSPECTION_SECRET`, `BACKUP_ENCRYPTION_PASSPHRASE`, `BACKUP_FILES_ENCRYPTION_PASSPHRASE`, as senhas do Postgres, do `leitura` e do `backup` (`BACKUP_POSTGRES_PASSWORD`) e as chaves do RustFS, do R2, do Resend e da Evolution estão no cofre de senhas, fora do servidor.
- [ ] **Docker Compose 2.23.1 ou mais novo** no servidor (`docker compose version`): os scripts dos backups vão dentro do compose (`configs.content`). Com um mais antigo, `backup`, `backup-gate`, `backup-role` e `backup-files` não sobem.
- [ ] **Papel `backup`:** o `backup-role` terminou com `Exited (0)` e `docker exec scvc-backup env | grep -c '^POSTGRES_USER=backup$'` responde `1`.
- [ ] **Backup no Deploy:** o primeiro Deploy terminou com o `backup-gate` em `Exited (0)` e `backup gate: ok, dump ... stored` no log dele, e a `api` subiu depois; o dump apareceu no R2. Anote o `took Ns` e confirme os itens da lista "O que ainda não foi verificado" em "Backup automático no Deploy".
- [ ] **R2 protegido:** as regras de **Bucket lock** (28 dias em `scvc/` e `files/deleted/`) e as de ciclo de vida estão criadas como em "Criar o bucket e o token no R2", nenhuma regra apaga `scvc/` ou `files/current/`, e o token de escrita está **restrito ao IP do servidor**.
- [ ] **Alerta:** os dois monitores de "Alerta de backup parado" estão criados, as URLs estão em `BACKUP_HEARTBEAT_URL` e `BACKUP_FILES_HEARTBEAT_URL`, e cada um recebeu o primeiro ping.
- [ ] **Backup e restauração:** rode o primeiro backup manual (`docker exec scvc-backup sh /backup-db.sh once`), confira o arquivo no R2 e **restaure-o num banco de teste** (seção "Backups"); compare as contagens com o `diff` de lá e só confie no backup depois disso. Rode também a primeira cópia dos arquivos (`docker exec scvc-backup-files sh /backup-files.sh once`) e restaure um arquivo. As duas senhas de criptografia estão no cofre.
- [ ] **`/health` com as 5 raízes ICP-Brasil:** `curl https://api.<domínio>/health` responde `ok` (a API não inicia sem as raízes; confira também que o log da `api` não tem aviso sobre elas).
- [ ] **Chave restrita do RustFS (L-1):** a API começa com a chave de administrador. Ligue o console do RustFS por pouco tempo (`RUSTFS_CONSOLE_ENABLE=true` e um acesso só seu, por exemplo túnel SSH, nunca um domínio público), crie uma chave só para o bucket, troque `S3_ACCESS_KEY_ID`/`S3_SECRET_ACCESS_KEY` no `api`, desligue o console de novo e redeploy. Teste enviando uma foto.
- [ ] **Datas de renovação das raízes ICP-Brasil:** v5 vence em **2029-03-02**; v10 e v11 em **2032-07-01** (v12 em 2037-10-22, v13 em 2045-02-14). Anote no calendário a revisão da pasta `backend/crates/fiscal/certs/icp-brasil/` seis meses antes de cada data.

## Câmeras

As câmeras ao vivo (ADR 0033) chegam **desligadas**: sem as variáveis `MEDIA_*` a API não monta as rotas das câmeras (404), não abre a porta interna e não consulta o servidor de vídeo; sem `media` em `COMPOSE_PROFILES` o `tailscale` não sobe. O vídeo nunca passa por este servidor: ele roda num servidor de vídeo separado ([media.md](media.md)), e os dois só conversam pela rede privada Tailscale.

**Como o EasyPanel fica:**

- A `api` está em duas redes: `default` (a de sempre, onde o Traefik a encontra pelo domínio `api.<domínio>`) e `media-link`, com o endereço fixo `172.31.255.2`. A porta interna das câmeras (8082) escuta **só** nesse endereço (`MEDIA_INTERNAL_BIND_ADDRESS=172.31.255.2:8082`) e não tem domínio.
- A rede `media-link` (no Docker, `<projeto>_media-link`; no EasyPanel de produção, `scvc-system_compose_media-link`) tem a faixa `172.31.255.0/29`; os endereços automáticos saem de `172.31.255.4/30`, então o `.2` é sempre da `api`. Nela ficam só a `api` e o `tailscale`: `web`, `mcp`, `rustfs` e os backups não alcançam nem a porta 8082 nem o proxy do `tailscale`.
- O `tailscale` (perfil `media`) fica só na `media-link`, sem porta e sem domínio. Ele entrega a porta 8082 da `api` à rede privada (só TCP 8082, Funnel desligado) e oferece à `api` um proxy de saída para essa rede (`http://tailscale:1055`). O estado dele fica no volume `tsstate`.
- Num Deploy, enquanto a `api` está parada (backup e migrações), o servidor de vídeo não consegue autorizar: quem abrir uma câmera nesse tempo e câmeras que reconectarem são recusados; o que já está passando continua. Quando a `api` volta, tudo se ajusta sozinho.

**Ordem para ligar (obrigatória):**

1. **Primeiro, um Deploy sem nenhuma `MEDIA_*`.** Esta versão do compose já cria a rede `media-link` e põe a `api` em `172.31.255.2`. Confira:
   - `docker network inspect scvc-system_compose_media-link --format '{{range .Containers}}{{.Name}} {{.IPv4Address}}{{"\n"}}{{end}}'` mostra a `api` em `172.31.255.2/29`;
   - a faixa `172.31.255.0/29` não se sobrepõe a nenhuma outra rede do servidor: `docker network inspect $(docker network ls -q) --format '{{.Name}} {{range .IPAM.Config}}{{.Subnet}} {{end}}'` não mostra outra rede dentro de `172.31.255.0/29` (se mostrar, pare e avise: a faixa é decisão do ADR 0033);
   - de fora do servidor, `curl https://api.<domínio>/health` continua respondendo 200 (o Traefik ainda chega à `api` pela rede `default`).

   Se as `MEDIA_*` forem preenchidas antes disso e a `api` não estiver em `172.31.255.2`, a porta interna não abre e **a API inteira não inicia**, inclusive as rotas públicas.
2. **Tailscale:** a política da rede privada como em [media.md](media.md) ("Tailscale"), e uma chave de autenticação de uso único, pré-aprovada, com a tag `tag:scvc-api`.
3. **Segredos e `tailscale`, ainda sem nenhuma `MEDIA_*`:** gere os três segredos (`openssl rand -hex 32` cada, todos diferentes) e guarde-os no cofre: `MEDIA_AUTH_SECRET`, `MEDIA_REMUX_SECRET`, `MEDIA_VIEWER_TOKEN_SECRET`. No Environment, só `TS_AUTHKEY` (a chave do passo 2) e `COMPOSE_PROFILES=rustfs,media`. **Deploy.** Quando o `tailscale` aparecer conectado no painel do Tailscale, leia o endereço dele: `docker exec scvc-tailscale tailscale ip -4` (`100.x.y.z`). Esse endereço é o `MEDIA_API_AUTH_HOST` do servidor de vídeo. Ele não muda enquanto o volume `tsstate` existir; se o `tailscale` virar um nó novo (volume perdido ou apagado), leia de novo e troque no `.env` do servidor de vídeo ([media.md](media.md), "Tailscale").
4. **Servidor de vídeo** de pé, como em [media.md](media.md), com esse endereço e os mesmos `MEDIA_AUTH_SECRET` e `MEDIA_REMUX_SECRET`.
5. **Variáveis** na aba Environment (tabela abaixo), com `FEATURE_CAMERAS=true`. **Deploy.**
6. As verificações abaixo e a lista de [media.md](media.md) ("Antes de liberar").

**Variáveis das câmeras** (todas só no Environment; `FEATURE_CAMERAS=true` liga as câmeras, e as sete `MEDIA_*` seguintes vão todas juntas ou nenhuma, senão a API não inicia):

| Variável | Como obter |
|---|---|
| `FEATURE_CAMERAS` | `true` (o padrão é `false`: sem ela, as câmeras ficam escondidas e nenhuma `MEDIA_*` é lida) |
| `MEDIA_INTERNAL_BIND_ADDRESS` | `172.31.255.2:8082` (sempre esse valor) |
| `MEDIA_AUTH_SECRET` | `openssl rand -hex 32`; o mesmo valor no `.env` do servidor de vídeo |
| `MEDIA_REMUX_SECRET` | `openssl rand -hex 32`, diferente da anterior; o mesmo valor no `.env` do servidor de vídeo |
| `MEDIA_VIEWER_TOKEN_SECRET` | `openssl rand -hex 32`, diferente das outras (fica só aqui) |
| `MEDIA_PUBLIC_URL` | `https://media.<domínio>`; também vai para o build do `web` |
| `MEDIA_RTMP_URL` | `rtmp://media.<domínio>:1935` |
| `MEDIA_API_URL` | `http://<IP Tailscale do servidor de vídeo, 100.x.y.z>:9997` |
| `MEDIA_PROXY_URL` | `http://tailscale:1055` (obrigatória em produção) |
| `TS_AUTHKEY` | a chave do passo 2 (preenchida já no passo 3); só é usada na primeira subida do `tailscale` (depois vale o estado do volume `tsstate`). Pode ser apagada do Environment depois que o `tailscale` aparecer conectado |
| `MEDIA_ALERT_URL` | opcional: URL `https://` de um monitor externo, chamada com `/fail` quando a porta interna recebe chamadas demais por minuto |
| `MEDIA_AUTH_ALERT_PER_MINUTE` | opcional, `600` por padrão |
| `MEDIA_H265_ENABLED` | opcional, `false` por padrão; `true` só depois do teste de campo ([media.md](media.md)) |
| `MEDIA_INTERNAL_READER_ENABLED`, `MEDIA_INTERNAL_READER_TOKEN`, `MEDIA_INTERNAL_NETWORKS` | deixe vazias: o leitor interno (detecção futura) fica desligado |

Os três segredos (`MEDIA_AUTH_SECRET`, `MEDIA_REMUX_SECRET`, `MEDIA_VIEWER_TOKEN_SECRET`) vão para o cofre de senhas; dois iguais impedem a API de iniciar.

**Verificações no EasyPanel** (depois do Deploy com o perfil `media`):

- [ ] `docker network inspect scvc-system_compose_media-link` mostra **só** a `api` (em `172.31.255.2`) e o `tailscale` (dentro de `172.31.255.4/30`), mesmo quando o `tailscale` subiu antes da `api`.
- [ ] `docker inspect scvc-tailscale --format '{{json .NetworkSettings.Networks}}'` mostra só a `media-link`.
- [ ] De dentro de `web`, `mcp`, `rustfs` e `backup` (`docker exec <contêiner> ...`, com o que a imagem tiver: `curl`, `wget` ou `node`), nenhum destes responde: `http://tailscale:1055`, `http://172.31.255.2:8082`, `http://api:8082`.
- [ ] Dentro da `api`, a porta 8082 escuta só em `172.31.255.2` (`docker exec <api> cat /proc/net/tcp`: o endereço local da porta `1F92` é `02FF1FAC`, nunca `00000000`).
- [ ] `docker exec scvc-tailscale tailscale serve status` mostra só TCP 8082, e o Funnel está desligado (`tailscale funnel status`).
- [ ] O servidor de vídeo alcança `/internal/media/auth` pela rede privada; uma chamada sem a senha recebe 401.
- [ ] Nenhum domínio do EasyPanel aponta para a porta 8082 nem para o `tailscale`.
- [ ] Depois de um Deploy com o perfil `media`: `backup-gate` ok, `api` saudável, `tailscale` de pé, e as câmeras voltam a ficar Online depois que a `api` reinicia.

## Atualizar para uma nova versão

1. Leia o registro de entrega da versão (`docs/delivery/`) e as notas de lançamento. Todo registro diz se a versão pode voltar ou se é **"só para a frente"**; sem essa linha, peça ao Maestro para completar antes do Deploy.
2. **CI verde:** só faça o Deploy de um commit cujas execuções `Backend` e `Frontend` do GitHub Actions passaram para aquele SHA exato (veja `docs/deploy/ci.md`). O botão **Deploy** do passo 6 confere isso sozinho e não faz o Deploy se não estiver verde. Mudanças em `.github/**` (inclusive `.github/migration-gate/allow.txt`) só valem com a aprovação do usuário registrada em `docs/delivery/decisions.md`.
3. **Confira que o "License gate" está verde no commit exato que vai subir:** no GitHub, aba Actions, workflow "License gate", há pelo menos uma execução de `push` desse commit (o mesmo hash que o EasyPanel vai usar) que terminou com sucesso em todos os jobs, e nenhuma execução desse hash está vermelha. Uma execução duplicada cancelada não bloqueia. Sem execução verde para esse hash, ou com alguma vermelha: não faça o Deploy. Uma dependência com licença GPL, AGPL ou SSPL, ou fora da lista de licenças permitidas, precisa da aprovação do usuário antes; avisos de LGPL/MPL não bloqueiam.
4. **Confira que o R2 dos backups está de pé** (`BACKUP_*` preenchidas, token válido, bucket acessível): o Deploy faz o backup sozinho e **não inicia a `api` se ele falhar**. Não há passo manual de backup (exceção: voltar para um commit sem o `backup-gate`; veja "Voltar para uma versão anterior").
5. Antes de versões que o pedem, rode as verificações em produção (por exemplo `docs/ops/weighing-stale-kg.sql` antes da migração que remove as colunas `*_kg`: os dois números têm de ser 0, senão a migração para sem apagar nada). Só importam quando já há dados.
6. **Deploy pelo GitHub:** Actions → **Deploy** → **Run workflow**, com "Use workflow from" em `build/first-round` (outra branch é recusada). O workflow confere que `Backend` e `Frontend` estão verdes para o SHA atual de `build/first-round` (ou, num commit só de `docs/`, para o commit anterior com execuções e código idêntico) e só então chama o webhook de Deploy do EasyPanel; se algo não estiver verde, ou a API do GitHub falhar, ele para com o motivo no log e nada sobe. Ele também exige a suíte completa verde para esse código: uma execução de **Tests nightly** com o job `Full suites green at <sha>` com sucesso. Se não houver, o erro manda rodar à mão: Actions → **Tests nightly** → **Run workflow** em `build/first-round`; espere ficar verde e rode o Deploy de novo. Não faça push em `build/first-round` enquanto ele roda (o EasyPanel sobe a ponta da branch). Uma vez, **antes do primeiro Deploy**: no GitHub → Settings → Environments, crie o ambiente `production`; em "Deployment branches and tags" escolha "Selected branches and tags" e deixe só `build/first-round`; se quiser aprovar cada Deploy, marque "Required reviewers" com o seu usuário; e, dentro desse ambiente, cadastre o segredo `EASYPANEL_WEBHOOK` com a URL do webhook de Deploy do serviço Compose (copiada no EasyPanel). Tem de ser segredo **do ambiente**, não do repositório (um segredo do repositório pode ser lido por qualquer workflow de qualquer branch). O Auto Deploy do EasyPanel continua desligado. O build roda no servidor; o Compose recria a `api` (o contêiner antigo cai com `SIGTERM`, até 45 s para terminar as requisições), o `backup-gate` faz o backup e só com `backup gate: ok` a `api` nova inicia e aplica as migrações. **A `api` fica fora do ar durante o backup (`took Ns`) mais as migrações.** Acompanhe o log do `backup-gate` e anote o `took Ns` e o tamanho do dump no registro de entrega. Se ele falhar, o sistema fica fora do ar até um Deploy que passe: use a tabela de "Backup automático no Deploy".
7. Confira `/health`, o login e o `mcp` como no primeiro boot.
8. Confira no EasyPanel o SHA que subiu (tem de ser o do resumo da execução Deploy) e atualize a variável do repositório `PRODUCTION_REF` (GitHub → Settings → Secrets and variables → Actions → Variables) para o SHA que acabou de ir para produção: é dele que o `migration-gate` parte no próximo push.
9. Se algo falhar: **não volte para o commit antigo sem antes comparar as migrações** ("Voltar para uma versão anterior"). Sem migração nova, e se o registro da versão não diz "só para a frente", volte com o Maestro. Com uma ou mais, voltar só o código deixa o sistema fora do ar: corrija com um novo commit (a regra do projeto é só avançar) ou, só em emergência e com o Maestro, troque o banco pelo de antes, o que **perde o que foi gravado depois do dump** ("Emergência: trocar o banco pelo de antes, junto com o commit antigo"). Se o problema for o próprio backup, veja "Emergência: Deploy com o backup falhando".

### Conferir os modelos de documento

Só nas versões em que o registro de entrega pedir. Mostra se os contratos e as fichas continuam saindo iguais depois do Deploy. O comando só lê o banco e os PDFs guardados, não grava nada e não mostra nomes, textos nem valores. Não compila nada no servidor.

Só vale para uma versão **sem migração nova**, porque a diferença aparece depois do Deploy e a saída é voltar a versão. O Maestro confere isso e ensaia a volta antes, com dados inventados. Voltar pelo botão do EasyPanel ainda não foi provado: siga só os passos que o Maestro mandar junto com a versão. Faça fora do horário de trabalho. Entre os passos 1 e 4, ninguém emite documento nem exclui de vez uma empresa ou um registro.

1. **Antes do Deploy**, no console do serviço `api` no EasyPanel:

   ```
   ATE=$(date -u -d '-6 minutes' +%Y-%m-%dT%H:%M:%SZ); echo "$ATE"
   /usr/local/bin/app check-printable-templates --until "$ATE" 2>&1 | grep -E '^(versions|issued|rerender|files|end) |ERROR'
   ```

2. Copie o momento (a primeira linha) e o resultado. A última linha tem de começar com `end ok`, e o primeiro número depois dela não pode ser 0. Se não for assim, ou se aparecer `ERROR`, **não faça o Deploy** e avise o Maestro. Na linha `rerender`, o último número é quantos documentos emitidos não puderam ser conferidos: se não for 0, avise o Maestro antes do Deploy.
3. Faça o Deploy e espere a `api` ficar saudável.
4. No console da `api` nova, rode de novo com o **mesmo momento** do passo 1:

   ```
   ATE=<o momento copiado>
   /usr/local/bin/app check-printable-templates --until "$ATE" 2>&1 | grep -E '^(versions|issued|rerender|files|end) |ERROR'
   ```

5. Compare com o resultado do passo 2. **Tudo igual:** pronto. **Qualquer diferença, `ERROR` ou falta do `end ok`:** ninguém emite documento, e avise o Maestro na hora. Não volte a versão sozinho.
6. Se alguém emitiu um documento depois do Deploy e o resultado mudou, liste os ids no console do banco, para o Maestro conferir: `SELECT id FROM printable_forms.issued_forms WHERE issued_at > '<o momento copiado>' ORDER BY id;`

Os números mostram o tamanho do negócio: mande o resultado só ao Maestro, em particular, nunca ao GitHub, e apague a cópia no fim.

## Segurança em resumo

- Só `web`, `api` e `mcp` (e `s3`, que só aceita requisições assinadas) têm domínio. O Postgres nunca tem porta aberta.
- Os contêineres rodam sem root, com `no-new-privileges` e sem capacidades extras (exceto o Postgres, que usa o usuário da imagem; o RustFS roda como 10001; o `backup`, o `backup-gate` e o `backup-files` rodam como root da imagem e o `backup-role` como o usuário `postgres`, mas sem nenhuma capacidade e com `no-new-privileges`).
- Os backups do Postgres e dos arquivos saem do servidor já criptografados, para um bucket privado do R2 com token restrito a ele e ao IP do servidor. Os backups do banco e as versões antigas dos arquivos ficam bloqueados contra apagar por 28 dias, mesmo para esse token.
- O `backup` lê o banco com o papel só de leitura `backup`; a senha do dono `scvc` só entra na restauração, digitada na hora.
- Nenhum segredo está no repositório: `deploy/env.example` só tem nomes.
