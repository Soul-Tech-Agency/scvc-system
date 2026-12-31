# ADR 0056: The technical supplier group of the NF-e (CSRT)

**Status:** accepted (user, 2026-12; for now, only Paraná).
**Sources:** NT 2018.005 v1.52, sections 2.1 to 2.4, 3.7, 4.4 and 4.6; [Receita/PR, CSRT](https://sped.fazenda.pr.gov.br/NFe/Pagina/CSRT); [NPF 62/2023, item 2.8](https://www.sefanet.pr.gov.br/dados/SEFADOCUMENTOS/103202300062.pdf).
**Rules in force:** [fiscal, The technical supplier](../../backend/crates/fiscal/docs/issuing.md#the-technical-supplier-infresptec).

## Context

Paraná refuses an NF-e without `idCSRT` and `hashCSRT` in `infRespTec` (975), in homologation since 2026-01-19 and in production since 2026-02-23. The code (CSRT) is a secret between the state and the system's supplier, not of the company that issues.

## Decision

- **The supplier's data and codes are server secrets, in the environment**, one id and code per environment of Paraná. No table, screen, or migration: the companies have nothing to fill in, and a code in the database would reach backups and exports.
- **A configuration missing or half filled never stops the startup.** The API logs the name of each variable, never its value, and refuses only the notes of Paraná that need it, before a number is taken.
- **The issuer's state decides**, from the fiscal profile. Other states' XML does not change.
- **The gateway adds the group while it builds the XML**, so the hash is always of that note's access key. A signed XML is never rebuilt.
- **The hash is the library's** (`fiscal-core`): Base64 of the 20 binary bytes of SHA-1 over the code followed by the access key. The note's own example is a test.

## Rejected

| Option | Why |
|---|---|
| stop the startup on an invalid value, as `CERTIFICATE_KEY` | a typo would take down every company, also outside Paraná |
| send the group without the code to every state | changes São Paulo's XML, and nobody asked for it |

## Consequences

- Another state that asks for a code needs its own variables and its state added in `technical_supplier.rs`.
- **AM, MS, PE, SC, and TO also require the group** (NT 2018.005 v1.52, rule ZD01-10, refusal 972), in production since 2019-06-03. The user chose only Paraná for now, so a company that issues from one of them has its notes refused by SEFAZ until the state is added.
- Changing a code needs a Deploy. The order is in `docs/deploy/easypanel.md`.
