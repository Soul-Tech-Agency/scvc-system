# Publicar no EasyPanel

Guia para quem publica o SCVC Sistemas pela primeira vez. O que roda e como o MCP (assistente de IA) se encaixa está em [mcp.md](mcp.md); este guia cobre a pilha inteira.

**Não foi validado:** os arquivos `backend/Dockerfile`, `frontend/Dockerfile` e `deploy/docker-compose.yml` foram revisados e o compose passou em `docker compose config`, mas nenhuma imagem foi construída (o servidor de desenvolvimento não tem acesso ao Docker). O primeiro build no EasyPanel é o primeiro teste real: leia os logs dele.

## O que sobe

| Serviço | O que é | Exposto? |
|---|---|---|
| `postgres` | PostgreSQL 16, volume `pgdata` | não, só na rede interna |
| `api` | binário `app` (Rust), porta 8080 | sim, domínio `api.<domínio>` |
| `mcp` | binário `mcp` (Rust), porta 8081 | sim, domínio `mcp.<domínio>` |
| `web` | Next.js (standalone), porta 3000 | sim, domínio `app.<domínio>` |
| `rustfs` + `rustfs-setup` | armazenamento S3 próprio (RustFS), volume `rustfsdata`; o `rustfs-setup` só cria o bucket e sai. Ativo com `COMPOSE_PROFILES=rustfs` | só a porta 9000, em `s3.<domínio>` com HTTPS (a API exige `https://`) |
| `backup` + `backup-role` | backup diário do Postgres, criptografado, para um bucket privado do Cloudflare R2 (imagem `itbm/postgres-backup-s3`, com o papel só de leitura `backup`); o `backup-role` só cria ou atualiza esse papel e sai (veja "Backups") | não, nenhuma porta; só fala com o `postgres` pela rede interna e com o R2 pela internet |
| `backup-predeploy` | um backup do Postgres a cada deploy, antes de a `api` (que roda as migrações) ser tocada; roda uma vez e sai, e a `api` só sobe depois dele (veja "Backup antes de cada deploy") | não, nenhuma porta |
| `backup-files` | cópia diária, criptografada, do bucket de arquivos (fotos, vídeos, PDFs, exportações) para o mesmo bucket do R2, guardando por 30 dias o que foi apagado ou trocado (imagem `rclone/rclone`; veja "Backups") | não, nenhuma porta; lê o `rustfs` pela rede interna |

Nenhuma porta é publicada no host: o proxy do EasyPanel (Traefik) encontra os serviços pelo nome e cuida do HTTPS.

## Antes de começar (bloqueios)

1. **Certificados da ICP-Brasil.** A API em produção não inicia sem os `*.pem` de `backend/crates/fiscal/certs/icp-brasil/`. As raízes v5, v10, v11, v12 e v13 já estão no repositório, com a origem e os hashes registrados no `README.md` da pasta. O ITI só publica o SHA-512 dos ZIPs (no mesmo servidor dos arquivos), então vale conferir os SHA-256 do README contra um download independente, e a cadeia da SEFAZ só é confirmada em homologação.
2. **Repositório privado.** O EasyPanel precisa ler o repositório: ao criar o serviço com origem Git, ele mostra uma chave de deploy (SSH); cadastre-a em GitHub → Settings → Deploy keys do repositório (somente leitura).
3. **Domínios.** Quatro nomes apontando (registro A) para o IP do servidor: `app.<domínio>`, `api.<domínio>`, `mcp.<domínio>` e `s3.<domínio>` (o armazenamento).
4. **E-mail (Resend).** Crie a conta em resend.com, adicione o domínio de envio em **Domains** e crie os registros DNS que ele mostrar (SPF e DKIM; opcionalmente DMARC) no provedor do seu domínio. Espere o domínio ficar **Verified**: sem isso o Resend recusa o envio. Depois crie uma chave em **API Keys** (permissão de envio) e guarde-a: ela é o `SMTP_PASSWORD`. O `SMTP_FROM` é um endereço desse domínio verificado (por exemplo `SCVC Sistemas <nao-responda@seudominio.com.br>`).
5. **WhatsApp (Evolution API).** A Evolution API pode ser outro serviço do EasyPanel (há um template no catálogo): instale-o em seu próprio projeto ou serviço, com um domínio próprio em HTTPS (por exemplo `evolution.<domínio>`). Abra o painel dele, crie uma instância e conecte-a ao WhatsApp lendo o **QR code** com o celular do número que vai enviar as mensagens. Anote o nome da instância e o **token da instância**; a chave global (`AUTHENTICATION_API_KEY` do serviço) nunca vai para este sistema. Se o celular desconectar, a instância precisa ler o QR code de novo.

## Passo a passo

1. No EasyPanel: **Create Project** (por exemplo `scvc`).
2. **+ Service → Compose.** Origem **Git**: o repositório, a branch de produção e o caminho do arquivo `deploy/docker-compose.yml`. (Se a sua versão do EasyPanel só aceitar colar o YAML, o `build:` não funciona sem o código: use a alternativa de serviços App, abaixo.)
3. Aba **Environment**: cole os nomes de `deploy/env.example` e preencha (tabela a seguir).
4. **Domains** (na aba do serviço Compose, um por serviço): `app.<domínio>` → `web`, porta 3000; `api.<domínio>` → `api`, porta 8080; `mcp.<domínio>` → `mcp`, porta 8081; `s3.<domínio>` → `rustfs`, porta 9000. HTTPS ligado nos quatro (Let's Encrypt do EasyPanel).
5. **Deploy.** A ordem é automática: `postgres` saudável → `api` (roda as migrações ao iniciar) saudável → `mcp` e `web`.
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
| `SCALE_APP_DOWNLOAD_BASE_URL` | opcional, vazio por padrão. `https://github.com/LvDias/scvc-balanca-releases/releases` para o botão de download do app da balança. |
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

Para gerar um valor: `openssl rand -base64 48` em qualquer terminal (inclusive o console do EasyPanel). Para a `MCP_INTROSPECTION_SECRET`, a mínima é 32 caracteres. Se faltar uma variável obrigatória, o compose (ou a API) para dizendo qual.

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

**Regra de ciclo de vida.** Onde o provedor suportar, crie uma regra que **cancela uploads multipart incompletos após 1 dia** (AWS S3: `AbortIncompleteMultipartUpload` com `DaysAfterInitiation: 1`; R2 e B2 têm a opção nas configurações do bucket). Um upload cortado deixa partes que continuam cobradas até serem canceladas. Com o RustFS não há essa configuração documentada: confira a documentação dele. Veja também [mcp.md](mcp.md), "The bucket".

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

O backup antes de cada deploy é automático (próxima seção): não é preciso fazê-lo à mão.

### Backup antes de cada deploy

O serviço `backup-predeploy` roda `/backup-db.sh predeploy` (o mesmo script, a mesma imagem e o mesmo papel só de leitura `backup` do `backup` agendado) a cada deploy e termina (`Exited (0)` é normal). A `api` declara `depends_on: backup-predeploy` com `condition: service_completed_successfully`, e é a `api` que roda as migrações ao subir. Resultado:

- **Backup bom** (`pre-deploy backup: ok` no log do `backup-predeploy`): a `api` sobe e migra; `mcp` e `web` seguem como sempre.
- **Backup ruim** (erro do dump, R2 fora do ar ou com credencial errada, falha na listagem, tempo esgotado, dump muito menor que o anterior): o `backup-predeploy` sai com erro, o Deploy falha com "dependency failed to start" e a `api` **não é recriada nem migra**; a versão que já estava no ar continua atendendo e o banco não é tocado. O log termina em `pre-deploy backup: FAILED` e diz se nenhum dump foi guardado ou se um dump subiu mas não pôde ser validado (listagem ou proteção de tamanho): nesse caso ele **não** vale como ponto de volta. Corrija a causa e faça o Deploy de novo.
- **Só a limpeza dos backups antigos falhou** (um `s3 rm` recusado por bloqueio do bucket, ou "kept ...: the newest dump is under X%"), com o dump deste deploy já enviado, listado e dentro da proteção de tamanho: o deploy **segue**. O log termina em `pre-deploy backup: WARNING: dump stored (<nome>), retention cleanup failed: <motivo>`. Olhe a limpeza antes da próxima execução agendada: o `backup` agendado continua falhando e avisando como antes (dump, envio, listagem e proteção de tamanho continuam barrando o deploy).
- **Ordem:** o `backup-predeploy` precisa do `postgres` saudável e do `backup-role` concluído (é ele que cria o papel `backup`); o Compose cuida disso. O dump é feito com a `api` antiga ainda no ar: não há parada extra por causa do backup.

Decisões e variáveis (todas opcionais, no Environment):

| O que | Comportamento |
|---|---|
| Concorrência com o backup agendado | O `backup-predeploy` é outro contêiner, com o próprio `/tmp`, então **não divide o lock** com o `backup` agendado: se coincidirem, dois dumps correm ao mesmo tempo. É inofensivo (leitura apenas, nomes com data e hora, a limpeza é idempotente). Ele **não espera nem falha** por causa do agendado (06:00 UTC). Dentro do mesmo contêiner o lock continua valendo. |
| Tempo limite | `BACKUP_PREDEPLOY_TIMEOUT` (padrão 900 s). Passado o limite o processo é morto e o backup conta como falho. Aumente se o dump ficar mais lento que isso (veja quanto o `backup` agendado leva no log). |
| Deploy sem mudança | O Compose inicia de novo o `backup-predeploy` (como faz com o `backup-role`), então sai mais um backup, mesmo sem código novo. É só um arquivo a mais; a limpeza por idade (`BACKUP_KEEP_DAYS`, `BACKUP_KEEP_MIN`) continua valendo. Se o EasyPanel nem recriar nada, não há migração e, portanto, não há o que proteger. |
| Dump muito menor que o último bom | A proteção `BACKUP_MIN_SIZE_PERCENT` também vale aqui e **barra o deploy**. O dump barrado **não é apagado** (o bloqueio de 28 dias do bucket não deixa) e ganha um objeto `<nome>.rejected` ao lado, com a data e o motivo; a guarda e a escolha do "anterior" **ignoram dumps com esse marcador** e comparam sempre com o **último dump bom**. Assim repetir o Deploy com o mesmo banco pequeno continua barrado (vale também para o `backup` agendado). Se a queda for esperada e conferida, faça o Deploy com `BACKUP_PREDEPLOY_FORCE=<data de hoje em UTC, AAAA-MM-DD>` (veja "Escapes" abaixo): o dump aceito assim **não** é marcado e passa a ser o novo "último bom". Se o marcador não puder ser gravado, o log avisa (`WARNING: could not write ...rejected`) e a próxima execução poderia aceitar o dump pequeno: confira o banco antes de tentar de novo. A limpeza por idade remove o dump rejeitado junto com o marcador, depois de `BACKUP_KEEP_DAYS`; dumps rejeitados não contam entre os `BACKUP_KEEP_MIN` guardados. |
| Qual dump vale | O `backup-predeploy` julga e informa **o arquivo que ele mesmo enviou** (o nome vem do comando de envio, não da listagem). Se o `backup` agendado (06:00 UTC) gravar um dump mais novo ao mesmo tempo, isso não muda o veredito nem o nome no log (`pre-deploy backup: ok, dump <nome> stored`); a comparação de tamanho é com o último dump bom que vem antes dele (dumps com marcador `.rejected` não contam). |
| Escapes (`BACKUP_PREDEPLOY_FORCE` e `BACKUP_PREDEPLOY_SKIP`) | **Só valem com o valor igual à data de hoje em UTC, no formato `AAAA-MM-DD`** (UTC: depois das 21:00 de Brasília já é o dia seguinte). Qualquer outro valor (`yes`, `force`, uma data de ontem) é **ignorado** e o log diz `escape ignored: value must be today's UTC date`: o backup roda normalmente. Assim uma variável esquecida no Environment não vira atalho permanente. `FORCE` aceita uma vez um dump muito menor que o anterior (log `FORCED by escape (<data>)`). `SKIP` é só para emergência: faz o `backup-predeploy` sair com sucesso **sem backup** (log `SKIPPED by escape (<data>) ... NO fresh backup`), por exemplo com o R2 fora do ar durante um incidente e o último backup diário conferido. Usar qualquer um dos dois manda **ping `/fail`** para a `BACKUP_HEARTBEAT_URL` (se preenchida), para o monitor avisar. **Tire a variável logo depois do deploy.** |
| Monitor de parada | Um deploy normal não manda ping para a `BACKUP_HEARTBEAT_URL`: um ping extra no dia do deploy esconderia um agendamento parado. A falha dele aparece como Deploy falho; o uso de um escape é a única exceção (ping `/fail`, acima). |

Só o Postgres é coberto aqui; o bucket de arquivos continua na cópia diária do `backup-files`. Como a migração é o que muda o banco, o dump anterior ao deploy é o ponto de volta (restauração em "Postgres: restaurar num banco de teste"); voltar o código não desfaz migração.

**Conferir no primeiro deploy com este serviço** (não foi possível subir o Compose num servidor ao escrever isto; os testes cobrem o script e o desenho do compose, não o comportamento do EasyPanel). Antes de tudo: (0) o `timeout -k` existe na imagem fixada do backup: `docker run --rm --entrypoint timeout itbm/postgres-backup-s3:1.4.0 -k 1 1 true` tem de terminar sem erro (o teste local confere as mesmas opções no BusyBox e no GNU `timeout`, não a imagem em si; sem o `timeout`, o `backup-predeploy` nem inicia e o deploy fica barrado). Depois: (1) o `backup-predeploy` aparece em `docker ps -a` com `Exited (0)` e a hora de início igual à do deploy; (2) o arquivo novo `scvc_AAAA-MM-DDTHH:MM:SSZ.sql.gz.enc` está no R2; (3) a `api` só começou depois (compare as horas de início); (4) teste uma vez a falha num deploy sem importância, por exemplo com `BACKUP_S3_SECRET_ACCESS_KEY` errada: o Deploy tem de falhar e a `api` antiga continuar respondendo em `/health`. Se o EasyPanel não iniciar o `backup-predeploy` de novo num deploy com código novo, avise: então o backup por deploy precisa de outro gatilho. (5) Depois de qualquer deploy que tenha usado `BACKUP_PREDEPLOY_SKIP` ou `BACKUP_PREDEPLOY_FORCE`, confira que as duas variáveis foram removidas do Environment.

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

**Desastre (servidor novo, nunca no servidor em uso):** faça o deploy do compose com as mesmas variáveis. A `api` sobe e cria as tabelas vazias pelas migrações: **pare `api`, `mcp` e `web`** logo em seguida. Depois troque o banco vazio pelo backup:

```
read -rs RESTORE_POSTGRES_PASSWORD; export RESTORE_POSTGRES_PASSWORD
docker exec -e RESTORE_POSTGRES_PASSWORD -e CONFIRM_REPLACE=scvc scvc-backup sh /backup-db.sh restore scvc_AAAA-MM-DDTHH:MM:SSZ.sql.gz.enc scvc replace
unset RESTORE_POSTGRES_PASSWORD
```

O `replace` só mexe no `scvc` atual **depois** que o backup inteiro carregou sem erro em `scvc_restoring`. Aí ele renomeia o `scvc` para `scvc_replaced`, o `scvc_restoring` para `scvc` e só então apaga o `scvc_replaced`; se a troca falhar no meio, ele tenta desfazê-la e diz onde está cada cópia. Se sobrar um `scvc_replaced` de uma tentativa anterior, o comando para e explica o que fazer antes de rodar de novo (nunca apaga essa cópia sozinho).

Em seguida, **com `api`, `mcp` e `web` ainda paradas**, restaure os arquivos ("Arquivos: restaurar tudo") e confira que o comando terminou. Só então inicie a `api` (ela aplica as migrações mais novas que o backup, se houver), depois `mcp` e `web`: assim ninguém vê anexos faltando. Não faça a restauração do banco nem a dos arquivos perto das 06:00 e 06:30 UTC (03:00 e 03:30 em Brasília), quando rodam o backup e a cópia agendados: a cópia das 06:30 pode mover para `deleted/` arquivos que ainda não voltaram. Nunca use `replace` no servidor em produção para "voltar no tempo": restaure num banco de teste e decida com calma.

### Arquivos: como funciona

O serviço `backup-files` (imagem `rclone/rclone`) lê o bucket da API (`S3_BUCKET`; por padrão no RustFS, pela rede interna) e todo dia, às `BACKUP_FILES_TIME` (UTC), sincroniza uma cópia criptografada em `files/current/`. Um arquivo que foi apagado ou substituído desde a última cópia não some: a versão antiga é movida para `files/deleted/<data e hora da cópia>/` e fica lá por `BACKUP_FILES_KEEP_DAYS` dias (30). Cada execução deixa um marcador em `files/runs/`. O conteúdo é criptografado pelo `crypt` do rclone (XSalsa20-Poly1305, autenticado; a chave vem da `BACKUP_FILES_ENCRYPTION_PASSPHRASE`); os **nomes** ficam legíveis, com `.bin` no fim. Os nomes são ids gerados pelo sistema (`modulo/<id da empresa>/<id do arquivo>`), sem dados pessoais.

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
- **Segredos:** guarde `CERTIFICATE_KEY`, `AUTH_CODE_SECRET`, a senha do Postgres, a `BACKUP_POSTGRES_PASSWORD`, a `BACKUP_ENCRYPTION_PASSPHRASE` e a `BACKUP_FILES_ENCRYPTION_PASSPHRASE` em um cofre de senhas.
- Reverter o código não desfaz alterações no banco: por isso o `backup-predeploy` faz um backup antes de cada deploy e barra a atualização se ele falhar.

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
- [ ] **Docker Compose 2.23.1 ou mais novo** no servidor (`docker compose version`): os scripts dos backups vão dentro do compose (`configs.content`). Com um mais antigo, `backup`, `backup-role` e `backup-files` não sobem.
- [ ] **Papel `backup`:** o `backup-role` terminou com `Exited (0)` e `docker exec scvc-backup env | grep -c '^POSTGRES_USER=backup$'` responde `1`.
- [ ] **R2 protegido:** as regras de **Bucket lock** (28 dias em `scvc/` e `files/deleted/`) e as de ciclo de vida estão criadas como em "Criar o bucket e o token no R2", nenhuma regra apaga `scvc/` ou `files/current/`, e o token de escrita está **restrito ao IP do servidor**.
- [ ] **Alerta:** os dois monitores de "Alerta de backup parado" estão criados, as URLs estão em `BACKUP_HEARTBEAT_URL` e `BACKUP_FILES_HEARTBEAT_URL`, e cada um recebeu o primeiro ping.
- [ ] **Backup e restauração:** rode o primeiro backup manual (`docker exec scvc-backup sh /backup-db.sh once`), confira o arquivo no R2 e **restaure-o num banco de teste** (seção "Backups"); compare as contagens com o `diff` de lá e só confie no backup depois disso. Rode também a primeira cópia dos arquivos (`docker exec scvc-backup-files sh /backup-files.sh once`) e restaure um arquivo. As duas senhas de criptografia estão no cofre.
- [ ] **`/health` com as 5 raízes ICP-Brasil:** `curl https://api.<domínio>/health` responde `ok` (a API não inicia sem as raízes; confira também que o log da `api` não tem aviso sobre elas).
- [ ] **Chave restrita do RustFS (L-1):** a API começa com a chave de administrador. Ligue o console do RustFS por pouco tempo (`RUSTFS_CONSOLE_ENABLE=true` e um acesso só seu, por exemplo túnel SSH, nunca um domínio público), crie uma chave só para o bucket, troque `S3_ACCESS_KEY_ID`/`S3_SECRET_ACCESS_KEY` no `api`, desligue o console de novo e redeploy. Teste enviando uma foto.
- [ ] **Datas de renovação das raízes ICP-Brasil:** v5 vence em **2029-03-02**; v10 e v11 em **2032-07-01** (v12 em 2037-10-22, v13 em 2045-02-14). Anote no calendário a revisão da pasta `backend/crates/fiscal/certs/icp-brasil/` seis meses antes de cada data.

## Atualizar para uma nova versão

1. Leia o registro de entrega da versão (`docs/delivery/`) e as notas de lançamento.
2. **O backup do Postgres é automático**: o `backup-predeploy` roda a cada deploy e a `api` só sobe se ele terminar bem (veja "Backup antes de cada deploy"). Se quiser um ponto de volta extra antes de um deploy arriscado, `docker exec scvc-backup sh /backup-db.sh once` continua valendo.
3. Antes de versões que o pedem, rode as verificações em produção (por exemplo `docs/ops/weighing-stale-kg.sql` antes da migração que remove as colunas `*_kg`: os dois números têm de ser 0, senão a migração para sem apagar nada). Só importam quando já há dados.
4. No EasyPanel: atualize a branch/tag (ou faça o pull) do serviço Compose e **Deploy**. O build roda no servidor, a API aplica as migrações ao subir e o contêiner antigo cai com `SIGTERM` (até 45 s para terminar as requisições).
5. Confira `/health`, o login e o `mcp` como no primeiro boot. **Confira também que `BACKUP_PREDEPLOY_SKIP` e `BACKUP_PREDEPLOY_FORCE` não estão no Environment** (foram removidos depois de usados) e que o log do `backup-predeploy` deste deploy diz `pre-deploy backup: ok, dump <nome> stored` e não `SKIPPED` nem `FORCED`.
6. Se algo falhar: voltar o código não desfaz migrações; corrija com um novo commit (a regra do projeto é só avançar) ou restaure o backup.

## Segurança em resumo

- Só `web`, `api` e `mcp` (e `s3`, que só aceita requisições assinadas) têm domínio. O Postgres nunca tem porta aberta.
- Os contêineres rodam sem root, com `no-new-privileges` e sem capacidades extras (exceto o Postgres, que usa o usuário da imagem; o RustFS roda como 10001; o `backup` e o `backup-files` rodam como root da imagem e o `backup-role` como o usuário `postgres`, mas sem nenhuma capacidade e com `no-new-privileges`).
- Os backups do Postgres e dos arquivos saem do servidor já criptografados, para um bucket privado do R2 com token restrito a ele e ao IP do servidor. Os backups do banco e as versões antigas dos arquivos ficam bloqueados contra apagar por 28 dias, mesmo para esse token.
- O `backup` lê o banco com o papel só de leitura `backup`; a senha do dono `scvc` só entra na restauração, digitada na hora.
- Nenhum segredo está no repositório: `deploy/env.example` só tem nomes.
