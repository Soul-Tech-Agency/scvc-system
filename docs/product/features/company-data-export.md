# Company data export before the purge

**Status:** ready · **Modules:** `party`, `auth`, `notification`, a new module `data_export`, and the `export_company` query of `party`, `inventory`, `weighing`, `finance`, `fiscal`, and `audit`; `shared_kernel`, `app` · **Company kinds:** `Farm`, `GrainMerchant`

Rules: [party, Purging a company](../../../backend/crates/party/docs/company-purge.md#purging-a-company), [auth, Company purge confirmation](../../../backend/crates/auth/docs/confirmations.md#company-purge-confirmation), [data_export](../../../backend/crates/data_export/CLAUDE.md), [notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates), [audit, Anonymization](../../../backend/crates/audit/CLAUDE.md#anonymization), each module's Public queries (`export_company`), [shared_kernel, Catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog).

## Problem

The law requires keeping the XML of every note for 5 years, but the duty is the company's, not the platform's. The user decided: "Caso a pessoa apague a empresa, a gente não vai guardar e sim fazer uma exportação de todos os dados para o cliente em .zip", and "Depois que é pedido para apagar, existem 24 horas para cancelar o pedido".

## Flow

1. An owner asks to purge the company and picks where the code goes (e-mail or WhatsApp). A code confirms the request.
2. For 24 hours, the company works as usual; every member sees a banner with the date and time, and any owner can cancel. Every owner is told when it is scheduled and when it is canceled.
3. After 24 hours, the company goes away (nobody opens it, its integration keys stop working), and `data_export` builds the .zip.
4. When the .zip is saved, the company stays **blocked**: no use and no edits for anyone, and the only access is **downloading the .zip**. The owner who asked gets a message that the file is ready; the other owners get a notice that the company was closed and is waiting for the download. Nothing is deleted yet. (User decision 2026-11-05, ADR 0016 Amendment 1.)
5. The owner who asked downloads the .zip in the app, logged in. The system records **who downloaded it and when**; only then is the company's data deleted in every module, and the other owners get a notice that the company was purged. The .zip stays downloadable for 30 days after the first download, then the file is deleted.
6. While nobody downloads it, the system sends reminders to the company's owners at **7, 30 and 60 days** after the .zip is saved, and at **90 days** a notice to the **platform owner**, who decides what to do (purge anyway, or keep waiting); the system never purges by itself without a download and never keeps the data forever without that decision.

## Decisions

| Topic | Decision |
|---|---|
| Flow | the purge waits for the export; the export waits for the 24 hours |
| Confirmation | a code to the owner who asks |
| Cancel | for 24 hours after the confirmation; any owner (proposed, see below) |
| During the 24 hours | normal use, a banner for every member, a cancel button for every owner (proposed, see below) |
| Where it lives | a new module, `data_export` |
| Storage | S3-compatible object storage, private |
| How long | the company waits blocked until the .zip is downloaded (reminders at 7, 30, 60 days; platform owner's notice at 90 days); the file stays 30 days after the first download |
| Format | CSV in pt-BR, plus the notes' files and the contracts' and partner contracts' attachments as stored |
| Other owners | a notice, and the download of the .zip for the same 30 days (user, 2026-11-27, B20; [ADR 0059](../../adr/0059-company-export-for-every-owner.md)) |
| Members' contacts | included in the .zip |
| Audit records | the company's change records go into the .zip, and then their `before` and `after` are cleared |

## User stories

- As an owner who closes a company in the system, I want a .zip with all of its data and every note's XML and PDF, so that I keep what the law requires and can move to another system.
- As an owner, I want 24 hours to cancel a purge, so that a mistake or a hasty decision can be undone.
- As an owner of a company another owner wants to purge, I want to be told and to be able to cancel, so that the company isn't deleted without my knowing.
- As an owner, I want the download to need my login, so that a forwarded e-mail doesn't expose the company's data.

## Acceptance criteria

- **AC-1** Given an owner asks to purge with `channel: email`, then the answer is 202, nothing changes in the company, and a code goes to the owner's e-mail ([party](../../../backend/crates/party/docs/company-purge.md#purging-a-company), [auth](../../../backend/crates/auth/docs/confirmations.md#company-purge-confirmation)).
- **AC-2** Given a `Restricted` member, when they ask, then 403.
- **AC-3** Given the right code, when the owner confirms it, then the request is `Scheduled` for 24 hours later, and every owner gets "A companhia {company_name} será apagada em {dd/mm/aaaa}" by e-mail and WhatsApp ([notification, Templates](../../../backend/crates/notification/CLAUDE.md#templates)).
- **AC-4** Given a wrong or expired code, then 422 `invalid_code`, and nothing is scheduled; a `CompanyPurge` code never logs anyone in.
- **AC-5** Given a scheduled purge, then company `get` returns `purge_at`, and every member can keep working; what they register goes into the .zip.
- **AC-6** Given a scheduled purge, when any owner cancels it within the 24 hours, then it is `Canceled`, every owner is told, and nothing is deleted.
- **AC-7** Given a scheduled purge, when another owner asks again, then 422 `purge_already_scheduled`.
- **AC-8** Given the 24 hours passed and whoever asked is no longer an owner, then the purge is canceled, and the owners are told.
- **AC-9** Given the 24 hours passed, then the company disappears from every member's list, its integration keys stop working, and the purge can't be canceled anymore.
- **AC-10** (amended 2026-11-05, see AC-17 to AC-21) When the .zip is saved, the company is blocked and the data is deleted in every module only after the download is recorded; the owner who asked gets "Os dados da companhia {company_name} estão prontos"; the other owners get "A companhia {company_name} foi apagada".
- **AC-11** Given building the .zip fails, then nothing is deleted, and it is retried on the next run.
- **AC-12** The .zip has `LEIA-ME.txt` and the folders `companhia/`, `estoque/`, `balanca/` (grain merchants), `financeiro/`, `fiscal/`, and `auditoria/`, with each module's files; every issued note's authorized XML and DANFE, and the cancellation XML of a canceled note; every kept signed copy of a contract and every kept note of a partner contract, in `financeiro/`, each listed with the removed ones in `anexos_dos_contratos.csv` and `anexos_dos_contratos_de_socios.csv` (the latter without `Nome original` and with `Id da carga`); never the certificate, keys, sessions, codes, or request records ([data_export, Contents](../../../backend/crates/data_export/docs/contents-and-format.md#contents)).
- **AC-13** Opening `balanca/tickets.csv` in Excel shows pt-BR headers, accents, and decimal commas correctly ([data_export, Format](../../../backend/crates/data_export/docs/contents-and-format.md#format)).
- **AC-14** `companhia/membros.csv` has each member's e-mail and phone.
- **AC-15** After the purge, the company's change records in the audit keep who did what and when, but no `before` or `after` ([audit](../../../backend/crates/audit/CLAUDE.md#anonymization)).
- **AC-16** (amended 2026-11-27, B20 and N-102) Only the company's owners when the purge was requested (the event's `owner_ids`) list and download the export, logged in, each until his own account is purged; anyone else gets 404. After 30 days **from the first download**, the download gets 404 and the file is gone from storage (amended, AC-19).

## Out of scope

- Exporting a company's data without purging it (a backup any time): a natural follow-up.
- Importing a .zip back.
- Backups of the platform's database, which keep data until they rotate out (the backup policy).

## Decided after review

1. During the 24 hours, the company works as usual, with a banner for every member, and any owner can cancel, not only the one who asked. If whoever asked is no longer an owner when the 24 hours end, the request is canceled.
2. An owner can ask for the purge of a company they removed, from the list of their removed companies (see A removed company, in Purging a company in [party](../../../backend/crates/party/docs/company-purge.md#purging-a-company)).
- **AC-17** (user decision 2026-11-05) Given the .zip is saved, then the company is **blocked**: no member can use it or change anything, integration keys stay stopped, and the only thing available to the owner who asked is the download of the .zip; the other owners see that the company waits for the download. Nothing is deleted at this point.
- **AC-18** Given the .zip is downloaded by the owner who asked, then the audit records **who and when**, and then the company's data is deleted in every module (AC-10); the other owners get "A companhia {company_name} foi apagada". Given the download fails or is cut, nothing is recorded and nothing is deleted.
- **AC-19** The .zip file is kept for 30 days after the first recorded download, then deleted (replaces "30 days" from the building).
- **AC-20** Given the .zip stays undownloaded, then the company's owners get a reminder at **7, 30 and 60 days** after the .zip is saved, and at **90 days** the platform owner gets a notice; the platform owner decides (purge anyway, or keep waiting) and the decision is audited; there is no automatic purge at 90 days and no automatic keep-forever.
- **AC-21** Given the retained documents of [document-attachments](document-attachments.md) (invoices, boletos, receipts and the signed contracts' files), then they go in the same .zip and the 5-year legal duty passes to the company with the delivered .zip; the platform keeps no fiscal document after the purge.
- **AC-22** (2026-12-31) Given a company with more data than one file takes (500,000 rows, a row of more than 1 KB counting once for each KB), or whose build did not end 5 times in a row, then the file is neither built nor tried again, nothing is deleted, and "Dados exportados" tells the owner what happened and to talk to the support ([data_export](../../../backend/crates/data_export/docs/building.md#how-an-export-works)).

## Open points of this change

- Who receives the 7/30/60-day reminders: recommended default, every owner of the company (the user wrote "the company owner"); needs the user only if he wants the owner who asked alone.
- The blocked company and the members' lists: recommended default, the company stays in the owners' list showing only "Aguardando o download do arquivo"; other members see it blocked.
