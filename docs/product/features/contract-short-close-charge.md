# Charging the difference of a contract closed short (backlog #148)

**Status:** the API part of slice 2 (`missing`) in code; the origin (slice 1) goes out one release before slice 3, and the rest waits for Q1 and Q2 · **Track:** Full (money, migration) · **Modules:** `finance`, `mcp`, frontend · **Company kinds:** both (a farm has sale contracts only) · **Rules:** [finance, Contract](../../../backend/crates/finance/docs/contracts.md#contract), [Barter](../../../backend/crates/finance/docs/contracts.md#barter), [Titles](../../../backend/crates/finance/docs/titles-and-settlements.md) · Related: [harvest-position-delivered](harvest-position-delivered.md) (#114), [contract-by-value](contract-by-value.md) (#149)

## Problem

A contract is closed with less grain than agreed and nothing in the system records what one side owes the other for it. Decided by the user (2026-12-27): "se encerrar um contrato com menos entrega a gente pode cobrar a diferença". "Pode" is an option at the closing, **never automatic**.

## What happens today

| Where | Today |
|---|---|
| `CloseContractUseCase`, `backend/crates/finance/src/application/usecases/contract/close.rs` | sets `closed_at` with `contract:update`; no body, no money, no warning of what is missing; closing again changes nothing |
| `CloseContractDialog`, `frontend/src/features/finance/components/contract-dialogs.tsx` | one text, "Esta ação não pode ser desfeita."; doesn't say how much is missing |
| Reopening | **doesn't exist** for purchase and sale contracts (only for service contracts and the sócios' contracts) |
| Barter | the inputs' payable stays open in money, on its own date; "Troca não quitada: {n} sacas" (rule decided 2026-10-27; this part isn't built) |
| Advances | the system has no advance on a grain contract; one paid is a manual payable or lançamento, not tied to the contract |
| Title origins: `enterprise/value_objects/title_origin.rs`, `titles_origin_check` | none for this charge |

## Who owes whom

| Contract | Who delivers | Closed short because | Who owes | Title |
|---|---|---|---|---|
| Purchase | the producer | he didn't deliver | the producer owes the company | receivable |
| Sale | the company | the company didn't deliver | the company owes the buyer | payable |
| Sale | the company | the buyer didn't take the grain | the buyer owes the company | receivable |

Only the first row is certain from the user's words ("a gente pode cobrar"). The sale rows are **Q2**: the words were an answer about the farm's **sale** contracts, where the default debtor is the company itself. The system never guesses the reason.

## User stories

- As the owner, I want to charge a producer for what he didn't deliver when I close his contract, so that the loss doesn't stay with me.
- As the owner, I want to close a contract short without charging, so that a good relationship isn't billed by the system.
- As whoever controls the accounts, I want the charge in the contas with its contract, so that I know where it came from.

## Acceptance criteria

Example: João's purchase contract 004/2026, 1.000 sc at R$ 110,00, 700 delivered; lousa at the closing R$ 125,00.

Certain:

- **AC-1** Given 300 sc missing, when the contract is closed, then the dialog says "Faltaram 300,00 sc" and offers the charge **unmarked**; closing without marking it works as today and creates no title.
- **AC-2** Given a complete or over-delivered contract, then the option doesn't appear, and the API refuses a charge: 422 `invalid`, "O contrato não tem diferença a cobrar.".
- **AC-3** Given João's charge marked, then the contract closes and **one receivable from João** is created in the same transaction; if either fails, nothing is saved.
- **AC-4** The title names its contract ("Diferença do contrato de compra 004/2026: 300,00 sc não entregues"), links to it and back, and is a normal one: listed, paid, exported.
- **AC-5** Given the same close sent twice, or two at once, then there is one charge only.
- **AC-6** The charge touches no stock, delivery, price, link, margin, or broker's commission.
- **AC-7** Given the contract already closed, before or after the release, then nothing is charged and no figure changes.
- **AC-8** Given a delivery reversed after the closing, then the charge's value doesn't change by itself.

Proposed from existing rules, **not decided** (the coordinator tells the user; a "no" changes the text here):

- **AC-9** Due date typed, starting with today, never before the closing day. The title is always dated the day of the closing, so it never falls in a closed month; its baixa follows the period lock as any other (`period_closed`).
- **AC-10** Permission: `contract:update` to close, as today; with the charge, `title:create` too; without it the option isn't shown and the API answers 403, contract still open.
- **AC-11** "Não cobrar" (#140) works on the receivable: owner only, with a reason, reversible. It doesn't exist for a payable.
- **AC-12** A charge made by mistake is cancelled with "Cancelar cobrança", only while it has no baixa (`title_has_settlements`); the contract stays closed.
- **AC-13** Barter: the undelivered sacas of the troca aren't charged again, since the inputs' payable already stays open for them; the dialog shows both parts ("Da troca: 200,00 sc, já em aberto na conta dos insumos").
- **AC-14** Advances: nothing is offset by itself. The dialog says "Adiantamentos já pagos não são descontados aqui.".
- **AC-15** Several buyers on a sale contract: the charge is the principal's.
- **AC-16** Only at the closing. A contract closed earlier without the charge gets a manual title.

On Q1 (value) and Q2 (sale contract):

- **AC-17** (Q1, a) Given João's contract, then the value starts at 300 × (125,00 − 110,00) = R$ 4.500,00, shown with its account, and can be changed; above 0. When the lousa isn't above the price, the contract has no price (a fixar), or there is no lousa, the field starts empty and is typed.
- **AC-18** (Q2, a) Given a sale contract, then whoever closes chooses "O comprador deve para nós" (receivable) or "Nós devemos ao comprador" (payable), with neither preselected.

Assistant and keys:

- **AC-19** The assistant's preview of a close always shows how much is missing; with a charge, also who owes whom, the value, and the due date; without, "Sem cobrança da diferença." It never adds a charge the person didn't ask for. Both follow AC-10.

## Texts (pt-BR)

| Where | Text |
|---|---|
| Option | "Cobrar a diferença" · purchase: "Cria uma conta a receber de {produtor}." |
| Account line | "300,00 sc × (R$ 125,00 da lousa − R$ 110,00 do contrato)" |
| Fields | "Valor da diferença" · "Vencimento" |
| Errors | "Informe um valor maior que zero." · "O vencimento não pode ser antes de hoje." |
| Done | "Contrato encerrado. Cobrança de R$ 4.500,00 criada." |

## Data model (for the Architect; additive only)

- A new title origin (e.g. `contract_shortfall`, `origin_id` = the contract). `titles_origin_check` is widened the way migration `20261226100600` did; `titles_origin_key` already guarantees one live charge per contract.
- What was charged, kept on the closing: sacas missing, contract price, lousa, value, direction, who. Nullable; old contracts stay empty.
- Two system categories, one income and one expense, created when first needed as `Comissão de corretagem` is.
- Contract `remove` refuses a contract with a live charge: today it only looks at allocations and fixations, and the charge's title would be left without its contract.
- If "reabrir contrato" is ever built, it must refuse while a charge is live.

## Compatibility

Old screen, new API: no body, closes as today. **New screen, old API: the charge would be ignored and the contract closed for good without it.** The API goes out first, and the screen confirms the charge from the answer, not from what it sent.

## Slices

| # | What | Files | Needs | Can run beside |
|---|---|---|---|---|
| 1 | Origin, categories, migration, title description (AC-4), and `remove` refusing a contract with a live charge. The origin is a new value in a closed list, so it goes out **one release before** slice 3, only read (2026-12-27; it replaces "in the same release"), and with it slice 3's migration (what was charged, kept on the closing): with a migration left in slice 3, there would be no version to go back to | `finance`: `title_origin.rs`, `category.rs`, `contract/remove.rs`, migration, export labels | the Architect; Q1 | the designer; #114 |
| 2 | The dialog says how much is missing (first part of AC-1), from the contract's `missing`; no charge | `contract-dialogs.tsx`, `contract-page.tsx`, `contracts-page.tsx` | the designer; **no answer needed** | 1 |
| 3 | Close with the charge, purchase contracts (AC-1 to AC-17) | `contract/close.rs`, `infra/http/contract.rs`, `unit_of_work.rs` | 1, Q1 | — |
| 4 | Sale contracts (AC-13, AC-15, AC-18) | the same | 3, Q2 | — |
| 5 | "Cancelar cobrança", export, preview (AC-12, AC-19), integration | `finance`, `mcp/src/enrichers.rs`, `openapi.json`, `schema.ts` | 3, 4 | — |
| 6 | The option on the screens | `contract-dialogs.tsx`, `api/contracts.ts`, `title` pages (origin label) | 5, the designer | #149's screens, except the same files |

## Out of scope

Automatic charges; interest and fines; reopening a contract; the note of the charge (the accountant); the sócios' and service contracts. Contracts by value (#149) take this charge in their own slice 10, after this one is live: the user accepted it for "Preço fixo" (2026-12-27), see [Charging the difference](contract-by-value.md#charging-the-difference).

## Open questions

1. **Q1. How is the difference calculated?** (a, **recommended**) missing sacas × (lousa of the day − contract price), as a suggestion that can be changed: charges the real loss; without a gain in price the value is typed. (b) missing sacas × the whole contract price: a much higher charge (R$ 33.000,00 in the example) for grain that was never paid. (c) always typed: simplest, no suggestion and more mistakes.
2. **Q2. In a sale contract, who owes?** (a, **recommended**) whoever closes chooses, each time. (b) always the company owes the buyer: wrong when the buyer gave up. (c) no charge on sale contracts: ships sooner, and the farm, which has only sale contracts, doesn't get it.
