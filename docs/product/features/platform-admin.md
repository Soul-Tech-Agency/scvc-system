# Platform admin (área administrativa da plataforma)

**Status:** draft, picked up 2026-11-04; proposal not approved, blocked by the questions below · **Backlog:** #23 · **Modules:** `party`, `auth`, `audit`, `notification`, `shared_kernel`, `app`; new: a support module (requests and replies) and a platform module (backup status), names left to the architect; `deploy/` (backup services) · **Company kinds:** above companies (no active company)

Pending items this resolves: [party, Pending 1 (document dispute)](../../../backend/crates/party/CLAUDE.md#pending-do-not-implement-until-defined), [auth, Pending 1 (account recovery)](../../../backend/crates/auth/CLAUDE.md#pending-do-not-implement-until-defined), [audit, Pending 1 (records without a company)](../../../backend/crates/audit/CLAUDE.md#pending-do-not-implement-until-defined).

## History

| Date | What |
|---|---|
| earlier | Proposed for three support needs (account recovery, records without a company, document dispute); postponed by the user: "Por enquanto não quero pensar sobre uma página somente de recuperação de conta mas num futuro próximo, vamos fazer." |
| 2026-11-04 | Picked up by the user: "eu quero que haja uma parte 'administrativa' da aplicação, onde eu consiga fazer atendimento com os donos das companhias, que eu consiga configurar serviços de backup do banco de dados, imagens, etc". Same day, decided: the general backup goes to Cloudflare R2, encrypted, by a `backup` service in the production compose (branch `build/deploy-backup-r2`, in progress, configured by `BACKUP_*` env vars in EasyPanel); **no per-company backup** ("não precisa ter essa opção de backup individual na companhia"). |

## Problem

Nothing sits above a company: every user acts inside a company, as its owner or a member. The platform's owner (the user) has no screen of his own:

| Need | Who has it | Today |
|---|---|---|
| Talk to the companies' owners: answer questions, see who they are and how they use the system | the platform owner | only outside the system (his own WhatsApp), without knowing which companies exist except through `psql` |
| Know that the database and the files are backed up, and act when a backup fails | the platform owner | env vars in EasyPanel and `docker exec` in the console; nobody is warned when a backup stops |
| Give an account back to a user who lost both e-mail and phone | a locked-out user | no way back |
| Free a CNPJ or CPF registered by someone else | its real owner | no way |
| Investigate sign-up and login problems (records without a company) | the platform owner | not exposed |

## Personas

- **Platform admin** (the user himself; later, maybe one or two support people): runs the platform, answers owners, watches backups. Not a member of the companies he serves.
- **Company owner** (`Role::Owner`): needs help and a channel that keeps history.

## Design options and recommendations

Nothing below is decided. Each topic lists the options, the trade-offs, and a recommendation; the questions to the user are at the end.

### 1. Who is an admin, and how they sign in

| Option | How | For | Against |
|---|---|---|---|
| **A. A list in `party`, granted in the console** | `party.platform_admins` (`user_id`, `granted_at`, `reason`, `revoked_at`); `grant-admin` / `revoke-admin` commands of the binary, run in the EasyPanel console, like `requeue-failed`; no API route grants admin | history and audit of grants; revoking is immediate; no API flaw can create an admin | a console step per admin (rare) |
| B. E-mails in an env var (`PLATFORM_ADMIN_EMAILS`) | the middleware compares the session's e-mail | simplest | a redeploy per change; no history; an e-mail change by the user silently moves the power |
| C. A separate admin app with its own login | own users and passwords | strongest isolation | much more work; a second auth system to secure |

**Second factor.** Login today is a code by e-mail or WhatsApp: one factor (possession of a contact). An admin reaches every company's directory, the owners' contacts and, if Q3 allows it, company data; a stolen e-mail would be enough. Options: (a) nothing extra; (b) the admin area accepts only a session younger than 12 hours; (c) **an authenticator app (TOTP) required to enter `/admin`**, set up once in the console with the grant, asked again every 12 hours; (d) a second code on the other channel (e-mail + WhatsApp). (d) reuses what exists but depends on the Evolution instance staying connected; (c) doesn't depend on any provider.

**Where.** Same web app under `/admin` and same API under `/admin/*`, or a subdomain `admin.<domínio>`. A subdomain alone adds little (same API, same cookie domain rules) and one more DNS name and route; it can come later.

**Separation from company data.** The admin is not a member of the companies. `CallerKind::Admin(user_id)` exists only on `/admin/*` routes, built by the middleware when the session's user is an active admin with a fresh second factor; anyone else gets 404 (the area isn't revealed). `X-Company-Id` is ignored there; no `Actor` is ever built from the admin area, so no company usecase can run as admin. The admin keeps his normal access to his own companies, as any user.

**Recommendation:** A + (c) TOTP + `/admin` in the same app.

### 2. "Atendimento com os donos"

What it can mean, smallest first:

| Piece | What | Notes |
|---|---|---|
| **Directory** | list of companies: name, document, kind, created at, status (active, purge scheduled, removed), owners (name, e-mail, phone), number of members, last activity (date of the last request), assistant enabled or not | no business data; the owner's contacts let the admin call or message him at once |
| **"Falar com o suporte"** | a link in the app's help menu to the platform's WhatsApp (`wa.me`) and e-mail | almost free; no history in the system |
| **Support requests (chamados)** | an owner opens a request (subject, message, the active company attached automatically); the admin answers in `/admin`; statuses `Aberto`, `Aguardando você`, `Resolvido`; the owner sees his requests and replies | history in the system; tied to the company; audited |
| Notifications | new request → e-mail and WhatsApp to the admins; admin reply → e-mail and WhatsApp to the requester, with a link (no message content in WhatsApp, only "Você tem uma resposta do suporte") | existing `notification` module (Resend, Evolution) |
| Attachments (screenshots) | photos in requests, through the kernel's file storage | later slice |
| External helpdesk (Chatwoot) | a Chatwoot service in EasyPanel, connected to the same Evolution instance | no build for chat; but another login, data outside the system, no link to the company; another service to secure and back up |

**Seeing a company's data to help (support access).**

| Option | How | LGPD |
|---|---|---|
| **a. Never** | the admin sees only the directory and the requests; the owner describes the problem or shares his screen in a call | the platform stays a pure operator (processor) of the company's data; nothing to add to the terms |
| b. Read-only access granted by the owner | on a request, the owner clicks "Liberar acesso do suporte" for 24 hours (revocable); the admin then reads the company's screens read-only; every read is in the company's audit with actor `Admin`; owners are notified when it starts; never HR (`staff`, the time clock), partners' payment accounts, certificates, or integration keys; never a write | the owner (controller) instructs the operator, documented by the grant; needs a clause in the terms of use and the privacy notice; employees' data excluded because the owner's instruction doesn't make reading it necessary |
| c. Always, audited | admin reads any company | the operator reading without the controller's instruction: hard to justify; rejected |

Option (b) contradicts "What admins never do" in the earlier proposal (no reading business data, no "entrar como o cliente"); it is a new decision for the user, not a change by the PO. It is also the most work: every company read usecase would need an admin read path, or a special read-only `Actor` scoped to the grant, which the architect has to design (ADR).

**Recommendation:** directory + "Falar com o suporte" link first, support requests with notifications next, only owners open requests at first (it is what was asked; members later). Support access: (a) now; (b) as its own later slice, only if the user wants it, with the terms updated first.

### 3. Backups in the admin area

**What exists (2026-11-04, `build/deploy-backup-r2`, not merged):** a `backup` service (`itbm/postgres-backup-s3`, pinned) runs `pg_dump` daily at 03:00 Brasília, encrypts with OpenSSL AES-256 (passphrase `BACKUP_ENCRYPTION_PASSPHRASE`), uploads to a private R2 bucket under `scvc/`, deletes copies older than 30 days; restore by `restore.sh` in the container; the runbook is in `docs/deploy/easypanel.md`. No health endpoint, no hooks, no alert when it fails.

**What the backups must cover:**

| Data | Where today | Covered by |
|---|---|---|
| Everything in Postgres, NF-e XML and DANFE included (`fiscal` keeps notes' files in the database) | volume `pgdata` | the `backup` service |
| Photos and videos (`tasks`), signed contracts (`finance`, #68), laudos (#30) | RustFS bucket (`<module>/<company_id>/<file_id>`) | **nothing yet** (runbook only: `rclone sync` by hand) |
| Companies' export .zip (`company-exports/`) | same bucket | not needed: regenerated on demand, and it is a whole company's data |
| Secrets (`CERTIFICATE_KEY`, `AUTH_CODE_SECRET`, the backup passphrase...) | EasyPanel env | the operator's password vault (checklist) |

**What moves to the screen:**

| Option | Screen shows | Screen changes | Engine | Secrets |
|---|---|---|---|---|
| **A. Status on screen, config stays in EasyPanel** | per backup (database, files): last copy date, size, number of copies kept, destination (bucket and prefix, never keys), "atrasado" when the last copy is older than 26 hours; the restore tests recorded | records a restore test (date, who, result, notes) | unchanged compose services | stay only in EasyPanel env; the API gets a **separate read-only R2 token** (list only) to read the bucket's listing |
| B. Schedule and retention editable on screen | same | schedule, retention, "Fazer backup agora" | the backup moves into the app (a job in `app` running `pg_dump`) or the compose service reads its config from the API | credentials still in env |
| C. Everything on screen | same | destination, credentials, passphrase, schedule | in the app | in the database, encrypted with a key in env |

- C is circular: the passphrase stored in the database ends up inside the backup it protects, and an admin session compromise exposes every copy. B throws away the compose service being built and gives the API the power to dump the whole database. A keeps the service, needs no new power in the API beyond listing a bucket, and works even when the API is down (the copies are the source of truth).
- "Fazer backup agora": with A the API can't run `docker exec`; the screen shows the console command instead (`docker exec scvc-backup sh backup.sh`). A trigger from the screen would need the backup service to watch a flag, which the chosen image doesn't do.
- Restore is never a button: it stays a console runbook (restore into `scvc_teste`, check, drop). The screen only records that it was done, and warns when the last recorded test is older than 90 days.
- Alert: a daily job notifies the admins (e-mail and WhatsApp) when a backup is late, at most once a day while it stays late.

**Files (photos, videos, contracts):**

| Option | How | For | Against |
|---|---|---|---|
| **a. A second compose service copying RustFS to R2** | `rclone sync` with a `crypt` remote (encrypted names and content) daily, to the same R2 bucket under another prefix, excluding `company-exports/`; deleted files kept 30 days (`--backup-dir` by date) | same pattern as the database backup; RustFS stays the live store | one more service and passphrase |
| b. Move the live file storage to R2 | `S3_*` pointing at R2 (already supported: R2 answers 404 like the code expects) | no copy job; R2 is durable | not a backup: a deletion or a bug deletes the only copy, unless R2 versioning is added; files move out of the server |
| c. Nothing for now | runbook only | no work | photos and contracts lost if the server's disk is |

**LGPD for backups (both options).** After a company purge, its data still exists in the encrypted copies until they expire (30 days). This has to be stated in the privacy notice and the terms ("os backups são apagados em até 30 dias"). Copies are in Cloudflare's infrastructure (international transfer under art. 33): the user already chose R2 for the database; the files option extends the same transfer to photos and contracts.

**Recommendation:** A for the screen; (a) for files, done as deploy work now, next to the database backup, without waiting for the admin area. No per-company backup (decided).

### 4. Other admin capabilities ("etc"): out of slice 1

Typical for this SaaS; none is planned unless the user asks:

| Capability | What |
|---|---|
| Suspend / reactivate a company | block access (non-payment, abuse) without deleting data; needs rules on notices and the export |
| Plans, billing, and usage | plans, limits, invoices; usage per company (storage by prefix, NF-e issued, active members) |
| System health | `/health`, outbox backlog and failed events (`requeue-failed` from the screen), job runs, certificate roots' expiry, Evolution instance connected or not |
| Feature flags per company | turn modules on for pilot companies |
| Announcements | a banner or notice to every owner (maintenance, news) |
| Account recovery, records without a company, document dispute | from the earlier proposal; kept below as slices |

## Slices

| Slice | Delivers | Needs |
|---|---|---|
| D (deploy, now) | the files' backup service (option a), status visible in R2; independent of the admin area | user's answer to Q5 |
| **1** | admin access (console grant, TOTP, `/admin`), the directory of companies and owners (read-only), the backup panel (status from R2, late alert, restore tests recorded), and a "Falar com o suporte" link in the app | Q1, Q4, Q6 |
| 2 | support requests: owners open, admin replies, notifications | Q2 |
| 3 | account recovery and the records without a company (earlier slices 1 and 2) | earlier questions 3 and 4 |
| 4 | document dispute (earlier slice 3) | earlier questions 5 to 7 |
| 5 | support access granted by the owner, read-only, if Q3 says so | Q3 (b); an ADR; terms updated |
| later | the "etc" list | the user asks |

## User stories

- As the platform admin, I want to enter an admin area that only listed admins with a second factor reach, so that a stolen e-mail isn't enough to see every company.
- As the platform admin, I want to list the companies and their owners with their contacts and status, so that I can call or message an owner and know who uses the system.
- As the platform admin, I want to see when the last database and files backups happened, and be warned when one is late, so that I don't discover a broken backup on the day I need it.
- As the platform admin, I want to record each restore test, so that I know the backups really restore.
- As a company owner, I want to open a support request inside the system and get the answer by e-mail or WhatsApp, so that I don't lose the conversation.
- As the platform admin, I want to answer the requests in one list, by status, so that no owner is left without an answer.
- As a support agent, I want to restore a user's access after checking their identity document, so that someone who lost both their e-mail and their phone can log in again.
- As a support agent, I want to see the records without a company, so that I can find out why someone can't sign up or log in.
- As a support agent, I want to give a company to the real owner of its CNPJ, or free the CNPJ, so that a document registered by someone else can be used by its owner.
- As the system's operator, I want admins granted only in the server's console, so that no flaw in the API can create one.
- As a company owner, I want to see in my audit what support did in my company, so that I can trust the platform.

## Acceptance criteria (draft, after approval; written for the recommended options)

Rules will live in `party` (admins, directory), `auth` (second factor), `audit` (actor `Admin`), `notification` (support and backup notices), and the new modules' docs once approved; until then they point to this spec.

### Slice 1: access, directory, backups

- **AC-1** Given a user who isn't an active admin, when they call any `/admin/*` route or open `/admin`, then 404 (the screen shows "Página não encontrada").
- **AC-2** Given the operator runs `grant-admin --email ana@example.com --reason "..."` in the console, then the command prints the TOTP setup (secret and QR as text) once, a change record by `System` exists, and Ana's next request to `/admin/*` asks for the authenticator code. After `revoke-admin`, her next admin request gets 404.
- **AC-3** Given an admin whose second factor was confirmed more than 12 hours ago, when they open `/admin`, then they are asked "Digite o código do seu aplicativo autenticador." again; a wrong code answers "Código inválido." and counts toward the existing caps of wrong tries.
- **AC-4** No API route creates or revokes an admin, or resets an admin's TOTP.
- **AC-5** Given an active admin, when they call a company route with `X-Company-Id` of a company they aren't a member of, then 404 as for any user (the admin area gives no company access).
- **AC-6** Given companies A (active, farm) and B (purge scheduled), when the admin opens "Companhias", then both appear with name, document, kind ("Fazenda", "Cerealista"), status ("Ativa", "Exclusão agendada", "Removida"), created at, owners with name, e-mail and phone, number of members, and last activity; searchable by name, document, or owner's e-mail or phone; paginated.
- **AC-7** The directory shows no partners, products, stock, tickets, money, notes, certificates, settings, or a company's audit records.
- **AC-8** Every admin request is a `RequestHandled` with actor `Admin` (a new `ActorKind`); the directory's `search` is recorded as `[anonymized]`.
- **AC-9** Given the last database copy in R2 is from 03:01 today, when the admin opens "Backups", then "Banco de dados" shows "Último backup: hoje, 03:01", its size, the number of copies kept, and the destination as bucket and prefix, never the keys.
- **AC-10** Given the last copy of either backup is older than 26 hours, then the panel shows it as "Atrasado" and the admins receive once that day, by e-mail and WhatsApp, "O backup de <banco de dados|arquivos> está atrasado desde <data>. Confira o serviço no EasyPanel."
- **AC-11** Given the read-only token can't list the bucket, then the panel shows "Não foi possível consultar o destino do backup." and the late alert is sent as if late.
- **AC-12** Given an admin records a restore test (date, result "Funcionou" or "Falhou", notes up to 1,000 characters), then it appears in the panel's history with who recorded it, and a change record with actor `Admin` exists; with no successful test in 90 days, the panel shows "Faça um teste de restauração."
- **AC-13** The panel shows the console command for a manual backup and no button that runs, restores, or changes a backup; no backup credential or passphrase is readable through any route.
- **AC-14** Given a member in any company, when they open the help menu, then "Falar com o suporte" opens the platform's WhatsApp and e-mail (set by the operator in env).

### Slice 2: support requests

- **AC-15** Given an owner of company A, when he opens "Suporte" → "Novo chamado" with subject and message, then a request "Aberto" exists linked to A and to him, and the admins receive by e-mail and WhatsApp "Novo chamado de <companhia>: <assunto>" with the link to `/admin`, without the message.
- **AC-16** Given a member who isn't an owner, then "Suporte" shows only the "Falar com o suporte" contacts (owners only, at first).
- **AC-17** Given the admin replies, then the request becomes "Aguardando você" and the requester receives "O suporte respondeu ao seu chamado <número>." by e-mail and WhatsApp with the link; the reply's text is never in the WhatsApp message.
- **AC-18** Given the owner replies, then the request goes back to "Aberto"; either side can mark it "Resolvido"; a reply reopens it.
- **AC-19** Owners of company A see only A's requests (every owner of A sees all of A's); admins see all, filterable by status and company.
- **AC-20** Each request and reply is a change record; with the company's `company_id`, so A's owners see them in A's audit.
- **AC-21** On `CompanyPurged`, the company's requests follow the rule the user decides (see Later questions).

### Slices 3 and 4: from the earlier proposal

Kept as written before, renumbered; the rules (`restore-access`, `UserAccessRestored`, the records without a company, `transfer-ownership`, `release-document`, the `reason` of 10 to 500 characters on every admin change, `ActionPerformed.reason`) are in the section "Earlier proposal" below.

- **AC-22** Given an admin restores Bruno's access with a new phone and a reason, then Bruno's phone changes, all of his sessions end, and a code asked with the new phone reaches him.
- **AC-23** Given the new phone belongs to another user, then 422 `contact_in_use`, and nothing changes.
- **AC-24** Given an admin lists change records, then only records without a company appear.
- **AC-25** Given an admin transfers a company to Carla, then Carla is its only owner, the other members can't open it, and its integration keys stop working; the company's owners see `party.company.transfer_ownership` in its audit, with the reason.
- **AC-26** Given an admin frees a company's CNPJ, then the company is removed, and the rightful owner can register a company with that CNPJ.
- **AC-27** Every admin change without a `reason`, or with one shorter than 10 characters, gets 422 `invalid` (except recording a restore test and replying to a request).

## Earlier proposal (slices 3 and 4)

### Architecture (proposal)

| Change | Where |
|---|---|
| `CallerKind::Admin(user_id)`, built by the middleware only on `/admin/*` routes, when the session's user is an active admin (`party::find_platform_admin(user_id)`) with a fresh second factor; anyone else gets 404 | `shared_kernel` (`actor.rs`), `app` (middleware) |
| `Caller::require_admin()`, returning `Forbidden("admin")` for any other caller | `shared_kernel` |
| Admin usecases live in the module that owns the data, take `&Caller`, start with `caller.require_admin()?`; every one that changes data requires a `reason` (10 to 500 characters) | `party`, `audit`, the new modules |
| `/admin` routers mounted outside the active company: `X-Company-Id` ignored, no `COMPANY_KINDS` check | `app` |
| Admin routes share the `/auth/*` rate limit (20 requests per minute per IP) | `app` |
| `ActionPerformed` gains an optional `reason`; `audit` gains `ActorKind::Admin` (`admin`) | `shared_kernel`, `audit` |

### Account recovery

- Find a user by e-mail, phone, or document (`GET /admin/users?search=`): name, e-mail, phone, document, confirmed or not, created at, their companies (name, document, kind, role).
- Restore access (`POST /admin/users/{id}/restore-access`, a new `email`, a new `phone`, or both, and the `reason`): `party` sets them at once, without a code, with the same uniqueness rules (`contact_in_use`); deletes the user's pending contact changes; publishes `UserAccessRestored` (`user_id`). `auth` ends all the user's sessions and invalidates their unused codes. The user then logs in with a code sent to the new contact.
- The identity document is checked by support in its own channel and is never uploaded to or stored in the system; only the `reason` is kept.

### Records without a company

`GET /admin/request-records` and `GET /admin/change-records`: only the records with no company, with the filters of `audit`'s lists.

### Document dispute

- **Move the company to its rightful owner** (`POST /admin/companies/{id}/transfer-ownership`, the rightful user's e-mail or phone, confirmed account, `reason`): in one transaction, that user becomes the only `Owner` and every other member is removed; `party` publishes `CompanyOwnershipTransferred` (`company_id`), and `auth` revokes the company's integration keys. The data stays.
- **Free the document** (`POST /admin/companies/{id}/release-document`, `reason`): `party` removes the company as company `remove` does (publishing `CompanyRemoved`). Uniqueness ignores removed companies.

### Audit

- Every admin change is an `ActionPerformed` with actor `Admin(user_id)`, its `reason`, before and after, personal fields, and the affected users in `subject_ids`. A change to a company carries its `company_id`, so its owners see what support did. Granting and revoking admin are `ActionPerformed`s by `System`, with the console's reason.

## What admins never do (unless Q3 changes it)

- Read or change a company's business data: partners, products, stock, tickets, money, notes, certificates, settings, or the company's audit records.
- Act inside a company: no `Actor` from the admin area, no "entrar como o cliente".
- Purge a user or a company, or download a company's data export.
- Change roles inside a company, except in the ownership transfer.
- See or create integration keys, codes, session tokens, certificates, or backup credentials.
- Grant admin through the API.

## Out of scope

- Per-company backups (decided 2026-11-04).
- Restoring a backup from the screen; changing backup credentials, passphrase, schedule, or retention from the screen (option A).
- Storing the identity documents sent to support.
- The "etc" list in topic 4, until the user asks.

## Questions for the user (Portuguese)

1. **Quem é administrador e como entra.** (a) Uma lista de administradores no sistema, que só se altera pelo console do EasyPanel, e entrada na área administrativa com código de um aplicativo autenticador (Google Authenticator, Authy), pedido de novo a cada 12 horas; (b) igual, mas sem o aplicativo: só o código por e-mail ou WhatsApp, com sessão de no máximo 12 horas; (c) lista de e-mails numa variável do EasyPanel (mais simples, sem histórico, precisa redeploy). A área fica em `/admin` no mesmo app (um subdomínio `admin.` pode vir depois). **Recomendo (a):** o administrador vê os contatos de todos os donos; só o e-mail não deve bastar.
2. **Como é o atendimento.** (a) Chamados dentro do sistema: o dono abre, você responde na área administrativa, e o aviso chega por e-mail e WhatsApp (sem o conteúdo no WhatsApp); (b) só um botão "Falar com o suporte" que abre o seu WhatsApp, mais a lista de companhias e donos; (c) um sistema de atendimento à parte (Chatwoot ligado à Evolution). **Recomendo (b) já na primeira entrega e (a) na segunda**, só para donos no começo; (c) tira as conversas do sistema e é mais um serviço para proteger.
3. **O suporte pode ver os dados de uma companhia para ajudar?** (a) Nunca: você vê só a lista de companhias, os donos e os chamados; (b) só quando o dono libera, por 24 horas, somente leitura, tudo registrado na auditoria da companhia e com aviso aos donos, sem RH, ponto, contas de pagamento e certificados (exige cláusula nos termos de uso e na política de privacidade); (c) sempre (não recomendado pela LGPD: a plataforma é operadora dos dados da companhia). **Recomendo (a) agora** e (b) como uma etapa posterior, só se você sentir falta.
4. **O que do backup vai para a tela.** (a) A tela mostra o estado (último backup, tamanho, cópias guardadas, "atrasado"), avisa os administradores por e-mail e WhatsApp quando atrasar, e registra os testes de restauração; as chaves, a senha de criptografia, o horário e a retenção continuam no EasyPanel; (b) também mudar horário e retenção e "fazer backup agora" pela tela (o backup passa a rodar dentro da API, descartando o serviço que está sendo montado); (c) tudo pela tela, inclusive chaves e senha (a senha ficaria dentro do próprio backup que ela protege). **Recomendo (a):** aproveita o serviço `backup` que está sendo feito, e a API só ganha uma chave de leitura do R2.
5. **Backup das fotos, vídeos e contratos (armazenamento RustFS).** As notas fiscais (XML e PDF) já ficam no banco e entram no backup do banco. (a) Um segundo serviço no compose copia o RustFS todo dia para o mesmo R2, criptografado, guardando o que foi apagado por 30 dias; (b) passar o armazenamento dos arquivos para o próprio R2 (não é backup: um arquivo apagado some); (c) por enquanto nada. Em (a) e no backup do banco, os dados de uma companhia excluída continuam nos backups criptografados por até 30 dias, o que precisa constar na política de privacidade. **Recomendo (a), feito agora no deploy**, junto com o backup do banco, sem esperar a área administrativa.
6. **O que vem primeiro.** (a) Entrada do administrador + lista de companhias e donos (com contatos) + painel de backup + botão "Falar com o suporte"; depois chamados; depois recuperação de conta e o caso de CNPJ registrado por outra pessoa; (b) entrada + chamados primeiro; (c) recuperação de conta primeiro (hoje quem perde e-mail e telefone não volta mais). **Recomendo (a):** é a menor entrega que já permite atender os donos e saber que o backup está funcionando; se já houver clientes reais em produção, recomendo puxar a recuperação de conta para logo depois.

## Later questions (asked when their slice is picked up)

- Support requests: after a company is purged, are its requests deleted, anonymized, or kept (they are the platform's own records)? Recommendation: anonymized like the audit's change records.
- Members who aren't owners opening requests: with a permission (`support_request:create`) or never? Recommendation: decide after slice 2 is used.
- From the earlier proposal: restore access without a code (recommendation: directly; the next login proves the contact); warn the new and the old contact on a restore (recommendation: both); offer both dispute outcomes (recommendation: both, moving the company first); the removed company's data after freeing a document (recommendation: purge through the normal export and purge); a user's CPF registered by someone else (recommendation: same flow, an admin action that removes the impostor's user).

## Contradictions and notes

- The earlier proposal put "a back-office for the platform's business" out of scope and forbade any reading of company data; the user's new request brings part of the back-office in, and Q3 (b) would change the second rule. Neither is changed without the user's answer.
- `docs/deploy/easypanel.md` on `build/first-round` still describes manual backups; `build/deploy-backup-r2` (not merged) rewrites it. The panel in slice 1 assumes that branch is merged and the R2 bucket exists.
- The `backup` image has no hooks or health endpoint, so the status comes from listing the bucket, not from the service. If the bucket's lifecycle rule (35 days) and the service's retention (30 days) disagree, the panel shows what is in the bucket.
