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
| `backup` | backup diário do Postgres, criptografado, para um bucket privado do Cloudflare R2 (imagem `itbm/postgres-backup-s3`; veja "Backups") | não, nenhuma porta; só fala com o `postgres` pela rede interna e com o R2 pela internet |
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
| `BACKUP_KEEP_DAYS` | opcional, `30` (padrão): o `backup` apaga do prefixo os arquivos com mais dias que isso. |
| `BACKUP_S3_PREFIX` | opcional, `scvc` (padrão): a "pasta" dos backups dentro do bucket. |
| `BACKUP_FILES_ENCRYPTION_PASSPHRASE` | `openssl rand -base64 48`, **diferente** da do Postgres. Também vai para o cofre antes do primeiro deploy: sem ela a cópia dos arquivos não serve para nada. |
| `BACKUP_FILES_TIME` | opcional, `06:30` (padrão): hora diária da cópia dos arquivos, em UTC (03:30 em Brasília), no formato `HH:MM`. |
| `BACKUP_FILES_KEEP_DAYS` | opcional, `30` (padrão): por quantos dias um arquivo apagado ou substituído continua no backup. |
| `BACKUP_FILES_S3_PREFIX` | opcional, `files` (padrão): a "pasta" da cópia dos arquivos no bucket. |
| `BACKUP_FILES_SOURCE_ENDPOINT` | opcional, `http://rustfs:9000` (padrão, o RustFS pela rede interna). Com um bucket S3 externo, o mesmo valor de `S3_ENDPOINT`. O bucket e a chave lidos são os da API (`S3_BUCKET`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY`). |
| `BACKUP_STATUS_ACCESS_KEY_ID`, `BACKUP_STATUS_SECRET_ACCESS_KEY` | opcionais (as duas ou nenhuma): um **segundo** token do R2, só **Object Read**, no mesmo bucket de backups. É o único token que o `api` recebe, para mostrar o estado dos backups no painel administrativo; o `api` também recebe `BACKUP_S3_ENDPOINT`, `BACKUP_S3_BUCKET` e os dois prefixos, nunca o token de escrita nem as senhas de criptografia. |
| `BACKUP_POSTGRES_USER`, `BACKUP_POSTGRES_PASSWORD` | opcionais; o padrão é o `scvc` com a `POSTGRES_PASSWORD`. Para usar o papel só de leitura `backup`, veja "Backups". |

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

### Criar o bucket e o token no R2 (uma vez)

1. No painel da Cloudflare: **R2 Object Storage → Create bucket**. Nome, por exemplo, `scvc-backups`; localização automática; classe Standard. **Não** ligue o acesso público (nem `r2.dev`, nem domínio próprio): o bucket fica privado.
2. No bucket: **Settings → Object lifecycle rules → Add rule**, três regras, que são a rede de segurança se a limpeza dos serviços falhar:
   - prefixo `scvc/`: apagar objetos depois de **35 dias** (um pouco mais que `BACKUP_KEEP_DAYS`) e abortar uploads incompletos depois de 1 dia;
   - prefixo `files/deleted/`: apagar objetos depois de **35 dias** (um pouco mais que `BACKUP_FILES_KEEP_DAYS`);
   - prefixo `files/runs/`: apagar objetos depois de **35 dias**.
   **Nunca** crie regra para `files/current/` nem para o bucket inteiro: ali fica a cópia atual dos arquivos, que precisa ficar enquanto o arquivo existir no sistema.
3. **R2 → Manage API tokens → Create API token**: permissão **Object Read & Write**, **Apply to specific buckets only** → `scvc-backups`, sem validade (ou anote a data de renovação). Se quiser, restrinja ao IP do servidor. Copie o **Access Key ID** e o **Secret Access Key** (só aparecem uma vez) e o endpoint S3 da conta, `https://<id da conta>.r2.cloudflarestorage.com`.
   Para o painel administrativo, crie um segundo token igual, mas com permissão **Object Read only**: ele vai em `BACKUP_STATUS_ACCESS_KEY_ID`/`BACKUP_STATUS_SECRET_ACCESS_KEY` e só lista o bucket.
4. Gere as duas senhas de criptografia, uma para o banco e outra para os arquivos (`openssl rand -base64 48` cada), e **guarde-as no cofre de senhas primeiro**. Sem elas nenhum backup pode ser lido, e elas não ficam em nenhum outro lugar além do Environment do EasyPanel.
5. Na aba **Environment** do serviço Compose: `BACKUP_S3_ENDPOINT`, `BACKUP_S3_BUCKET`, `BACKUP_S3_ACCESS_KEY_ID`, `BACKUP_S3_SECRET_ACCESS_KEY`, `BACKUP_ENCRYPTION_PASSPHRASE` e `BACKUP_FILES_ENCRYPTION_PASSPHRASE` (obrigatórias: sem elas o compose não sobe). Opcionais: `BACKUP_SCHEDULE`, `BACKUP_KEEP_DAYS`, `BACKUP_S3_PREFIX` e as `BACKUP_FILES_*`. **Deploy.**

### Postgres: primeiro backup manual

O contêiner se chama `scvc-backup` (confira com `docker ps --format '{{.Names}}'`; o EasyPanel pode ter acrescentado um prefixo). No servidor:

```
docker exec scvc-backup sh backup.sh
```

O log termina em `SQL backup finished`, e o arquivo aparece no bucket como `scvc/scvc_AAAA-MM-DDTHH:MM:SSZ.sql.gz.enc`. Os backups agendados aparecem nos logs do serviço `backup` no EasyPanel. Para listar o que há no bucket pelo servidor:

```
docker exec scvc-backup sh -c 'AWS_ACCESS_KEY_ID=$S3_ACCESS_KEY_ID AWS_SECRET_ACCESS_KEY=$S3_SECRET_ACCESS_KEY AWS_DEFAULT_REGION=auto aws --endpoint-url "$S3_ENDPOINT" s3 ls "s3://$S3_BUCKET/$S3_PREFIX/"'
```

Faça também um backup manual antes de cada deploy com migração.

### Postgres: restaurar num banco de teste

Só confie no backup depois de restaurá-lo. Pelo próprio contêiner `backup` (ele baixa, descriptografa e restaura num banco novo, sem tocar no `scvc`), com o nome de um arquivo da listagem:

```
docker exec -e POSTGRES_DATABASE=scvc_teste -e CREATE_DATABASE=yes -e BACKUP_FILE=scvc/scvc_AAAA-MM-DDTHH:MM:SSZ.sql.gz.enc scvc-backup sh restore.sh
```

Termina em `Database restore completed successfully`. Um erro `unrecognized configuration parameter "transaction_timeout"` no meio é esperado e inofensivo (o `pg_dump` da imagem é da versão 18; o servidor é 16). Confira os dados e apague o banco de teste:

```
docker exec scvc-postgres psql -U scvc -d scvc_teste -c "SELECT count(*) FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog','information_schema')"
docker exec scvc-postgres psql -U scvc -d scvc -c "SELECT count(*) FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog','information_schema')"
docker exec scvc-postgres dropdb -U scvc scvc_teste
```

Os dois números têm de ser iguais. Se o `backup` usa o papel `backup` (abaixo), ele não pode criar bancos: acrescente `-e POSTGRES_USER=scvc -e POSTGRES_PASSWORD="$PG_SENHA"` ao comando de restauração, depois de `read -rs PG_SENHA` (digite a senha do `scvc`, assim ela não fica no histórico).

**Sem o servidor** (por exemplo, num computador seu): baixe o arquivo no painel do R2 (bucket → objeto → Download), descriptografe e descompacte com o `openssl` (1.1.1 ou mais novo; ele pede a senha da criptografia):

```
openssl enc -aes-256-cbc -d -pbkdf2 -iter 100000 -in scvc_AAAA-MM-DDTHH:MM:SSZ.sql.gz.enc -out scvc.sql.gz
gunzip scvc.sql.gz
```

O `scvc.sql` resultante é um dump em SQL puro, **com dados pessoais em claro**: restaure-o com `psql -d <banco vazio> -f scvc.sql` (psql 16.10 ou mais novo) e apague o arquivo depois. Com a senha errada o `openssl` quase sempre para com `bad decrypt`; se passar, o `gunzip` acusa (`not in gzip format`).

**Desastre (servidor novo):** suba o compose com as mesmas variáveis, pare `api`, `mcp` e `web`, restaure com o comando de teste acima trocando `POSTGRES_DATABASE=scvc_teste` por `POSTGRES_DATABASE=scvc` (o banco ainda vazio, sem `CREATE_DATABASE`) e só então inicie a `api`.

### Arquivos: como funciona

O serviço `backup-files` (imagem `rclone/rclone`) lê o bucket da API (`S3_BUCKET`; por padrão no RustFS, pela rede interna) e todo dia, às `BACKUP_FILES_TIME` (UTC), sincroniza uma cópia criptografada em `files/current/`. Um arquivo que foi apagado ou substituído desde a última cópia não some: a versão antiga é movida para `files/deleted/<data e hora da cópia>/` e fica lá por `BACKUP_FILES_KEEP_DAYS` dias (30). Cada execução deixa um marcador em `files/runs/`. O conteúdo é criptografado pelo `crypt` do rclone (XSalsa20-Poly1305, autenticado; a chave vem da `BACKUP_FILES_ENCRYPTION_PASSPHRASE`); os **nomes** ficam legíveis, com `.bin` no fim. Os nomes são ids gerados pelo sistema (`modulo/<id da empresa>/<id do arquivo>`), sem dados pessoais.

Se o bucket de origem aparecer vazio enquanto a cópia não está vazia (RustFS sem o volume, chave errada), o `backup-files` não mexe em nada e grava `files/runs/<data>.failed`.

### Arquivos: primeira cópia manual

O contêiner se chama `scvc-backup-files` (confira com `docker ps --format '{{.Names}}'`). No servidor:

```
docker exec scvc-backup-files sh /backup-files.sh once
```

Termina em `files backup <data>: ok` (ou `failed`, com o erro do rclone antes). A primeira cópia envia tudo e pode demorar; as seguintes só enviam o que mudou. Os logs das cópias agendadas aparecem no serviço `backup-files` do EasyPanel. Para ver o que foi copiado:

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

Com o RustFS (ou o bucket externo) no ar e o bucket já criado, e de preferência com a `api` parada:

```
docker exec scvc-backup-files sh /backup-files.sh rclone copy enc:current "source:<S3_BUCKET>" -v --stats 30s
```

`copy` só acrescenta e sobrescreve, nunca apaga nada do bucket de destino. Para voltar ao estado de um dia anterior, copie depois por cima a pasta `enc:deleted/<data>` das cópias seguintes àquele dia, da mais nova para a mais antiga. Inicie a `api` e confira alguns arquivos na tela.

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

Os arquivos saem em claro em `./arquivos` (contêm fotos e documentos de clientes): apague-os quando terminar. Senha errada dá `failed to authenticate decrypted block - bad password?`.

### Organização do bucket de backups

Tudo em UTC. Os nomes são previsíveis, para que o painel administrativo mostre o estado dos backups só listando o bucket com o token **somente leitura** (`BACKUP_STATUS_*`), sem baixar nem descriptografar nada:

| Caminho | O que é |
|---|---|
| `scvc/scvc_AAAA-MM-DDTHH:MM:SSZ.sql.gz.enc` | um backup do Postgres (a hora é o início do `pg_dump`). O mais recente é o último em ordem alfabética; o tamanho é o do arquivo criptografado. Só existe se o backup terminou: o envio é a última etapa. |
| `files/current/<chave>.bin` | a cópia atual de cada arquivo do bucket da API, com a mesma chave. |
| `files/deleted/AAAA-MM-DDTHHMMSSZ/<chave>.bin` | as versões apagadas ou substituídas encontradas na cópia que começou nessa hora; a pasta some depois de `BACKUP_FILES_KEEP_DAYS` dias. |
| `files/runs/AAAA-MM-DDTHHMMSSZ.ok` ou `.failed` | uma por execução da cópia de arquivos (hora de início), com o texto `started=`, `finished=` e `status=`. A última `.ok` é a última cópia boa. |

Prefixos diferentes de `scvc` e `files` mudam só a primeira parte (`BACKUP_S3_PREFIX`, `BACKUP_FILES_S3_PREFIX`). Sinal de alerta para o painel: nenhum `scvc/…` ou `files/runs/….ok` nas últimas 26 horas, ou um `.failed` mais novo que o último `.ok`.

### Postgres: papel só de leitura para o backup (opcional, recomendado)

Por padrão o `backup` entra como `scvc`, o dono do banco. Para que uma senha vazada do `backup` não permita escrever, crie uma vez um papel só de leitura (no console do serviço `postgres` do EasyPanel ou com `docker exec -it scvc-postgres psql -U scvc -d scvc`):

```
CREATE ROLE backup LOGIN PASSWORD '<senha gerada com: openssl rand -hex 24>';
GRANT pg_read_all_data TO backup;
ALTER ROLE backup SET default_transaction_read_only = on;
```

Guarde a senha no cofre, defina `BACKUP_POSTGRES_USER=backup` e `BACKUP_POSTGRES_PASSWORD=<a senha>` no Environment, faça o deploy e rode o backup manual de novo para confirmar. Se um dia o `pg_dump` falhar com um erro de "row-level security", rode `ALTER ROLE backup BYPASSRLS;` como `scvc`.

### Outros backups

- **RustFS:** o `backup-files` já copia o bucket para o R2 todo dia. Uma cópia extra do volume, se quiser: o volume `rustfsdata` guarda as fotos e exportações. Copie-o fora do servidor, de preferência com o `rustfs` parado: `docker run --rm -v <volume>:/data -v $PWD:/backup busybox tar czf /backup/rustfs-$(date +%F).tgz -C /data .`; ou copie o bucket com `rclone sync rustfs:<bucket> <outro-destino>` (mais seguro com o sistema no ar). Teste a restauração em outro volume.
- **S3 externo:** ligue o versionamento ou a replicação do provedor, se o plano oferecer; a API só apaga arquivos de empresas removidas.
- **Segredos:** guarde `CERTIFICATE_KEY`, `AUTH_CODE_SECRET`, a senha do Postgres, a `BACKUP_ENCRYPTION_PASSPHRASE` e a `BACKUP_FILES_ENCRYPTION_PASSPHRASE` em um cofre de senhas.
- Reverter o código não desfaz alterações no banco: antes de um deploy com migração, faça o backup.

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
- [ ] **Segredos em cofre:** `CERTIFICATE_KEY`, `AUTH_CODE_SECRET`, `MCP_INTROSPECTION_SECRET`, `BACKUP_ENCRYPTION_PASSPHRASE`, `BACKUP_FILES_ENCRYPTION_PASSPHRASE`, as senhas do Postgres, do `leitura` (e do `backup`, se criado) e as chaves do RustFS, do R2, do Resend e da Evolution estão no cofre de senhas, fora do servidor.
- [ ] **Backup e restauração:** rode o primeiro backup manual (`docker exec scvc-backup sh backup.sh`), confira o arquivo no R2 e **restaure-o num banco de teste** (seção "Backups"); só confie no backup depois disso. Rode também a primeira cópia dos arquivos (`docker exec scvc-backup-files sh /backup-files.sh once`) e restaure um arquivo. As duas senhas de criptografia estão no cofre.
- [ ] **`/health` com as 5 raízes ICP-Brasil:** `curl https://api.<domínio>/health` responde `ok` (a API não inicia sem as raízes; confira também que o log da `api` não tem aviso sobre elas).
- [ ] **Chave restrita do RustFS (L-1):** a API começa com a chave de administrador. Ligue o console do RustFS por pouco tempo (`RUSTFS_CONSOLE_ENABLE=true` e um acesso só seu, por exemplo túnel SSH, nunca um domínio público), crie uma chave só para o bucket, troque `S3_ACCESS_KEY_ID`/`S3_SECRET_ACCESS_KEY` no `api`, desligue o console de novo e redeploy. Teste enviando uma foto.
- [ ] **Datas de renovação das raízes ICP-Brasil:** v5 vence em **2029-03-02**; v10 e v11 em **2032-07-01** (v12 em 2037-10-22, v13 em 2045-02-14). Anote no calendário a revisão da pasta `backend/crates/fiscal/certs/icp-brasil/` seis meses antes de cada data.

## Atualizar para uma nova versão

1. Leia o registro de entrega da versão (`docs/delivery/`) e as notas de lançamento.
2. **Faça o backup do Postgres** (`docker exec scvc-backup sh backup.sh`).
3. Antes de versões que o pedem, rode as verificações em produção (por exemplo `docs/ops/weighing-stale-kg.sql` antes da migração que remove as colunas `*_kg`: os dois números têm de ser 0, senão a migração para sem apagar nada). Só importam quando já há dados.
4. No EasyPanel: atualize a branch/tag (ou faça o pull) do serviço Compose e **Deploy**. O build roda no servidor, a API aplica as migrações ao subir e o contêiner antigo cai com `SIGTERM` (até 45 s para terminar as requisições).
5. Confira `/health`, o login e o `mcp` como no primeiro boot.
6. Se algo falhar: voltar o código não desfaz migrações; corrija com um novo commit (a regra do projeto é só avançar) ou restaure o backup.

## Segurança em resumo

- Só `web`, `api` e `mcp` (e `s3`, que só aceita requisições assinadas) têm domínio. O Postgres nunca tem porta aberta.
- Os contêineres rodam sem root, com `no-new-privileges` e sem capacidades extras (exceto o Postgres, que usa o usuário da imagem; o RustFS roda como 10001; o `backup` e o `backup-files` rodam como root da imagem, mas sem nenhuma capacidade e com `no-new-privileges`).
- Os backups do Postgres e dos arquivos saem do servidor já criptografados, para um bucket privado do R2 com token restrito a ele.
- Nenhum segredo está no repositório: `deploy/env.example` só tem nomes.
