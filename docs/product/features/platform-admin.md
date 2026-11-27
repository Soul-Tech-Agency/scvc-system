# Platform admin (área administrativa da plataforma)

**Status:** approved by the user on 2026-11-27 (D13: a minimal role held only by the platform owner, every action audited, its access to people's records limited to account recovery, CNPJ/CPF disputes, and records without a company, no general data access); slice 1 ready for design and architecture (decisions 2026-11-04/05); whether slices 1 and 2 stay in scope is Q-PA1 · **Backlog:** #23 · **Modules:** `party`, `auth`, `audit`, `notification`, `shared_kernel`, `app`; new: a support module (requests and replies) and a platform module (backup status), names left to the architect; `deploy/` (backup services) · **Company kinds:** above companies (no active company)

Pending items it resolved on 2026-11-27 (now rules): [party, Document dispute](../../../backend/crates/party/CLAUDE.md#document-dispute), [auth, Account recovery](../../../backend/crates/auth/CLAUDE.md#account-recovery), [audit, Records without a company](../../../backend/crates/audit/CLAUDE.md#records-without-a-company).

Note: AC-3 and ADR 0014 Decision 3 count wrong TOTP codes toward the login cap of 20 wrong tries per user, which R-01 removes (see [auth, Lock-out protection](../../../backend/crates/auth/docs/codes-and-security.md#lock-out-protection-r-01)); the Software Architect revises that part when R-01's values are decided.

## History

| Date | What |
|---|---|
| earlier | Proposed for three support needs (account recovery, records without a company, document dispute); postponed by the user: "Por enquanto não quero pensar sobre uma página somente de recuperação de conta mas num futuro próximo, vamos fazer." |
| 2026-11-04 | Picked up by the user: "eu quero que haja uma parte 'administrativa' da aplicação, onde eu consiga fazer atendimento com os donos das companhias, que eu consiga configurar serviços de backup do banco de dados, imagens, etc". Same day, decided: the general backup goes to Cloudflare R2, encrypted, by a `backup` service in the production compose (branch `build/deploy-backup-r2`, in progress, configured by `BACKUP_*` env vars in EasyPanel); **no per-company backup** ("não precisa ter essa opção de backup individual na companhia"). |
| 2026-11-04 | The user answered the six questions with the recommendations (see Decisions). |
| 2026-11-05 | The user answered the open questions Q1–Q5 and the token question of ADR 0014 ("todas como recomendado"; see Decisions D7–D12). Q1–Q5 are decided, none pending. |
| 2026-11-27 | The user approved the platform admin as a minimal role (D13). The Pending items it resolves were closed in `auth`, `party`, and `audit`. |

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

- **Platform admin** (the user himself, and only him: D13; support people are not planned): runs the platform, answers owners, watches backups. Not a member of the companies he serves.
- **Company owner** (`Role::Owner`): needs help and a channel that keeps history.

## Decisions (user, 2026-11-04)

| # | Topic | Decision |
|---|---|---|
| D1 | Who is an admin, how they sign in | A list of admins in `party` (`party.platform_admins`), changed only by the binary's commands in the EasyPanel console (`grant-admin`, `revoke-admin`); entering `/admin` asks an authenticator-app code (TOTP), again every 12 hours; `/admin` in the same web app and API (no subdomain for now) |
| D2 | Atendimento | Slice 1: a "Falar com o suporte" link opening the platform's WhatsApp, plus the directory of companies and owners. Slice 2: support requests (chamados) inside the system, owners only at first, notices by e-mail and WhatsApp without the content |
| D3 | Seeing a company's data | Never, for now. The admin sees only the directory and the requests. Support access granted by the owner is not planned |
| D4 | Backups on the screen | Status only: last copy, size, copies kept, late alert by e-mail and WhatsApp, the restore tests' log. Keys, passphrase, schedule, and retention stay in EasyPanel; the API gets a separate read-only R2 token (D12: "Object Read only", scoped to the backup bucket) |
| D5 | Files backup | A second compose service copies RustFS to R2 daily, encrypted, keeping deleted files 30 days; done now as deploy work. The privacy policy must say that backups keep data up to 30 days |
| D7 | Where "Falar com o suporte" lives (Q1, 2026-11-05) | In the user menu, for every member |
| D8 | Link to the admin area (Q2, 2026-11-05) | A "Área administrativa" link in the user menu, shown only to active admins |
| D9 | Lost authenticator (Q3, 2026-11-05) | The operator reruns `grant-admin` from the EasyPanel console, which issues a new TOTP secret; no API route resets it |
| D10 | Restore test record (Q4, 2026-11-05) | Recorded in the database, and the form must say what was tested: "Banco de dados" or "Arquivos" (required); the 90-day reminder is per backup. Rejected: recording files only |
| D11 | Support contact when locked out (Q5, 2026-11-05) | The support contact also shows on the sign-in (`/entrar`) and code-confirmation (`/confirmar`) screens |
| D12 | R2 token of the panel (ADR 0014 Q-2, 2026-11-05) | "Object Read only", scoped to the backup bucket |
| D6 | Order | Slice 1 = admin sign-in + directory + backup panel + support link; slice 2 = support requests; then account recovery and the document dispute |
| D13 | Approval and scope (2026-11-27) | Approved as a minimal role **held only by the user** (the platform owner): no other admin is granted, so `grant-admin` is run only for him. Every admin action is audited (AC-8, the Audit section below). Its scope over people's records: account recovery, CNPJ/CPF disputes, and records without a company (slices 3 and 4). No general data access (D3 and "What admins never do" stand). |

The options below are kept as the record of what was weighed; the chosen one is marked **Decided**.

## Design options

### 1. Who is an admin, and how they sign in

| Option | How | For | Against |
|---|---|---|---|
| **A. A list in `party`, granted in the console** | `party.platform_admins` (`user_id`, `granted_at`, `reason`, `revoked_at`); `grant-admin` / `revoke-admin` commands of the binary, run in the EasyPanel console, like `requeue-failed`; no API route grants admin | history and audit of grants; revoking is immediate; no API flaw can create an admin | a console step per admin (rare) |
| B. E-mails in an env var (`PLATFORM_ADMIN_EMAILS`) | the middleware compares the session's e-mail | simplest | a redeploy per change; no history; an e-mail change by the user silently moves the power |
| C. A separate admin app with its own login | own users and passwords | strongest isolation | much more work; a second auth system to secure |

**Second factor.** Login today is a code by e-mail or WhatsApp: one factor (possession of a contact). An admin reaches every company's directory, and the owners' contacts; a stolen e-mail would be enough. Options: (a) nothing extra; (b) the admin area accepts only a session younger than 12 hours; (c) **an authenticator app (TOTP) required to enter `/admin`**, set up once in the console with the grant, asked again every 12 hours; (d) a second code on the other channel (e-mail + WhatsApp). (d) reuses what exists but depends on the Evolution instance staying connected; (c) doesn't depend on any provider.

**Where.** Same web app under `/admin` and same API under `/admin/*`, or a subdomain `admin.<domínio>`. A subdomain alone adds little (same API, same cookie domain rules) and one more DNS name and route; it can come later.

**Separation from company data.** The admin is not a member of the companies. `CallerKind::Admin(user_id)` exists only on `/admin/*` routes, built by the middleware when the session's user is an active admin with a fresh second factor; anyone else gets 404 (the area isn't revealed). `X-Company-Id` is ignored there; no `Actor` is ever built from the admin area, so no company usecase can run as admin. The admin keeps his normal access to his own companies, as any user.

**Decided (D1):** A + (c) TOTP + `/admin` in the same app.

### 2. "Atendimento com os donos"

What it can mean, smallest first:

| Piece | What | Notes |
|---|---|---|
| **Directory** | list of companies: name, document, kind, created at, status (active, purge scheduled, removed), owners (name, e-mail, phone), number of members, last activity (date of the last request), assistant enabled or not | no business data; the owner's contacts let the admin call or message him at once |
| **"Falar com o suporte"** | a link in the app's user menu (D7) to the platform's WhatsApp (`wa.me`) and e-mail | almost free; no history in the system |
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

Option (b) contradicts "What admins never do" in the earlier proposal (no reading business data, no "entrar como o cliente"); the user chose (a) (D3). It is also the most work: every company read usecase would need an admin read path, or a special read-only `Actor` scoped to the grant, which the architect has to design (ADR).

**Decided (D2, D3):** directory + "Falar com o suporte" link first, support requests with notifications next, only owners open requests at first. Support access: (a) never, for now.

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

**Decided (D4, D5):** A for the screen; (a) for files, done as deploy work now, next to the database backup, without waiting for the admin area. No per-company backup.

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
| D (deploy, now) | the files' backup service (option a), status visible in R2; independent of the admin area | none (D5) |
| **1** | admin access (console grant, TOTP, `/admin`), the directory of companies and owners (read-only), the backup panel (status from R2, late alert, restore tests recorded), and a "Falar com o suporte" link in the app | none (D1, D4, D6); design and an ADR for the admin caller and TOTP |
| 2 | support requests: owners open, admin replies, notifications | slice 1; the later question on purged companies |
| 3 | account recovery and the records without a company (earlier slices 1 and 2) | earlier questions 3 and 4 |
| 4 | document dispute (earlier slice 3) | earlier questions 5 to 7 |
| — | support access granted by the owner | not planned (D3) |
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

## Acceptance criteria (slices 1 and 2 follow the decisions; slices 3 and 4 approved in scope by D13, their later questions asked when picked up)

Rules will move to `party` (admins, directory), `auth` (second factor), `audit` (actor `Admin`), `notification` (support and backup notices), and the new modules' docs when the architecture is set (ADR); until then they point to this spec and its Decisions.

### Slice 1: access, directory, backups

- **AC-1** Given a user who isn't an active admin, when they call any `/admin/*` route or open `/admin`, then 404 (the screen shows "Página não encontrada").
- **AC-2** Given the operator runs `grant-admin --email ana@example.com --reason "..."` in the console, then the command prints the TOTP setup (secret and QR as text) once, a change record by `System` exists, and Ana's next request to `/admin/*` asks for the authenticator code. After `revoke-admin`, her next admin request gets 404. Given Ana lost her authenticator, when the operator reruns `grant-admin` for her in the console, then a new TOTP secret is printed once, the old one stops working, and a change record by `System` exists (D9).
- **AC-3** Given an admin whose second factor was confirmed more than 12 hours ago, when they open `/admin`, then they are asked "Digite o código do seu aplicativo autenticador." again; a wrong code answers "Código inválido." and counts toward the existing caps of wrong tries.
- **AC-4** No API route creates or revokes an admin, or resets an admin's TOTP.
- **AC-5** Given an active admin, when they call a company route with `X-Company-Id` of a company they aren't a member of, then 404 as for any user (the admin area gives no company access).
- **AC-6** Given companies A (active, farm) and B (purge scheduled), when the admin opens "Companhias", then both appear with name, document, kind ("Fazenda", "Cerealista"), status ("Ativa", "Exclusão agendada", "Removida"), created at, owners with name, e-mail and phone, number of members, and last activity; searchable by name, document, or owner's e-mail or phone; paginated.
- **AC-7** The directory shows no partners, products, stock, tickets, money, notes, certificates, settings, or a company's audit records.
- **AC-8** Every admin request is a `RequestHandled` with actor `Admin` (a new `ActorKind`); the directory's `search` is recorded as `[anonymized]`.
- **AC-9** Given the last database copy in R2 is from 03:01 today, when the admin opens "Backups", then "Banco de dados" shows "Último backup: hoje, 03:01", its size, the number of copies kept, and the destination as bucket and prefix, never the keys.
- **AC-10** Given the last copy of either backup is older than 26 hours, then the panel shows it as "Atrasado" and the admins receive once that day, by e-mail and WhatsApp, the texts of the table below (PO decision 2026-11-05, proposal pending the user's veto: wording only).

  | Case | E-mail subject | Message |
  |---|---|---|
  | Late, with a last success | "Backup de <banco de dados\|arquivos> atrasado" | "O backup de <banco de dados\|arquivos> está atrasado: a última cópia é de <data>. Confira o serviço no EasyPanel." |
  | Late, no success ever seen | "Backup de <banco de dados\|arquivos> atrasado" | "O backup de <banco de dados\|arquivos> está atrasado. Confira o serviço no EasyPanel." |
  | Destination unreachable (AC-11) | "Não foi possível consultar o backup de <banco de dados\|arquivos>" | "Não foi possível consultar o destino do backup de <banco de dados\|arquivos>. Confira o serviço no EasyPanel." |

  `<data>` is the date of the last successful copy (dd/mm/aaaa, Brasília time), not the moment it became late: it tells the admin how old the newest copy is. This replaces the earlier wording "atrasado desde <data>", which suggested the date the delay began.
- **AC-11** Given the read-only token can't list the bucket, then the panel shows "Não foi possível consultar o destino do backup." and the late alert is sent as if late.
- **AC-12** Given an admin records a restore test (what was tested, "Banco de dados" or "Arquivos", required; date; result "Funcionou" or "Falhou"; notes up to 1,000 characters), then it appears in the panel's history with what was tested and who recorded it, and a change record with actor `Admin` exists; a record without what was tested gets 422 `invalid`. With no successful test of a given backup in 90 days, the panel shows "Faça um teste de restauração." on that backup ("Banco de dados" and "Arquivos" each have their own reminder; a test of one does not clear the other's).
  Restore-test form rules (PO decision 2026-11-05): the tested date cannot be before 01/01/2026; otherwise 422 `invalid` on `tested_on` with "A data não pode ser antes de 01/01/2026.".
- **AC-13** The panel shows the console command for a manual backup and no button that runs, restores, or changes a backup; no backup credential or passphrase is readable through any route.
- **AC-14** Given a member in any company, when they open the user menu, then "Falar com o suporte" opens the platform's WhatsApp and e-mail (set by the operator in env) (D7). Given a person on the sign-in (`/entrar`) or code-confirmation (`/confirmar`) screen, then the same support contact is visible there too, without signing in (D11).
- **AC-28** Given an active admin, when they open the user menu, then it shows "Área administrativa" leading to `/admin`; given any other user, then the link is not shown (D8; the 404 of AC-1 still applies to a direct visit).
- **AC-29** (proposal, slice 1 follow-up; backlog item to add) Given an admin who is later purged (`UserPurged`), then the notes of the restore tests they recorded are cleared and the recorder shown as "Administrador removido", keeping date, what was tested and result, so the history and the 90-day reminder still work. Until this is built, the notes of a purged admin stay in `platform.restore_tests` (only the audit copy is anonymized); the retention is the life of the platform's own records and the notes must not hold personal data (the form says so). Source: security review L-5 on B4. Needs the user's confirmation of the rule and a database architect check.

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

## What admins never do (D3)

- Read or change a company's business data: partners, products, stock, tickets, money, notes, certificates, settings, or the company's audit records.
- Act inside a company: no `Actor` from the admin area, no "entrar como o cliente".
- Purge a user or a company, or download a company's data export.
- Change roles inside a company, except in the ownership transfer.
- See or create integration keys, codes, session tokens, certificates, or backup credentials.
- Grant admin through the API.

## Out of scope

- Per-company backups (decided 2026-11-04).
- Reading a company's data, support access granted by the owner included (D3).
- Restoring a backup from the screen; changing backup credentials, passphrase, schedule, or retention from the screen (option A).
- Storing the identity documents sent to support.
- The "etc" list in topic 4, until the user asks.

## Open question (2026-11-27)

- **Q-PA1 Slices 1 and 2 after D13.** D13 says the admin's scope is "account recovery, CNPJ/CPF disputes, and records without a company", while D2, D4, D7, D8 (2026-11-04/05) put a directory of companies and owners (with the owners' e-mail and phone), a backup panel, and support requests in slices 1 and 2, and ADR 0014 (accepted, not built) designs slice 1. (a) D13 limits only what the admin may see of people's and companies' records: slices 1 and 2 stay as decided; (b) D13 replaces the earlier scope: the directory, the backup panel, and support requests leave the feature, and the admin area starts with slices 3 and 4 (the admin sign-in with TOTP still needed). Recommendation: (a): the directory and the backup panel hold no business data, and the backup alert protects the whole platform; until answered, slice 1 stays as specified and nothing new is built.

## Later questions (asked when their slice is picked up)

- Support requests: after a company is purged, are its requests deleted, anonymized, or kept (they are the platform's own records)? Recommendation: anonymized like the audit's change records.
- Members who aren't owners opening requests: with a permission (`support_request:create`) or never? Recommendation: decide after slice 2 is used.
- From the earlier proposal: restore access without a code (recommendation: directly; the next login proves the contact); warn the new and the old contact on a restore (recommendation: both); offer both dispute outcomes (recommendation: both, moving the company first); the removed company's data after freeing a document (recommendation: purge through the normal export and purge); a user's CPF registered by someone else (recommendation: same flow, an admin action that removes the impostor's user).

## Notes

- Resolved: the earlier proposal put "a back-office for the platform's business" out of scope; the user's request of 2026-11-04 brings part of it in (directory, backup panel, support), while the rule that admins never read company data stays (D3).
- `docs/deploy/easypanel.md` on `build/first-round` still describes manual backups; `build/deploy-backup-r2` (not merged) rewrites it. The panel in slice 1 assumes that branch is merged and the R2 bucket exists.
- The privacy policy and terms must say that encrypted backups keep a purged company's data up to 30 days (D5).
- The `backup` image has no hooks or health endpoint, so the status comes from listing the bucket, not from the service. If the bucket's lifecycle rule (35 days) and the service's retention (30 days) disagree, the panel shows what is in the bucket.
