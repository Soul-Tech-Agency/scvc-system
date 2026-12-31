# A contract typed by mistake is removed with a reason and can come back (backlog #162, number proposed)

**Status:** built in code, not verified (2026-12-31): the server (slices 1 and 3) and the screens (slices 2 and 4), to go live together · **Track:** Full (contracts; a migration that only adds) · **Modules:** `finance` (owner), frontend (`finance`, bell) · **Company kinds:** both · **Input:** user, 2026-12-29 (CON-26, "Em andamento" 5, CON-24) and 2026-12-28 (R1) · **Replaces:** the deletion of the signed copies when a contract is removed ([contract-attachments](../../../backend/crates/finance/docs/contract-attachments.md), Removal) and "not built" in [contracts](../../../backend/crates/finance/docs/contracts.md) (A contract whose sales were all undone) · **Rules:** those two files and [brokerage](../../../backend/crates/finance/docs/brokerage.md)

All names and figures here are invented.

## Problem

Maria typed the same sale contract twice, as 901/2026 and 902/2026. "Remover contrato" works today (`contract/remove.rs`), but it doesn't ask why, the bell says only who removed it, and after that nobody can find the contract or bring it back.

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| A contract by mistake, or twice | taken out by a person, with a reason | CON-26; "Em andamento" 5 ("é necessário dar uma descrição do motivo e ele é removido") |
| When | only with nothing in force tied to it: everything is undone first, and people are told | CON-26, CON-24 |
| After | it can be found with a filter and brought back | CON-26 ("Pode ser desmarcado e filtrado"), R1 |

**Reading taken: removal, not a new mark.** The code already keeps the removed contract and hides it from every list, total, suggestion and report. It only lacks the reason, the filter and the way back. A mark would be a second way to hide, which every one of those reads would have to learn, and one forgotten would count a contract that doesn't exist.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- The reason has at least 10 characters, as the others, and is asked from everyone, a key and the assistant too.
- Who may remove may bring back: the owner, or `contract:delete`.
- What leaves with the contract today keeps leaving and doesn't come back: links with other contracts, the troca, the broker not yet paid. They are typed again.
- The signed copies stop being deleted: they are hidden with the contract and come back with it. Who wants a file gone removes the file first.

## What may be tied to it

| Tied | Removal |
|---|---|
| a purchase, a sale or a fixação in force, an advance, the charge of its difference | refused, `contract_in_use`, with today's texts. A divided load that was undone still counts while the payment of its part stands |
| a commission of a sale from before loads were divided | refused, `contract_in_use`, with today's text (`brokerage.rs:35`): it is history of the broker |
| a broker's bill already paid | refused, `title_has_settlements`: "A conta a pagar do corretor já tem pagamento. Estorne a baixa dela antes de remover o contrato." |
| a commission or a broker's bill in a closed month | refused, `period_closed` |
| only loads already undone, links, troca, a broker not paid, signed copies | accepted |

## User stories

- **US-1** As who looks after the contracts, I want to remove a contract typed twice and say why, so that the list shows only real ones.
- **US-2** As the owner, I want to see what was removed, by whom and why, and bring it back, so that a removal by mistake has a remedy.

## Acceptance criteria

- **AC-1** Given 902/2026 with nothing tied, when Maria removes it with "Digitado duas vezes", then it leaves every list, total and suggestion, and its data stays, with who, when and the reason.
- **AC-2** Given no reason, or one under 10 characters, then 422 `invalid` on `reason`, "Informe o motivo, com pelo menos 10 caracteres.", and nothing changes. A screen opened before the release gets the same answer.
- **AC-3** Given something tied, then the refusal of the table, before anything is written.
- **AC-4** In Contratos, "Situação" gains "Removidos", for who has `contract:read`: number, partner, who, when and reason. "Todos" doesn't bring them, and no total counts them.
- **AC-5** Given a removed contract is opened, then its page is read only, with "Contrato removido por Maria em 10/01/2027. Motivo: Digitado duas vezes." and, for who may, "Trazer de volta". No route changes it while it is removed; only a signed copy can still be deleted, by who has `contract:update`.
- **AC-6** "Trazer de volta" asks "Ele volta como estava, sem as ligações com outros contratos, sem a troca e sem o corretor. Cadastre de novo o que precisar." Confirmed, it is back, open or closed as it was, with its signed copies.
- **AC-7** Given its number was used meanwhile, then 409 `contract_number_in_use`, "Já existe um contrato de venda com o número 902/2026. Mude o número dele antes de trazer este de volta."
- **AC-8** Given two people act at the same time, then the second gets 409 `conflict` and reads the contract again.
- **AC-9** The bell's "Contrato removido" (30 days, "Estou ciente") also shows the reason, and leaves by itself if the contract comes back.
- **AC-10** Audit: `finance.contract.remove` with the reason (a personal text) and `finance.contract.restore`, both naming every buyer. A partner or a buyer deleted for good takes the reason with him, there and in the contract, and so does a broker who had earned a commission in it. The contracts' export gains the reason, and hands the copies that were kept.
- **AC-11** The assistant removes as today, with the reason in the preview that the person confirms, and can't bring back (`closed`, as reopening a contract). A key with `contract:delete` does both.
- **AC-12** Another company's contract, removed or not, answers 404.
- **AC-13** A closed month: the removal keeps today's refusal, only for the broker's part. Bringing back writes no bill and no stock, so no month refuses it.
- **AC-14** Given the partner, or one of the additional buyers, was removed meanwhile, then "Trazer de volta" is refused before anything is written, 422 `contract_partner_removed`, "O cadastro de um parceiro deste contrato foi removido, por isso o contrato não pode voltar. Cadastre o parceiro de novo, se precisar, e digite o contrato outra vez."

## Data that exists and older versions

Nothing is rewritten. Contracts removed before this are in the filter too, with "Sem motivo registrado", and their signed copies are already gone. One new column, empty for the old ones (`removal_reason`, 10 to 10.000 characters). An older version ignores it, so no release has to come first. An older version put back would again delete the copies of what is removed while it runs.

## Notes for the Architect

- `DELETE /contracts/{id}` takes `{ "reason" }`, as the fixation's; `POST /contracts/{id}/restore` takes `version`, as the account's. `GET /contracts?status=removed` and `GET /contracts/{id}` are the only reads that answer a removed contract.
- Restoring clears who, when and the reason of the contract; the audit keeps the history. In `remove.rs`, the marking of the attachments and `delete_objects` go away.
- Docs in the same change: `contracts.md`, `contract-attachments.md` (also Personal data: a kept copy leaves by its own removal or with the company), `brokerage.md`, the contract screens, `app-shell.md`.

## Slices (each at most a day)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | The reason (column, route, audit, export, assistant's preview) and the copies kept | `finance` | nothing; goes live together with 2 |
| 2 | The reason in the dialog and in the bell, and the dialog's text (today it says "não pode ser desfeita") | frontend | 1 |
| 3 | The filter, the removed contract's read, bringing back | `finance` | 1 |
| 4 | "Removidos", the read-only page, "Trazer de volta" | frontend | 3 |

**Out of scope:** service contracts and contracts between partners; erasing a contract for good; removing one with loads in force.
