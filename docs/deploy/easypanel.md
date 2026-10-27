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
| `minio` + `minio-setup` | armazenamento S3 próprio, só com `COMPOSE_PROFILES=minio` | só a porta 9000, em um domínio HTTPS (veja "Armazenamento") |

Nenhuma porta é publicada no host: o proxy do EasyPanel (Traefik) encontra os serviços pelo nome e cuida do HTTPS.

## Antes de começar (bloqueios)

1. **Certificados da ICP-Brasil.** A API em produção **não inicia** sem pelo menos um `*.pem` em `backend/crates/fiscal/certs/icp-brasil/` (hoje só existe o `README.md` dessa pasta). Baixe o pacote oficial do ITI, converta, confira as impressões digitais e faça o commit, seguindo o `README.md` da pasta, antes do primeiro deploy.
2. **Repositório privado.** O EasyPanel precisa ler o repositório: ao criar o serviço com origem Git, ele mostra uma chave de deploy (SSH); cadastre-a em GitHub → Settings → Deploy keys do repositório (somente leitura).
3. **Domínios.** Três nomes apontando (registro A) para o IP do servidor: `app.<domínio>`, `api.<domínio>`, `mcp.<domínio>`.
4. **E-mail (Resend).** Crie a conta em resend.com, adicione o domínio de envio em **Domains** e crie os registros DNS que ele mostrar (SPF e DKIM; opcionalmente DMARC) no provedor do seu domínio. Espere o domínio ficar **Verified**: sem isso o Resend recusa o envio. Depois crie uma chave em **API Keys** (permissão de envio) e guarde-a: ela é o `SMTP_PASSWORD`. O `SMTP_FROM` é um endereço desse domínio verificado (por exemplo `SCVC Sistemas <nao-responda@seudominio.com.br>`).
5. **WhatsApp (Evolution API).** A Evolution API pode ser outro serviço do EasyPanel (há um template no catálogo): instale-o em seu próprio projeto ou serviço, com um domínio próprio em HTTPS (por exemplo `evolution.<domínio>`). Abra o painel dele, crie uma instância e conecte-a ao WhatsApp lendo o **QR code** com o celular do número que vai enviar as mensagens. Anote o nome da instância e o **token da instância**; a chave global (`AUTHENTICATION_API_KEY` do serviço) nunca vai para este sistema. Se o celular desconectar, a instância precisa ler o QR code de novo.

## Passo a passo

1. No EasyPanel: **Create Project** (por exemplo `scvc`).
2. **+ Service → Compose.** Origem **Git**: o repositório, a branch de produção e o caminho do arquivo `deploy/docker-compose.yml`. (Se a sua versão do EasyPanel só aceitar colar o YAML, o `build:` não funciona sem o código: use a alternativa de serviços App, abaixo.)
3. Aba **Environment**: cole os nomes de `deploy/env.example` e preencha (tabela a seguir).
4. **Domains** (na aba do serviço Compose, um por serviço): `app.<domínio>` → `web`, porta 3000; `api.<domínio>` → `api`, porta 8080; `mcp.<domínio>` → `mcp`, porta 8081. HTTPS ligado nos três (Let's Encrypt do EasyPanel).
5. **Deploy.** A ordem é automática: `postgres` saudável → `api` (roda as migrações ao iniciar) saudável → `mcp` e `web`.
6. Confira o primeiro boot (abaixo).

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
| `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY_ID`, `S3_SECRET_ACCESS_KEY` | veja "Armazenamento" |
| `TRUSTED_PROXY_HOPS` | `1` (padrão): só o Traefik do EasyPanel está na frente. |
| `CLIENT_IP_HEADER`, `CLOUDFLARE_IP_RANGES` | só se o Cloudflare estiver na frente (nuvem laranja): `CLIENT_IP_HEADER=cf-connecting-ip` e as faixas publicadas em cloudflare.com/ips, separadas por vírgula. |

Para gerar um valor: `openssl rand -base64 48` em qualquer terminal (inclusive o console do EasyPanel). Para a `MCP_INTROSPECTION_SECRET`, a mínima é 32 caracteres. Se faltar uma variável obrigatória, o compose (ou a API) para dizendo qual.

## Armazenamento (S3)

A API guarda fotos, vídeos de tarefas e os arquivos de exportação em um bucket S3. Em produção o `S3_ENDPOINT` **precisa ser `https://`**: um MinIO acessado por `http://minio:9000` na rede interna é recusado. Escolha uma opção:

- **S3 externo** (AWS S3, Cloudflare R2, Backblaze B2...): crie um bucket privado e uma chave só para ele, preencha as cinco variáveis `S3_*`. Crie a regra de ciclo de vida que **cancela uploads multipart incompletos após 1 dia** (veja [mcp.md](mcp.md), "The bucket").
- **MinIO no próprio compose:** defina `COMPOSE_PROFILES=minio`, `MINIO_ROOT_USER`, `MINIO_ROOT_PASSWORD` (`openssl rand -hex 24`), e escolha `S3_BUCKET`, `S3_ACCESS_KEY_ID` (um nome) e `S3_SECRET_ACCESS_KEY` (`openssl rand -hex 24`); `S3_REGION=us-east-1`. Crie um quarto domínio, `s3.<domínio>` → serviço `minio`, porta 9000, com HTTPS, e use `S3_ENDPOINT=https://s3.<domínio>`. O serviço `minio-setup` cria o bucket e a chave do app uma vez. O bucket não é público, mas a API do S3 fica acessível pela internet (protegida pelas chaves): prefira a opção externa se puder. O volume `miniodata` precisa de backup (abaixo). Fixe uma versão da imagem `minio/minio` depois do primeiro deploy.

## Primeiro boot

- Em **Logs** da `api`: as migrações rodam na subida e o log termina com o servidor escutando. Se parar com "ICP-Brasil", veja "Antes de começar".
- `curl https://api.<domínio>/health` → `{"data":{"status":"ok"}}`.
- `curl https://mcp.<domínio>/.well-known/oauth-protected-resource` → JSON com `resource` igual a `MCP_PUBLIC_URL`.
- Abra `https://app.<domínio>` e crie o primeiro cadastro.
- **Migração do e-mail (#46):** o usuário do banco que roda as migrações precisa de `SELECT` em `audit.change_records`, senão todos os e-mails existentes ficam "não comprovados". Neste compose o usuário é `scvc`, dono do banco, então já tem esse acesso; só importa se você trocar por um usuário restrito.

## Ajustes no proxy do EasyPanel (confira)

O compose não consegue configurar estes pontos; são do Traefik do EasyPanel:

1. **Bloquear `POST /oauth/introspect` no domínio público da API.** Só o `mcp` o chama, por dentro. A API já limita tentativas com segredo errado, mas bloquear evita gastar esse limite. Se o EasyPanel não oferecer regra por caminho, aceite o risco residual (documentado em [mcp.md](mcp.md)) ou use um roteador Traefik próprio.
2. **`idleConnTimeout` do Traefik abaixo de 10 s** (por exemplo 5 s) nas conexões para a API; o padrão (90 s) pode causar 502 intermitentes (`backend/app/docs/startup.md`).
3. **Upload lento** (`POST /observations/{id}/attachments`): limite de tempo do corpo da requisição e taxa mínima, para um cliente lento não segurar um slot por 10 minutos.
4. **Uma instância de cada serviço.** Não aumente as réplicas (os limites de taxa são em memória).

## Backups

- **Postgres** (o mais importante). Backup diário do banco, com cópia fora do servidor:
  `docker exec $(docker ps -qf name=postgres) pg_dump -U scvc -Fc scvc > scvc-$(date +%F).dump`
  (ou o agendamento de backup do EasyPanel, se houver para o seu serviço). Teste a restauração em um banco à parte: `pg_restore -U scvc -d scvc_teste scvc-AAAA-MM-DD.dump`. O volume `pgdata` é a única cópia dos dados.
- **MinIO** (se usar): copie o volume `miniodata` ou use `mc mirror` para outro bucket.
- **Segredos:** guarde `CERTIFICATE_KEY`, `AUTH_CODE_SECRET` e a senha do Postgres em um cofre de senhas.
- Reverter o código não desfaz alterações no banco: antes de um deploy com migração, faça o backup.

## Console do banco (psql, somente leitura)

No EasyPanel: serviço `postgres` → **Console** (ou, no terminal do servidor, `docker exec -it <contêiner postgres> sh`). Depois:

```
PGOPTIONS='-c default_transaction_read_only=on' psql -U scvc -d scvc
```

Com `PGOPTIONS` assim, a sessão recusa qualquer escrita. Para rodar um arquivo: `PGOPTIONS='-c default_transaction_read_only=on' psql -U scvc -d scvc -f arquivo.sql`. Os scripts de `docs/ops/` (`farm-grain-merchant-records.sql`, `weighing-stale-kg.sql`) só têm `SELECT`; cole o conteúdo no console ou envie o arquivo. Nunca rode `UPDATE`, `DELETE` ou `DROP` à mão em produção.

## Atualizar para uma nova versão

1. Leia o registro de entrega da versão (`docs/delivery/`) e as notas de lançamento.
2. **Faça o backup do Postgres.**
3. Antes de versões que o pedem, rode as verificações em produção (por exemplo `docs/ops/weighing-stale-kg.sql` antes da migração que remove as colunas `*_kg`: os dois números têm de ser 0, senão a migração para sem apagar nada). Só importam quando já há dados.
4. No EasyPanel: atualize a branch/tag (ou faça o pull) do serviço Compose e **Deploy**. O build roda no servidor, a API aplica as migrações ao subir e o contêiner antigo cai com `SIGTERM` (até 45 s para terminar as requisições).
5. Confira `/health`, o login e o `mcp` como no primeiro boot.
6. Se algo falhar: voltar o código não desfaz migrações; corrija com um novo commit (a regra do projeto é só avançar) ou restaure o backup.

## Segurança em resumo

- Só `web`, `api` e `mcp` (e, opcionalmente, o `s3`) têm domínio. O Postgres nunca tem porta aberta.
- Os contêineres rodam sem root, com `no-new-privileges` e sem capacidades extras (exceto o Postgres e o MinIO, que usam o usuário da imagem).
- Nenhum segredo está no repositório: `deploy/env.example` só tem nomes.
