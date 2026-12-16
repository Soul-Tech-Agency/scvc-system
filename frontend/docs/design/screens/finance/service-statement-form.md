# Gerar medição (choose, preview, confirm)

**Route:** `/comercial/contratos/servico/{id}/medicoes/nova` · **Layout:** App · **Users:** the office clerk, the owner · **Permission to open:** owner or `service_statement:create`; the header and the list of linked tickets need `service_contract:read` (a member with `service_statement:create` alone sees the page's `ForbiddenState`) · **Company kinds:** grain merchant only

Rules: `docs/product/features/service-contracts.md` (AC-11 to AC-13, AC-16, AC-18; US-3), `docs/adr/0034-service-contracts.md` (D5: preview, confirm, values, error mapping) and `.openapi.yaml` (`finance_service_statement_preview`, `finance_service_statement_register`, `finance_service_ticket_link_list`), `backend/crates/finance/docs/service-contracts.md` (ServiceStatement, Errors of preview, confirm, and link). Patterns: `design-system.md` 6.3, 6.5, 6.6, 6.8, 7.1, 7.2, 7.4, 8, 9. Names: `service-contracts.md`.

## Purpose

A **medição** is the bill of a set of tickets of the contract, frozen at the moment it is confirmed. The clerk bills whenever he wants (S4): the tickets of a period, or the ones he chooses. He first sees a **preview** that is computed exactly as the confirmation will compute it, and then confirms. Confirming creates one conta a receber from the client for exactly the total he saw (AC-13: preview equals confirmed). A statement is never edited afterwards: a wrong one is estornada (`service-statement.md`) and billed again.

Two rules decide the shape of the page:

- **What is confirmed is what was previewed.** The confirmation carries the preview's tickets (never a period), its contract `version`, and its total; if the contract or a ticket changed meanwhile, nothing is billed and the clerk previews again.
- **A ticket that cannot be billed is shown, not hidden, and stays out.** The preview names it, says why, and where to fix it.

```mermaid
flowchart TD
    A["O que cobrar: por período ou tickets escolhidos"] -->|"Calcular prévia"| B["POST /service-statements/preview"]
    B --> C["Prévia: tickets cobráveis, tickets que ficaram de fora, total"]
    C -->|"muda o período, a escolha ou tira um ticket"| D["Prévia desatualizada: Calcular de novo"]
    D --> B
    C -->|"corrige um ticket na balança"| E["Calcular de novo"]
    E --> B
    C -->|"data, categoria e Confirmar medição"| F["POST /service-statements"]
    F -->|"201"| G["toast e a página da medição"]
    F -->|"409 statement_changed"| H["nada foi cobrado: Refazer a prévia"]
    H --> B
    F -->|"422 de um ticket"| I["nada foi cobrado: o ticket aparece na prévia como fora"]
    I --> B
```

## Layout

Desktop, after the preview (period mode):

```
+----------------------------------------------------------------------------------------+
| Contratos de serviço / 001/2026 / Gerar medição                                        |
|                                                                                        |
| Gerar medição · Contrato de serviço 001/2026 · Porto Cereais                           |
| Soja · Soja 2025/26 · peso líquido, antes dos descontos                                |
|                                                                                        |
| 1. O que cobrar                                                                        |
| (•) Por período   ( ) Tickets escolhidos                                               |
| De [ 01/11/2026 ] [cal]   Até [ 15/11/2026 ] [cal]      [ Calcular prévia ]            |
| Entram os tickets vinculados e ainda não cobrados, pesados nesse período.              |
|                                                                                        |
| 2. Prévia                                         Calculada agora. Ainda não foi cobrado nada. |
| 30 tickets · 15.230,00 sc · R$ 22.845,00                                               |
| +--------------------------------------------------------------------------------+     |
| | Ticket  Pesagem      Peso      Umidade        Limpeza        Secagem    Total  [..]|    |
| | 48213   12/11 09:41  30.120 kg 18,5% (4,5 pt) R$ 753,00      R$ 1.356,75 R$ 2.109,75 |  |
| |                      502,00 sc                 502,00 sc × R$ 1,50  502,00 sc × 4,5 pt × R$ 1,00 |
| | ...                                                                            |    |
| +--------------------------------------------------------------------------------+     |
|                                                                                        |
| Ficaram de fora (2)                                                                    |
|  Ticket 48271  [Sem umidade]  Sem umidade medida. Corrija o ticket para cobrar a secagem. [ Corrigir ticket ] |
|  Ticket 48290  [Já cobrado]   Já cobrado em outra medição.                             |
|                                                                                        |
| 3. Confirmar                                                                           |
| Data da medição [ 24/11/2026 ] [cal]     Categoria da receita [ Receita de limpeza v ]|
| A conta a receber de Porto Cereais, de R$ 22.845,00, vence em 24/12/2026.              |
+----------------------------------------------------------------------------------------+
| 30 tickets · R$ 22.845,00            [ Cancelar ] [ Confirmar medição ]                |  <- sticky
+----------------------------------------------------------------------------------------+
```

`max-w-6xl`. The numbers are examples. The page has **one primary button at a time**: "Calcular prévia" until a preview exists and is current, then "Confirmar medição" (the other becomes `outline`).

Phone (360 px): the three parts are stacked sections; each previewed ticket is a block (the code and the date, the weight, the moisture, one line per service with its value, the ticket's total); "Ficaram de fora" is a list under it; the sticky bar shows the total over `Cancelar` and "Confirmar medição", side by side, `h-11`.

## Components

`PageHeader` with `Breadcrumb`, `RadioGroup` (bordered options), `DateInput`, `Table` (with a selection column in "Tickets escolhidos"), `Checkbox`, `Money`, `Quantity`, `DateTime`, `Badge`, `Alert`, `CategorySelect` (income categories), `Button`, `FormActions` with `summary`, `ConfirmDialog` (`simple`, the leave guard), `Skeleton`, `Spinner`, `RequirePermission`.

## 1. O que cobrar

A `RadioGroup` of two options, **"Por período"** (default) and **"Tickets escolhidos"**. Changing the choice or any control of this part after a preview marks the preview **desatualizada** (below).

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| O que cobrar | `RadioGroup`: "Por período" ("Os tickets vinculados e ainda não cobrados, pesados no período."), "Tickets escolhidos" ("Você marca os tickets desta medição.") | yes | Por período | none | chooses `from`/`until` or `ticket_ids` |
| De | `DateInput`; only "Por período" | yes | the contract's `delivery_from` | "Informe a data inicial." · "Data inválida. Use dd/mm/aaaa." | `from` |
| Até | `DateInput`; only "Por período" | yes | today, or `delivery_until` when it is earlier | "Informe a data final." · "A data final não pode ser antes da inicial." | `until` |
| Tickets | the table below; only "Tickets escolhidos" | 1 to 500 | none selected | "Escolha pelo menos um ticket." · "Escolha no máximo 500 tickets." | `ticket_ids` |

The dates are Brasília calendar dates, sent as `yyyy-MM-dd` with no time (`from`, `until`).

**"Tickets escolhidos": the table.** The contract's linked tickets, read from `GET /service-contracts/{id}/tickets` in pages of 100 (the pager of 6.1, 100 per page; the selection is kept across pages and the counter says "{n} selecionados"). Columns: (selection), Ticket, Pesagem, Peso cobrado, Umidade, Situação. A ticket already billed is a disabled row with **Cobrado** and the hidden text "Já cobrado: não pode ser escolhido". "Selecionar os não cobrados desta página" in the header. The weights and the moisture are those of `service-contract.md`. A "Só não cobrados" `Checkbox` above the table (default on) hides the billed rows on the page (**API addition**: a `billed` filter; until it exists the page hides them in what it has read, and a page may be short).

**"Calcular prévia"** (`default`; pending "Calculando…") sends `POST /service-statements/preview` with `{ service_contract_id, from, until }` or `{ service_contract_id, ticket_ids }`.

## 2. Prévia

Appears after the first calculation, with the focus on its `h2`. It is **read-only**: the figures are the API's; the page computes none of them (the lines "502,00 sc × R$ 1,50" are the items' own fields written out, not a second calculation).

**The summary line:** "{n} tickets · {sc} sc · {R$}" (`Quantity` in sc, kilos in the `title`; `Money`) and, at its right, "Calculada agora. Ainda não foi cobrado nada." After a change that makes it stale, "Desatualizada" (below).

**The table** groups the items by ticket (the API sends one item per ticket and per line). Caption "Prévia da medição do contrato de serviço {número}" (hidden).

| Column | Content | API field |
|---|---|---|
| Ticket | the scale's code (a link to `/balanca/tickets/{id}` with `ticket:read`, new tab) | `items[].ticket_id` + the code (**API addition**: `scale_code`) |
| Pesagem | "dd/mm/aaaa hh:mm" | **API addition**: `second_weighing_at` |
| Peso | `Quantity` in kg (whole kilos when the basis is the net weight, the grams as a decimal when it is the final weight) over the sacas | `basis_weight_grams` |
| Umidade | only when the contract has a per-point line: "18,5%" and, under it, "4,5 pontos" (`moisture_points`) or "sem pontos" when 0 | `measured_moisture`, `moisture_points` |
| One column per service of the contract ("Limpeza", "Secagem") | the item's `value` (`Money`) and under it, in `text-muted-foreground`, the way it was worked out: "502,00 sc × R$ 1,50" (per saca), "30,12 t × R$ 95,00" (per tonne), "502,00 sc × 4,5 pontos × R$ 1,00" (per point). The first number is the basis weight in sacas or tonnes (2 decimals; display only) | `service_type`, `pricing`, `price`, `value` |
| Total do ticket | the sum of the ticket's items (display) | sum of `value` |
| (Ações) | "Tirar da medição" (a `ghost` icon button named "Tirar o ticket 48213 da medição"): see below | |

- The footer row of the table is the total: "Total da medição" in sc and in R$, equal to the API's `total` (the page shows the API's total, and the sum of the visible items agrees; if it ever did not, the API's is the one shown).
- **A note under the table:** "Os valores são calculados com o peso em gramas. Os sacas na tela são arredondados." (7.2).
- **"Tirar da medição":** the clerk leaves a ticket out (a dispute, a doubt). The page asks the preview again with `ticket_ids` = the billable ones minus the taken-out ones (the mode becomes "Tickets escolhidos" with the selection set), and a chip says "Você tirou {n} tickets desta medição" ("Você tirou 1 ticket desta medição" for one) with "Voltar a incluir". The ticket is not unlinked: it stays unbilled for the next medição. The recalculation is automatic and one at a time ("Recalculando…"), and the total changes with it. This is why the confirmation can carry `ticket_ids` and the old total never meets a new list.
- **A truncated period (`truncated: true`):** an `Alert` info above the table: "A medição pega no máximo 500 tickets por vez, pela data de pesagem. Há mais tickets neste período: confirme esta e gere outra medição para o resto."
- **A zero total:** an `Alert` info under the summary: "O total é R$ 0,00. A medição é registrada e não cria conta a receber."
- **Nothing billable** (`billable_ticket_ids` is empty): the table is replaced by an `Empty` (`Receipt`, "Nenhum ticket para cobrar", "Nenhum ticket vinculado e ainda não cobrado foi encontrado {no período | na escolha}. Confira o período ou vincule mais tickets.", button "Sugerir tickets" with `service_contract:update`); "Ficaram de fora" still shows if there are any, and "Confirmar medição" is disabled.

### Ficaram de fora

`h3` "Ficaram de fora ({n})", the list of `flagged` tickets (shown whenever it has entries, above the confirmation). **A ticket that is out is out of the whole medição, the other services included**: the page says so in the line under the heading: "Estes tickets não entram nesta medição, em nenhum serviço. Corrija o motivo e calcule de novo, ou deixe-os para depois." Each entry: the code, a badge with the reason, one line of text, and the way to fix it:

| API `code` | Badge | Text | Action |
|---|---|---|---|
| `ticket_not_linkable` | **Não pode ser cobrado** (`destructive`, `XCircle`) | "Confira se o ticket é uma entrada lançada no estoque, com peso, do cliente e do produto do contrato." | "Ver ticket" |
| `ticket_not_linked` | **Fora do contrato** (`warning`, `Link2Off`) | "Este ticket não está vinculado a este contrato de serviço." | "Ver ticket" |
| `ticket_billed` | **Já cobrado** (`outline` neutral, `Receipt`) | "Este ticket já foi cobrado em uma medição." | none in v1 ("Ver medição" is not in v1: the preview's flags carry no statement id; follow-up for the API) |
| `ticket_without_moisture` | **Sem umidade** (`warning`, `TriangleAlert`) | "Este ticket não tem umidade medida. Corrija o ticket, ou marque o código de umidade da balança, para cobrar a secagem." | "Corrigir ticket" (`/balanca/tickets/{id}/corrigir`, `ticket:update`), "Ver códigos de desconto" (`discount_alias:read`) |
| `ticket_moisture_ambiguous` | **Não cobrável** (`warning`, `Ban`; the same badge as the contract's ticket list) | "Não foi possível ler a umidade deste ticket: há mais de um desconto marcado como umidade ou o valor está fora de 0 a 100%. Corrija na balança para cobrar a secagem." (the API sends only the code, so the screen cannot say which of the two causes it is; the contract's ticket list does) | "Ver ticket" (`ticket:read`), "Corrigir ticket" (`/balanca/tickets/{id}/corrigir`, `ticket:update`), "Ver códigos de desconto" (`discount_alias:read`) |

The texts are the ones of the API's refusals (`service-contract-messages.md`), so the preview and the confirmation say the same. After fixing a ticket on the scale (another page), "Calcular de novo" (a `secondary` button in this part) reads it again.

## 3. Confirmar

Shown once a preview exists with something billable. One `FieldGroup`:

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Data da medição | `DateInput`, **not in the future** | yes | today | "Informe a data da medição." · "Data inválida. Use dd/mm/aaaa." · "A data da medição não pode ser no futuro." | `issued_on` |
| Categoria da receita | `CategorySelect` of the company's **income** categories (not removed) | yes | the single service of the contract, when it has only one line: "Receita de limpeza" (cleaning) or "Receita de secagem" (drying), if that category exists; with both lines, none | "Escolha a categoria da receita." · from the API (`invalid` on `category_id`, or `category_kind_mismatch`): its message | `category_id` |

- The categories "Receita de limpeza" and "Receita de secagem" exist if the company's first service contract created them; the user can use any other income category (S13). The "default" is a suggestion that follows the contract's lines; it is **not a price** and the user can change it. With both services there is no default, because one conta carries both and the choice is the user's.
- **The echo line** (display only, polite, the API creates the conta): "A conta a receber de {cliente}, de {total}, vence em {data}." with the date worked out from the contract's payment and the chosen "Data da medição": days after it, the fixed date (never before it), or the same day for "No dia da medição". With a zero total: "Com total de R$ 0,00 não é criada conta a receber."
- **The preview's data is never edited here:** the date and the category are not part of the preview, so changing them does not make it stale.

**"Confirmar medição"** (the page's primary once the preview is current; pending "Confirmando…"; disabled while the preview is stale, absent, empty, or being recalculated; the whole form is a `fieldset` that becomes `disabled` while it runs; it never submits twice). It sends `POST /service-statements` with `{ service_contract_id, contract_version, ticket_ids, issued_on, category_id, total }`, where `contract_version`, `ticket_ids` (the preview's `billable_ticket_ids`, 1 to 500), and `total` are the preview's. There is no second confirmation dialog: the preview is the confirmation, and the sticky bar names the total beside the button.

**On 201:** toast "Medição confirmada." and the page goes to the statement's page (`service-statement.md`), where the conta is. Focus goes to its `h1`.

## When the preview is no longer the truth

| Case | What the page does |
|---|---|
| The clerk changes the mode, the dates, the selection, or takes a ticket out after calculating | the preview gets the `Alert` info "Você mudou a escolha. Calcule a prévia de novo." and the badge **Desatualizada** in its heading, at `opacity-60`; "Confirmar medição" is disabled; "Calcular prévia" is the primary again |
| 409 `statement_changed` on confirm | nothing was billed. `Alert` destructive above the bar: "O contrato mudou desde a prévia (preços, tickets ou medições), ou o total não bate. Nada foi cobrado. Refaça a prévia e confira os valores." with the button **"Refazer a prévia"**: it asks the same preview again, and if the total changed, an `Alert` info says "O total mudou de {antes} para {agora}. Confira e confirme de novo." The confirm stays disabled until the new preview is on screen |
| 422 of a ticket on confirm (`ticket_not_linkable`, `ticket_not_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous`, with `ticket_id`) | nothing was billed. `Alert` destructive: "Nada foi cobrado. O ticket {código}: {mensagem da API}" with **"Refazer a prévia"**; the ticket then appears in "Ficaram de fora". `{código}` is the ticket's code from the preview |
| 422 `service_contract_closed` | `Alert` destructive: the API's message and the button "Voltar ao contrato" ("Reabrir contrato" too, with `service_contract:update`: it opens the confirmation of `service-contract.md` here, and on success the page asks the preview again) |
| 404 (the contract was removed) | the not-found state |
| 422 `invalid` on `issued_on`, `category_id`, or `total` | under the field; `total` (overflow): the API's message in an `Alert` |
| 403 | toast with the API's message and the permissions are refreshed |
| network failure | `Alert` "Sem conexão com o servidor. Confira a internet e tente de novo." and nothing is lost; the confirmation may have reached the server, so "Refazer a prévia" will show the tickets as "Já cobrado" if it did |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the header, then the skeleton of the first part |
| Calculating | the preview part shows a skeleton and "Calculando…" (`aria-busy`); the button is pending |
| Preview error | `Alert` destructive with the API's message and "Tentar de novo"; a 422 `invalid` on `from`/`until`/`ticket_ids` goes under its field |
| The contract has no linked ticket | `Empty`, icon `Link2`, title "Nenhum ticket vinculado", text "Vincule os tickets do cliente antes de gerar a medição.", button "Sugerir tickets" |
| Closed contract | by address: `Alert` info "Este contrato de serviço está encerrado e não aceita novas medições. Reabra o contrato para cobrar de novo." (for whoever can reopen: owner or `service_contract:update`; for any other member "Este contrato de serviço está encerrado e não aceita novas medições. Alguém com permissão precisa reabrir o contrato para cobrar de novo."; RA-10, approved 2026-12-16; no variable parts) with "Voltar ao contrato" and, with `service_contract:update`, "Reabrir contrato" (after it, the page opens as a normal one) |
| Not found | 6.7, "Voltar para contratos de serviço" |
| A farm (by address) | `NotAvailableState`, no API call |
| No permission | `ForbiddenState` |

## Responsive

360 px: the three parts are sections one under the other; the period's two dates are stacked; "Calcular prévia" is full width; each ticket of the preview is a block; the sticky bar carries the total. From 768 px the preview is the table; between 768 and 1279 px "Pesagem" goes under the ticket's code. No sideways scroll at 320 px.

## Accessibility

- The three parts are `h2`s ("O que cobrar", "Prévia", "Confirmar"); the preview table has its caption; "Tirar da medição" is named by its ticket.
- The result of "Calcular prévia" is announced politely once: "Prévia calculada: {n} tickets, {total}. {m} ficaram de fora." (singular for 1: "1 ticket", "1 ficou de fora"; see `service-contract-messages.md`) The focus goes to the preview's `h2`. A stale preview is announced ("A prévia está desatualizada.") and the disabled button says why (`aria-describedby` to the stale alert).
- Badges are words with icons. The total in the bar is text, and its change after a recalculation is a polite status.
- The "Ficaram de fora" list is a `ul`; every action names its ticket ("Corrigir o ticket 48271").
- Dates are typed first (the calendar is the alternative), as 7.5.

## Acceptance criteria covered

AC-11 (preview: the version, the flags per ticket, the billable tickets, per ticket and line the weight, sacas or tonnes, moisture and points, the value, and the total; 1 to 500 tickets or a period of at most 500, with `truncated`), AC-12 (the moisture: the flag for no moisture, and "Não cobrável" for two marked moisture discounts or a moisture above 100, final rule), AC-5a (reopen from the closed-contract alert), AC-13 (confirm carries the version, the tickets, `issued_on`, an income category, and the total; `statement_changed`; a ticket refused now; a closed contract; nothing written in any of these; preview equals confirmed), AC-16 (the per-point line shows its points and the sacas it multiplies), AC-18 (the statement's value is shown apart from how it is paid: the page shows the total and, separately, the conta that carries it; nothing about payment in grain), AC-24 (`service_statement:create`).

## Open points

- The preview's items and flags carry only ids today. The screen needs the ticket's code and weighing time to be usable (`service-contract-messages.md`, "What the screens need from the API").
- "Tirar da medição" is a design choice (not in the ACs): it only builds a new `ticket_ids`; no rule changes. If it is not wanted, the clerk narrows the period or picks the tickets.
