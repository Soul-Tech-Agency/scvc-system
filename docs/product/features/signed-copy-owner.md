# Only the owner removes the signed copy of a closed contract (backlog #120, which already exists)

**Status:** slices 1 (the rule) and 2 (the screens) built in code, not verified (2026-12-31), to go out together; no open question · **Track:** Full (authorization) · **Modules:** `finance` (owner), frontend · **Company kinds:** farm and grain merchant (service contracts: grain merchant) · **Input:** user, 2026-11-27 (row P-114 answered NO: "owner only, audited"; the same day moved to the security items, 2.10). PER-35 repeats it and was left without an answer on 2026-12-29, so it stands · **Replaces:** "also on a closed contract" in [contract-attachments.md](../../../backend/crates/finance/docs/contract-attachments.md) (Removal) and in AC-42 of [contract-and-partner-improvements.md](contract-and-partner-improvements.md) · **Rules:** those and [service-contracts.md](../../../backend/crates/finance/docs/service-contracts.md) (Number and signed copy) · **Fits with:** [contract-by-mistake.md](contract-by-mistake.md) (#162)

All names and figures here are invented.

## Problem

Contract 901/2026 was closed in March. In July Ana, who may edit contracts, removes its signed PDF by mistake. The file is erased for good, and the company loses the proof of a deal already finished. Today whoever has "Editar" in Contratos can do it (`contract_attachment/remove.rs:34`), although the user decided in November that only the owner may.

## Decisions

| Topic | Decision | Source |
|---|---|---|
| Closed contract | Only the owner removes a signed copy, and the removal is audited | user, 2026-11-27, P-114; PER-35 |
| Open contract | Whoever may edit the contract keeps removing | same row; Q-D (2026-10-30) |
| Sending | A closed contract still takes copies from whoever may edit it: the paper often arrives later | AC-42, unchanged |
| A removed contract | Keeps its copies, hidden, and they come back with it | #162 |

**Reading taken.** "Contrato" is a purchase, a sale or a service contract: the three have "Vias assinadas" and the docs give them the same rules (service-contracts, S9). A contract of a sócio holds "notas", not signed copies, and stays as it is.

### Defaults of this spec (not user decisions; a "no" changes the text here)

1. **"Só o dono" is the owner himself, on the screen.** The assistant doesn't remove a copy of a closed contract even for an owner, as it already doesn't reopen one. On an open contract it goes on as today (whether it should is GER-P10, left without an answer).
2. **Removing the whole contract is also removing its copies,** wherever that still erases them. Otherwise the rule would have a way around.
3. **Reopening a service contract stays with whoever edits it** (user, 2026-11-25, #84 Q-5 (b)): billing again needs it. That person can still reopen, remove the copy and close; the history shows the three steps. A purchase or sale contract is reopened only by the owner, so there it can't happen.

## Who removes what

| Situation | Whoever edits contracts | The owner |
|---|---|---|
| A copy, contract open (or reopened) | removes, as today | removes |
| A copy, contract closed | refused | removes, on the screen |
| A copy, contract removed (#162) while open | removes, on the contract's page: a request to erase somebody's data doesn't wait for the contract to come back | removes |
| A copy, contract removed (#162) after it was closed | refused, as on a closed one | removes, on the screen |
| The whole closed contract with copies, where that erases them (service contracts; purchase and sale until slice 1 of #162) | refused | accepted, on the screen |
| The whole closed contract with copies, after slice 1 of #162 (purchase and sale) | accepted with `contract:delete`: the copies are kept | accepted |

**How it fits #162.** That spec stops erasing the copies when a purchase or sale contract is removed, which closes the way around by itself, and says "who wants a file gone removes the file first": on a closed contract, that is now the owner. A contract closed when it was removed comes back closed, and this rule holds again. Either one may go first; service contracts are out of #162, so for them the fourth line stays.

## User stories

- **US-1** As the owner, I want the signed copy of a finished contract to leave only by my hand, so that the proof of the deal isn't lost by mistake.
- **US-2** As whoever looks after the contracts, I want to know why I can't remove it and whom to ask, so that I don't think the system is broken.

## Acceptance criteria

- **AC-1 Refused.** Given 901/2026 closed, with a signed PDF, when Ana, with `contract:update` and not an owner, asks to remove it, then 403 `forbidden`, "Este contrato está encerrado. Só o dono pode remover a via assinada, pela tela do contrato.", and the file stays.
- **AC-2 What Ana sees.** On that contract she has "Abrir", "Baixar" and "Adicionar vias" as today, no "Remover", and the line "Contrato encerrado: só o dono remove uma via assinada.". With 10 files, in place of "Remova um para enviar outro.": "Este contrato já tem 10 arquivos. Como está encerrado, só o dono remove um.".
- **AC-3 The owner.** Given João, an owner, on the same contract, when he chooses "Remover", then the window says "O contrato está encerrado. O arquivo contrato-901-2026-1.pdf é apagado de vez e não há como recuperá-lo. O contrato continua."; confirmed, the row becomes "Via removida por João em 30/12/2026." and, when it was the last, the contract reads "Sem via assinada".
- **AC-4 Open contract.** Nothing changes: Ana removes. Given the contract was closed after she opened the page, then her click gets the refusal of AC-1 and the page loads again.
- **AC-5 Reopened.** Given the owner reopened 901/2026, then Ana removes as on any open contract; closed again, she can't.
- **AC-6 Service contract.** The same rule and texts, for whoever has `service_contract:update` and isn't an owner.
- **AC-7 The whole contract.** Given a closed service contract with nothing tied and one copy, when a member with `service_contract:delete` removes it, then 403, "Este contrato está encerrado e tem via assinada, que seria apagada de vez. Só o dono pode removê-lo, pela tela do contrato.", and nothing changes. Without copies, or open, it is accepted as today. The same for purchase and sale until slice 1 of #162 is live.
- **AC-8 Assistant and keys.** On a closed contract the assistant gets the refusal of AC-1 or AC-7, whoever it acts for, and nothing is erased; on an open one it goes on with preview and confirmation. An integration key never removes a copy, as today, and, not being an owner, also gets the refusal of AC-7 (today it can remove the whole contract, and the copies go with it).
- **AC-9 Closed month.** A signed copy belongs to no month: closing or reopening 03/2026 changes nothing here. "Encerrado" is the contract's own closing.
- **AC-10 History and export.** Each removal is in the history as today, with who, when, and the file's name, type, size and SHA-256, never its content. In the export, `anexos_dos_contratos.csv` already brings who removed it and when: no new column.
- **AC-11** Another company's contract or copy answers 404.

## Data that exists and older versions

Nothing saved changes. Copies already removed from closed contracts were erased and don't come back; their line "Via removida por…" stays. No migration and no new stored value: **nothing has to go in the big release**. An older version put back returns to the old rule while it runs.

## Notes for the Architect

- `remove.rs` reads the contract and `mark_removed` updates only the copy's row, so a closing saved in between would let the removal through. Check the closing in the same transaction, with the contract's row locked, as sending does.
- `ForbiddenBecause` carries the text; the assistant's check is the one of `contract/reopen.rs:47`. The whole contract's removal: `contract/remove.rs:141` and `service_contract/remove.rs:67`, where they mark the copies.
- `signed-copies-section.tsx` serves both pages: its source has to say whether the contract is closed.
- Docs to change: `contract-attachments.md` (Removal, and the paragraph "To change" goes away), `service-contracts.md` (signed copies), `contract-signed-copies.md` (Permissions, Closed and removed contracts, open point 3), `contract-and-partner-improvements.md` (AC-41, AC-42), `directive-tracker.md` (2.10).

## Slices (each at most a day)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | The rule on the copy and on the whole contract, purchase, sale and service | `finance` | nothing; if slice 1 of #162 is already live, the whole contract's check is only for service contracts |
| 2 | "Remover" only for the owner on a closed contract, the two lines, the window's text | frontend | 1, in the same release |

**Out of scope:** the notas of a sócio's contract; documents of bills and baixas; recovering an erased copy; making the reopening of a service contract the owner's only; what the assistant may do on an open contract (GER-P10).
