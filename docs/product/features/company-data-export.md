# Company data export before the purge

**Status:** ready · **Modules:** `party`, `auth`, `notification`, a new module `data_export`, and the `export_company` query of `party`, `inventory`, `weighing`, `finance`, `fiscal`, and `audit`; `shared_kernel`, `app` · **Company kinds:** `Farm`, `GrainMerchant`

Rules: [party, Purging a company](../../../backend/crates/party/CLAUDE.md#purging-a-company), [auth, Company purge confirmation](../../../backend/crates/auth/CLAUDE.md#company-purge-confirmation), [data_export](../../../backend/crates/data_export/CLAUDE.md), [notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates), [audit, Anonymization](../../../backend/crates/audit/CLAUDE.md#anonymization), each module's Public queries (`export_company`), [shared_kernel, Catalog](../../../backend/crates/shared_kernel/CLAUDE.md#catalog).

## Problem

The law requires keeping the XML of every note for 5 years, but the duty is the company's, not the platform's. The user decided: "Caso a pessoa apague a empresa, a gente não vai guardar e sim fazer uma exportação de todos os dados para o cliente em .zip", and "Depois que é pedido para apagar, existem 24 horas para cancelar o pedido".

## Flow

1. An owner asks to purge the company and picks where the code goes (e-mail or WhatsApp). A code confirms the request.
2. For 24 hours, the company works as usual; every member sees a banner with the date and time, and any owner can cancel. Every owner is told when it is scheduled and when it is canceled.
3. After 24 hours, the company goes away (nobody opens it, its integration keys stop working), and `data_export` builds the .zip.
4. When the .zip is saved, the company's data is deleted in every module; the owner who asked gets a message that the file is ready, for 30 days, and the other owners get a notice that the company was purged.
5. The owner who asked downloads the .zip in the app, logged in, for 30 days; then the file is deleted.

## Decisions

| Topic | Decision |
|---|---|
| Flow | the purge waits for the export; the export waits for the 24 hours |
| Confirmation | a code to the owner who asks |
| Cancel | for 24 hours after the confirmation; any owner (proposed, see below) |
| During the 24 hours | normal use, a banner for every member, a cancel button for every owner (proposed, see below) |
| Where it lives | a new module, `data_export` |
| Storage | S3-compatible object storage, private |
| How long | 30 days |
| Format | CSV in pt-BR, plus the notes' files as stored |
| Other owners | only a notice |
| Members' contacts | included in the .zip |
| Audit records | the company's change records go into the .zip, and then their `before` and `after` are cleared |

## User stories

- As an owner who closes a company in the system, I want a .zip with all of its data and every note's XML and PDF, so that I keep what the law requires and can move to another system.
- As an owner, I want 24 hours to cancel a purge, so that a mistake or a hasty decision can be undone.
- As an owner of a company another owner wants to purge, I want to be told and to be able to cancel, so that the company isn't deleted without my knowing.
- As an owner, I want the download to need my login, so that a forwarded e-mail doesn't expose the company's data.

## Acceptance criteria

- **AC-1** Given an owner asks to purge with `channel: email`, then the answer is 202, nothing changes in the company, and a code goes to the owner's e-mail ([party](../../../backend/crates/party/CLAUDE.md#purging-a-company), [auth](../../../backend/crates/auth/CLAUDE.md#company-purge-confirmation)).
- **AC-2** Given a `Restricted` member, when they ask, then 403.
- **AC-3** Given the right code, when the owner confirms it, then the request is `Scheduled` for 24 hours later, and every owner gets "A empresa {company_name} será apagada em {dd/mm/aaaa}" by e-mail and WhatsApp ([notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates)).
- **AC-4** Given a wrong or expired code, then 422 `invalid_code`, and nothing is scheduled; a `CompanyPurge` code never logs anyone in.
- **AC-5** Given a scheduled purge, then company `get` returns `purge_at`, and every member can keep working; what they register goes into the .zip.
- **AC-6** Given a scheduled purge, when any owner cancels it within the 24 hours, then it is `Canceled`, every owner is told, and nothing is deleted.
- **AC-7** Given a scheduled purge, when another owner asks again, then 422 `purge_already_scheduled`.
- **AC-8** Given the 24 hours passed and whoever asked is no longer an owner, then the purge is canceled, and the owners are told.
- **AC-9** Given the 24 hours passed, then the company disappears from every member's list, its integration keys stop working, and the purge can't be canceled anymore.
- **AC-10** When the .zip is saved, the company's data is deleted in every module; the owner who asked gets "Os dados da empresa {company_name} estão prontos"; the other owners get "A empresa {company_name} foi apagada".
- **AC-11** Given building the .zip fails, then nothing is deleted, and it is retried on the next run.
- **AC-12** The .zip has `LEIA-ME.txt` and the folders `empresa/`, `estoque/`, `balanca/` (grain merchants), `financeiro/`, `fiscal/`, and `auditoria/`, with each module's files; every issued note's authorized XML and DANFE, and the cancellation XML of a canceled note; never the certificate, keys, sessions, codes, or request records ([data_export, Contents](../../../backend/crates/data_export/CLAUDE.md#contents)).
- **AC-13** Opening `balanca/tickets.csv` in Excel shows pt-BR headers, accents, and decimal commas correctly ([data_export, Format](../../../backend/crates/data_export/CLAUDE.md#format)).
- **AC-14** `empresa/membros.csv` has each member's e-mail and phone.
- **AC-15** After the purge, the company's change records in the audit keep who did what and when, but no `before` or `after` ([audit](../../../backend/crates/audit/CLAUDE.md#anonymization)).
- **AC-16** Only the owner who asked lists and downloads the export, logged in; anyone else gets 404. After 30 days, the download gets 404 and the file is gone from storage.

## Out of scope

- Exporting a company's data without purging it (a backup any time): a natural follow-up.
- Importing a .zip back.
- Backups of the platform's database, which keep data until they rotate out (the backup policy).

## Decided after review

1. During the 24 hours, the company works as usual, with a banner for every member, and any owner can cancel, not only the one who asked. If whoever asked is no longer an owner when the 24 hours end, the request is canceled.
2. An owner can ask for the purge of a company they removed, from the list of their removed companies (see A removed company, in Purging a company in [party](../../../backend/crates/party/CLAUDE.md)).

## Open (rules review of 2026-11-23, awaiting decision)

- **B4.15 (backlog #47):** the same export on demand, without purging (today Out of scope).
- **B4.16 (backlog #48):** every owner at the export's start downloads the .zip. It reopens "Other owners: only a notice" (Decisions) and AC-16, which stand until the user reopens them.

Options and impact in [decisoes-para-o-luan](../decisoes-para-o-luan.md); rules pending in [data_export, Pending](../../../backend/crates/data_export/CLAUDE.md#pending-do-not-implement-until-defined).
