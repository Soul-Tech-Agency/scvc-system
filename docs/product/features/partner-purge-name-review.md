# Review of name matches on a partner's or user's purge

**Status:** ready (questions answered by the user on 2026-11-27); needs the Architect (where the list lives); ported to main 2026-12-03 from `agent/po-rules` · **Backlog:** #91 · **Modules:** `party` (`PartnerPurged`, `UserPurged`), `finance`, `procurement`, `weighing`, `audit`; frontend · **Company kinds:** all

Rules: [finance, Audit (personal data on a partner's purge)](../../../backend/crates/finance/docs/integration.md#audit), [procurement, Typed names](../../../backend/crates/procurement/CLAUDE.md#typed-names), [weighing, Subjects of a `register` record linked later](../../../backend/crates/weighing/CLAUDE.md#subjects-of-a-register-record-linked-later). User decisions of 2026-11-27 (anonymization, and answer A4) in `docs/delivery/decisions.md`.

## Problem

Some texts name a person without his id: manual transactions, accounts, and categories in `finance`; who asked, who bought, and the stores in `procurement`; the names and plates of a ticket's `register` audit record when its aliases were linked only later in `weighing`. A partner's or user's purge anonymizes what is linked by id, never these texts. Records under legal retention (fiscal, financial, payroll) are kept (LGPD art. 16, I).

## User story

- As a company owner, when a partner or a user is purged, I want to see the records that still carry his name as typed text, and anonymize or dismiss each, so that I can answer the person's request without breaking what the law makes me keep.

## Rules (decided)

| Rule | Decision |
|---|---|
| Who reviews | the company's owners (purging a partner is owner-only; the platform admin never reads a company's data) |
| When a list is made | on `PartnerPurged`, in that company; on `UserPurged`, in each company where the user was a member |
| Match | the typed text equals the purged person's name, ignoring upper and lower case, accents, and repeated or edge spaces; no partial or fuzzy match |
| Actions per match | "Anonimizar" (the text becomes `[anonymized]`, audited) or "Descartar" (another person with the same name; nothing changes); never on a record under legal retention, whose match shows "Guarda obrigatória por lei" with no action |
| How long | each match stays until handled or dismissed, at most 90 days from the purge; then it leaves the list and the text stays as it is |
| Under legal retention | financial records (titles, settlements, manual transactions, accounts, categories), fiscal records, payroll records |

## Acceptance criteria

- **AC-1** Given an owner purges partner "João da Silva", when the purge ends, then the company's owners see a list of the records whose typed texts match "João da Silva" ("joao  da silva" and "JOÃO DA SILVA" included), with the module, the record, the field, and the date; the purge itself changes no text.
- **AC-2** Given user "Maria Souza" is purged, then each company where she was a member gets its own list for its owners.
- **AC-3** Given a match in a purchase request (not under legal retention), when an owner chooses "Anonimizar", then that text becomes `[anonymized]` and a change record exists; when he chooses "Descartar", nothing changes and the match leaves the list.
- **AC-4** Given a match in a manual transaction (financial, under legal retention), then it shows "Guarda obrigatória por lei" and offers no action.
- **AC-5** Given 90 days have passed since the purge, then the remaining matches leave the list and their texts stay as they are.
- **AC-6** Only the company's owners see the list; members and the platform admin get 404.

## Out of scope

- Fuzzy or partial matches.
- Linking typed texts to partners or employees by id.

## Open questions

None for the user. Found when porting (2026-12-03): #95 (decided the same day) blocks a partner's purge while he has a grain balance, an open title or an open contract, so the review runs only for partners with none of them; #124 (partner establishments, a possible partner merge, not decided) may need its own rule for a merged partner's typed names.

## Note for the Architect

The list spans `finance`, `procurement`, and `weighing`'s audit records: where it lives (a query per module behind a port, or `audit`) and how the anonymize action reaches each module is an architecture decision.
