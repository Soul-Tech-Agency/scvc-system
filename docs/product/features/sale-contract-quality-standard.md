# Quality standard (classification) on sale contracts

**Status:** ready · **Modules:** `finance` (contracts; reads `inventory` through `ProductCatalog`) · **Company kinds:** `Farm`, `GrainMerchant` (as `finance`)

Rules: [finance, Quality standards](../../../backend/crates/finance/docs/quality-standards.md) (QualityStandard, QualityItem, On a sale contract), [Contract](../../../backend/crates/finance/docs/contracts.md#contract), [Contract usecases](../../../backend/crates/finance/docs/contracts.md#usecases), [Audit](../../../backend/crates/finance/docs/integration.md#audit), [Public queries](../../../backend/crates/finance/docs/integration.md#public-queries).

> **Changed** (user, 2026-12-24, improvement round item 2): the screens of the company's standard were removed, and a new sale contract no longer copies it. A contract has only the items typed on it; contracts already registered keep theirs. This replaces the row "A new sale contract", AC-2 (without `quality_items`, no items) and AC-4.

## Problem

The user:

> "O laudo de classificação é padronizado e tem que estar nos contratos. Eu posso alterar, mas é para ser um padrão. Isso afeta só os contratos de venda."

Evidence: their contract model says "Umidade até 14,00%; Sem impurezas; Grãos ardidos e avariados: até 8,00% no total". A laudo, issued per load by the classifier, lists Umidade, Esverdeados, Total de Avariados, Matérias Estranhas e Impurezas, Ardidos e Queimados, Mofados, Queimados, Germinados/Imaturos/Chochos, Partidos/Quebrados/Amassados, Fermentados, Insetos Vivos, Temperatura, Quantidade de Sementes Tóxicas, Insetos (sim/não), Sementes Tóxicas/Restritivas (sim/não), and, for soy, "Tipo de Produto: DECLARADO INTACTA". Today a contract has only free `notes`.

## Decisions

| Topic | Decision | Where |
|---|---|---|
| Scope | only the standard on the contract; each load's laudo is backlog #30 | the topic file's intro |
| The company's standard | one per product | QualityStandard |
| Item kinds | a maximum with its unit (%, °C, unidades), yes/no, or a text; no minimums | QualityItem |
| A new sale contract | starts with a copy of its product's standard, changeable on that contract | On a sale contract |
| Changing a contract's standard | any time while the contract is open, audited | On a sale contract |
| Purchase contracts | none | On a sale contract |
| Who keeps the standard | a permission the owner grants (`quality_standard:update`) | Usecases |
| Printing the contract | later, a feature of its own | — |

## User stories

- As an owner or a member I trust, I want to set our classification standard once per product, so that every sale contract carries the same terms.
- As a grain trader, I want a new sale contract to start with the standard, and to change it for that buyer, so that I don't retype it and can still negotiate.
- As a grain trader, I want to see a sale contract's standard when I plan its loads, so that I ship grain within its limits.

## Acceptance criteria

- **AC-1** Given a member with `quality_standard:update`, when he sets the soybean standard as `Umidade` máximo 14,00 %, `Matérias estranhas e impurezas` máximo 0,00 %, `Ardidos e avariados (total)` máximo 8,00 %, `Insetos vivos` não, and `Tipo de produto` `Declarado Intacta`, then the standard keeps those items in that order ([QualityStandard](../../../backend/crates/finance/docs/quality-standards.md#qualitystandard), [QualityItem](../../../backend/crates/finance/docs/quality-standards.md#qualityitem)).
- **AC-2** Given that standard, when a sale contract of soybean is registered without `quality_items`, then it starts with a copy of them; with `quality_items` in the request, it takes those ([On a sale contract](../../../backend/crates/finance/docs/quality-standards.md#on-a-sale-contract)).
- **AC-3** Given that contract, when the trader changes `Umidade` to 13,00 % on it, then the contract has 13,00 % and the company's standard keeps 14,00 %; the change is in the contract's audit.
- **AC-4** Given contracts registered with the standard, when the standard changes, then those contracts keep their items, and only contracts registered from then on take the new ones.
- **AC-5** Given a product without a standard, then its new sale contracts start without one, and items can be typed on the contract.
- **AC-6** Given a closed sale contract, when someone changes its items, then 422 `contract_closed`; an open one with deliveries can change.
- **AC-7** Given a purchase contract, when the request carries `quality_items`, then 422 `invalid` on `quality_items` ("Só contratos de venda têm padrão de classificação.").
- **AC-8** Given an item without a name, with a control character, or past 200 characters, then 422 `invalid`; two items of the same name (ignoring case) answer 422 `invalid` ("Este item já está no padrão."); a maximum below 0, a percentage above 100, more than 2 decimal places, a text item without text, or more than 50 items answer 422 `invalid`; a product outside `Grain` answers 422 `product_not_grain`.
- **AC-9** Given the sale contracts in production at release, then they have no items and nothing else about them changes; an update may give them a standard ([production data](../../../backend/docs/production-data.md)).
- **AC-10** Given a member without `quality_standard:read` or `quality_standard:update`, then he can't read or change the company's standards (403); a contract's items follow `contract:create`, `contract:update`, and `contract:read` ([finance permissions](../../../backend/crates/finance/CLAUDE.md#this-modules-permissions)).
- **AC-11** The audit records of the standard and of a contract mark the items' names and texts as personal fields; the data export adds `padroes_de_classificacao.csv` and `classificacao_dos_contratos.csv` to `financeiro/` ([Audit](../../../backend/crates/finance/docs/integration.md#audit), [Public queries](../../../backend/crates/finance/docs/integration.md#public-queries)).

## Out of scope

- Each load's laudo and comparing it with the limits (backlog #30).
- Discounts or price changes when a load is outside the standard.
- The standard on purchase contracts or on spot sales.
- Printing the contract document.

## Notes for the team

- Additive only: new tables `finance.quality_standard_items` and `finance.contract_quality_items`.
- `weighing` already keeps what a scale measured on a ticket (`measured_value`, e.g., the moisture): #30 may compare an outbound ticket's measures with its sale contract's limits.
