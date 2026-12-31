# Contratos

**Route:** `/comercial/contratos` · **Layout:** App · **Users:** the grain buyer and the office clerk (what was agreed, what is missing), the owner or manager (what is covered and what the margin is); read-only for anyone with only `contract:read` · **Permission to open:** owner or `contract:read`; the actions need `contract:create`, `contract:update`, `contract:delete`, `fixation:create`, `purchase:create`, `contract_link:create` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/contracts.md` (Contract, Fixation, ContractLink, Contract, Fixation, and ContractLink usecases), `docs/product/features/contract-payment-modalities.md`, `backend/crates/finance/docs/stock-and-pricing.md` (Pricing, Titles). Contract: `src/infra/http/contract.rs` (`finance_contract_*`). Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 6.9 (contracts), 6.12, 7.1, 7.2, 7.12, 8.

> **Totals block (#70):** between the filter bar and the table the page shows "Totais dos contratos" **as one 44 px summary line with "Ver totais" (collapsed by default, user decision 2026-11-05; the table sits right under the filters)** ("Ver totais" opens the block: sale, purchase, and the situation per safra and product; a farm sees sale only). It follows the filters of this list; its layout, states, and 360 px version are in `contracts-totals.md`, and it is not the coverage bar ("Coberto/Descoberto" here, "Mais venda/Mais compra" there).

> **Tabs (#84, provisional):** on a cerealista the page is the first tab, "Compra e venda", of a `SectionNav` under the `PageHeader` whose second tab is "Prestação de serviço" (`service-contracts.md`; `system/navigation.md`, "The entry Contratos"). The bar is drawn only when the member may read both lists; a farm and a member with only `contract:read` see the page as drawn below, with no bar.

## Purpose

The company buys grain from producers and sells it to buyers, and part of it is agreed ahead, in a contract, for one harvest (safra): "Produtor A traz 500 sacas de Soja 2025/26 a R$ 60,00" and "Empresa B compra 10.000 sacas de Soja 2025/26 a R$ 65,00". The list shows each contract with the three things people ask: how much was delivered, how much of it is covered by the other side, and what the margin is.

A contract does not move stock or money by itself. Each delivery (a purchase, or a sale that follows the stock) is priced and charged by the contract it is allocated to. The contract's page (`contract.md`) has its deliveries, fixations, and links.

## Layout

Desktop:

```
+--------------------------------------------------------------------------------------------------------+
| Contratos                                                                    [ + Novo contrato ]       |
| 14 contratos                                                                                           |
| Compras e vendas de grão combinadas para uma safra. O contrato define o preço e quando cada entrega     |
| é paga ou cobrada.                                                                                     |
|                                                                                                        |
| [ (lupa) Buscar pelo número do contrato   (x) ]                                                        |
| [ Situação: Abertos v ] [ Tipo: Todos v ] [ Safra: Todas v ] [ Produto: Todos v ]                      |
| [ Parceiro: Todos v ] [ Pagamento: Todos v ] [ Corretor: Todos v ]                   Limpar filtros    |
| +----------------------------------------------------------------------------------------------------+ |
| | Contrato                 Preço              Entregue             Cobertura           Margem bruta  Situação [..] | |
| |----------------------------------------------------------------------------------------------------| |
| | 004/2026 · Empresa B     R$ 65,00 / sc      0,00 de 10.000,00 sc  [barra] 5%           R$ 5,00 / sc [Aberto] | |
| | [Venda] Soja · Soja 2025/26  A prazo · 30 dias  [barra]           500 de 10.000 sc    R$ 2.500,00 no total | |
| | 011/2026 · Produtor A    R$ 60,00 / sc      0,00 de 500,00 sc     [barra cheia]      R$ 5,00 / sc [Aberto] | |
| | [Compra] Soja · Soja 2025/26  Sobre rodas   [barra]               Com destino        R$ 2.500,00 no total | |
| | Ana                      [A fixar]          200,00 de 500,00 sc   [vazia] Sem destino       —       [Aberto] | |
| | [Compra] Soja · Soja 2025/26  Lousa + R$ 1,00 / sc · por fixação, no dia  [barra]  0,00 de 500,00 sc | |
| +----------------------------------------------------------------------------------------------------+ |
| 1–14 de 14                                                                                             |
+--------------------------------------------------------------------------------------------------------+
```

The first column has two lines: the contract's number and the partner's name as the link to the contract ("004/2026 · Empresa B", `contract.md`, "How a contract is named"; a contract registered before numbers existed has the partner's name alone and the words "sem número" in `text-muted-foreground` beside the kind badge), and below it the kind badge (Compra or Venda) with "{produto} · {safra}" in `text-muted-foreground`; a contract that has a broker adds a third line in `text-muted-foreground`, "Corretor {nome}" (`brokerage.broker_name`; "Corretor removido" when the name is `null`). "Preço" has the price per saca ("R$ 65,00 / sc") or the badge "A fixar" (with, for a purchase contract, "Lousa + R$ 1,00 / sc" under it); below it the payment in short form (told in `contract-form.md`, "How the payment is told"). "Entregue" is "{entregue} de {quantidade} sc" with a `Progress` bar under it (decoration; the numbers are the information); for a contract a fixar it adds the line "Fixado {x} sc". "Cobertura" is, for a sale contract, "Coberto {x} sc de {quantidade} sc"; for a purchase contract, "Com destino {x} sc de {quantidade} sc" (the module's word for a purchase contract is "sem destino" for what is not linked). "Margem bruta" is the margin per saca with the total under it, and a mark when it is partial or there is none (below).

**The margin is gross** and labelled "Margem bruta" (column header, the cell shared with the coverage from 768 to 1279 px, and phone row). Under the list, when it has contracts and the company is not a farm, one line in `text-muted-foreground`: "Margem bruta: Diferença entre o preço de venda e o preço médio de compra. Não desconta frete, secagem, impostos, comissões nem o custo do prazo de pagamento."

**The margin cell** by case (`ContractLink`), decided from the figures of the response: nothing linked (`covered` is 0): "—". Linked and priced on both sides (`margin_per_sack` has a value, `margin_partial` is false): "R$ 5,00 / sc" over "R$ 2.500,00 no total". A side only partly priced (`margin_partial` is true): the same figures with the badge **Parcial** (`warning`), whose `title` says "A margem usa só a parte que já tem preço." Something linked and `margin_per_sack` is `null` (a side with nothing priced): the badge **Preço a fixar** (`info`) and no number. When `margin_total` is `null` and `margin_per_sack` has a value, the quantities are too large for the total to be computed: the per-saca figure shows as usual and the total line reads **Valor muito grande** (7.12), whose tooltip says "O total passa do que o sistema consegue calcular. A margem por saca está certa."

Phone (360 px): the seven filters are in a "Filtros" sheet except "Situação", which stays inline; each contract is a list item:

```
+--------------------------------+
| 004/2026 · Empresa B        [..]|
| [Venda] [Aberto]                |
| Soja · Soja 2025/26             |
| 10.000,00 sc · R$ 65,00 / sc    |
| A prazo · 30 dias               |
| Entregue 0,00 de 10.000,00 sc   |
| Cobertura                       |
| [==-----------------------]     |
| 500,00 de 10.000,00 sc · 5%     |
| Margem bruta R$ 5,00 / sc       |
| [Parcial]                       |
+--------------------------------+
```

## Components

`PageHeader`, `FilterBar` (`SearchInput` for the number, `Select`, `PartnerCombobox`, `ProductCombobox` for grain, `HarvestSelect`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Progress`, `Quantity`, `Money`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Dialog` (the fixation and the link, see Row actions), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is the **open contracts**, newest first, 20 per page. Closed contracts are history and one choice away.

**The search by number.** The office says "o contrato 004/2026", so the list starts with a search box (`SearchInput`, 6.2) that finds a contract by its number: placeholder "Buscar pelo número do contrato", hidden label "Buscar contratos pelo número", and under it the helper "Digite o número inteiro, como 004/2026, e tecle Enter." The API compares the **whole number**, trimmed and without case, so a part of it finds nothing: for that reason this search is **not debounced**; it runs on Enter (and when the clear `X` is used), not while typing. A search by number sets "Situação" to Todos (unless the person chose another), because a contract is found by its number whether it is open or closed. Found nothing: "Nenhum contrato com o número {número}." with "Limpar filtros".

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Número (search) | placeholder "Buscar pelo número do contrato" | the whole number, as typed; applied on Enter | `numero` | `number` |
| Situação | "Situação: Abertos" | Abertos (`open`, default); Encerrados (`closed`); Removidos (`removed`; other columns, `contract-by-mistake.md`); Todos (never the removed ones) | `situacao` (`open`, `closed`, `removidos`, `todos`; "Todos" sends no `status`) | `status` (`open`, `closed` or `removed`) |
| Tipo | "Tipo: Todos" | Todos; Compra (`purchase`); Venda (`sale`) | `tipo` | `kind` |
| Safra | "Safra: Todas" | `HarvestSelect` of any crop, first option "Todas as safras" | `safra` (the id) | `harvest_id` |
| Produto | "Produto: Todos" | `ProductCombobox` limited to grain, first option "Todos os produtos" | `produto` (the id) | `product_id` |
| Parceiro (finds the contract by its principal or any other buyer, #71: the line and the "Inclui {nome}" row note are in `contract-buyers.md`) | "Parceiro: Todos" | `PartnerCombobox`, first option "Todos os parceiros" | `parceiro` (the id) | `partner_id` |
| Pagamento | "Pagamento: Todos" | Todos; A prazo (`term`); Por fixação (`on_fixation`); Sobre rodas (`on_delivery`) | `pagamento` | `payment_modality` |
| Corretor | "Corretor: Todos" | `PartnerCombobox` with the brokers first (6.12), first option "Todos os corretores": the contracts whose **current** brokerage has that broker | `corretor` (the id) | `broker_id` |

The filter `adiantamento=com-saldo` has no control: it comes from the strip of `contract-advances.md` (section 9) and shows as a chip.

The filter "Via assinada" (`assinado`, API `signed`) and the mark in the "Situação" column are specified in `contract-signed-copies.md`. A change in any filter goes back to page 1. "Limpar filtros" puts the situation back to Abertos.

**A filter whose id the screen does not find** (an old link, a record removed): the list is still filtered by that id, and the closed control says so instead of "Todos": "Parceiro: Parceiro não encontrado", "Corretor: Parceiro não encontrado", or "Produto: Produto não encontrado" (shown only after the registry answers that the record does not exist, and only to a member who may read partners or products). The list then shows "Nada encontrado" with its "Limpar filtros", and "Limpar filtros" removes the id. An unknown `safra` is dropped from the URL without a message (Q106).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Contrato | the partner's name as a link to `/comercial/contratos/{id}` ("Parceiro removido" when `partner_name` is `null`); below it the kind badge and "{produto} · {safra}"; and, when there is a broker, "Corretor {nome}"; and, with a balance of advances, its line (`contract-advances.md`, section 9) | left | `partner_name`, `kind`, `product_name`, `harvest_name`, `brokerage.broker_name`, `advance_balance` |
| Preço | "R$ 65,00 / sc", or the badge "A fixar" with "Lousa + R$ 1,00 / sc" for a purchase; below it the payment in short form | left | `pricing`, `price_per_sack`, `premium`, `payment_modality`, `payment_term_days`, `payment_due_on` |
| Entregue | `Quantity` in sacas over the contract's quantity, a `Progress` bar, and "Fixado {x} sc" for a contract a fixar | right, `tabular-nums` | `delivered`, `quantity`, `fixed` (without a `quantity`, see `contract.md`, "A contract without a quantity") |
| Cobertura | the coverage bar and its short text ("250,00 de 1.000,00 sc · 25%", "Nenhuma cobertura", "Coberto"; "Com destino" and "Sem destino" for a purchase), in sacas: `contract-coverage-bar.md` (#63) | right, `tabular-nums` | `covered`, `quantity` |
| Margem bruta | as described above | right, `tabular-nums` | `margin_per_sack`, `margin_total`, `margin_partial` |
| Situação | the badge Aberto or Encerrado | left | `status` (`open`, `closed`) |
| (Ações) | `MoreHorizontal` menu | right | — |

Quantities are in sacas with the kilos in the `title` of the cell (7.2, finance). The order is the API's: latest first (`created_at DESC, id DESC`).

## Row actions

Each item shows only when the member may do it and the contract allows it. The menu button is named "Ações do contrato {número}" ("Ações do contrato com {parceiro}" for a contract without a number).

| Item | Visible when | What it does |
|---|---|---|
| Ver contrato | always | goes to `/comercial/contratos/{id}` |
| Registrar fixação | owner or `fixation:create`; a sale contract a fixar, open | opens the dialog of `fixation-dialog.md` |
| Registrar compra neste contrato (a contract a fixar: "Registrar fixação") | owner or `purchase:create`; a purchase contract, open | goes to `/comercial/compras/nova?contrato={id}` |
| Ligar a contrato de venda (a sale contract: "Ligar a contrato de compra") | owner or `contract_link:create`; open | opens the dialog of `contract-link-dialog.md` |
| Editar | owner or `contract:update`; open (a closed contract is not edited: the list does not offer "Editar" on it, and its edit page is read-only) | goes to `/comercial/contratos/{id}/editar` |
| Encerrar contrato | owner or `contract:update`; open | the confirmation below |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=contract&registro={id}` |
| Remover | owner or `contract:delete`; separated by a `Separator`, `text-destructive`; never disabled | asks the reason, or says what to undo first (`contract-by-mistake.md`) |

**Encerrar confirmation (`simple`):** title "Encerrar {o contrato de venda 004/2026 com Empresa B}?" (the sentence form of `contract.md`, "How a contract is named"; without a number, "Encerrar o contrato de venda com Empresa B?"); text "Ele não recebe mais entregas, fixações nem ligações. O que já foi feito e as ligações continuam no histórico. O dono pode reabrir o contrato depois, com motivo."; buttons "Cancelar" and "Encerrar contrato" (pending "Encerrando…"). When the contract's `missing` is above 0, purchase or sale, the text starts with a line of its own, "Faltaram 300,00 sc." (`font-medium text-foreground`, part of the dialog's description, so it is read with it); exactly one saca reads "Faltou 1,00 sc."; with nothing missing, a rest that shows as 0,00 sc, or `missing` `null`, there is no line. The dialog reads the contract again when it opens (`GET /contracts/{id}`) and shows the known number until the answer comes. On a purchase contract it may charge the difference (below). With a current broker on a percentage and no date, the dialog also has "Data de pagamento ao corretor (opcional)" ("A comissão percentual ainda não tem data. Pode deixar em branco e definir depois."; a half-typed date disables the button); a typed date is saved (`PATCH /contracts/{id}`) before the close (K5). Success: toast "Contrato encerrado." and the list reloads.

**Cobrar a diferença (#148, CON-32), in the same dialog:** only on a purchase contract with a known `missing` above 0 that is not within the tolerance (a contract by value has no `missing`), and only for who has `title:create`. A checkbox "Cobrar a diferença", **unmarked each time the dialog opens**, with the line "Cria uma conta a receber de {produtor}." Marked, it opens:

| Field | Starts with | Below it |
|---|---|---|
| "Valor da diferença" (`MoneyInput`, required) | missing sacas × (lousa in effect − contract price); empty when that isn't above 0, or there is no price, no lousa, or no `board_price:read`. What the person typed is never replaced | the account: "300,00 sc × (R$ 125,00 da lousa − R$ 110,00 do contrato)", only with a suggestion; without one, "Carregando a lousa…" while it loads and "Não foi possível ler a lousa. Digite o valor." when it fails; "Informe um valor maior que zero." |
| "Vencimento" (`DateInput`, required) | today | "O vencimento não pode ser antes de hoje." |

With a balance of an advance, the dialog also says how much stays on the contract (`contract-advances.md`, section 8).

Then "Adiantamentos já pagos não são descontados aqui." "Encerrar contrato" waits for valid fields. The request is `POST /contracts/{id}/close` with `charge: { amount, due_on }`; without the mark it has no body. Success is read from the answer's `shortfall`: "Contrato encerrado. Cobrança de R$ 4.500,00 criada." when the box was marked and the amount is the one sent; another amount, or the box unmarked, means that another person had already closed it with a charge, and reads "Contrato encerrado. Já há uma cobrança de R$ 4.500,00."; when the contract was already closed without a charge, an error toast "O contrato já estava encerrado e a cobrança não foi criada. Para cobrar, registre uma conta a receber." Sending again after a lost answer never charges twice (the API returns what the first one did). `conflict`, `contract_shortfall_unavailable`, `period_closed` and `invalid` show inside the dialog, which stays open with what was typed.

**Remover:** the two windows of `contract-by-mistake.md` (the reason, or what to undo first).

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo contrato (`contract:create`) | goes to `/comercial/contratos/novo` | none |
| Contratos de sócios (`partner_contract:read`, grain merchant only) | goes to `/comercial/contratos-de-socios`; an `outline` button beside "Novo contrato", inside "Mais ações" below 640 px | none |
| Open the list; filter; page | changes the URL, then the query | `GET /contracts?page=&per_page=&kind=&partner_id=&product_id=&harvest_id=&payment_modality=&status=&broker_id=&number=` (`finance_contract_list`; `number` is the whole number, trimmed and without case) |
| Encerrar contrato | the confirmation above | `POST /contracts/{id}/close` (`finance_contract_close`; closing a closed contract changes nothing) |
| Remover | the windows above | `DELETE /contracts/{id}` with `{reason}` (`finance_contract_remove`; the contract's links go with it) |
| Trazer de volta | `contract-by-mistake.md` | `POST /contracts/{id}/restore` with `{version}` (`finance_contract_restore`) |
| Limpar filtros | as above | same list call |

## What the response carries

As built (Q34 and Q42 answered, flat names):

| Part | Fields |
|---|---|
| Contract | `id`, `kind`, `number` (`null` for a contract registered before numbers existed), `partner_id`, `partner_name`, `product_id`, `product_name`, `harvest_id`, `harvest_name`, `quantity`, `pricing`, `price_per_sack`, `premium`, `payment_modality`, `payment_term_days`, `payment_due_on`, `delivery_from`, `delivery_until`, `notes`, `status`, `closed_at`, `created_at`, `deleted_at`; of a removed one also `removed_by_name`, `removal_reason` and `version` |
| Computed | `delivered`, `fixed`, `covered`, `uncovered`, `effective_price`, `unpriced_delivered`, `average_linked_price`, `margin_per_sack`, `margin_total`, `margin_partial` |
| Broker and standard | `brokerage` (the current one, with `broker_name`, or `null`), `commission_per_sack`, `margin_after_commission_per_sack`, `margin_after_commission_total`, and `quality_items`; the list uses only `brokerage.broker_name` (`contract.md` shows the rest) |

The product's category, sub-item, and unit are not in the response (`product_name` only). A contract is always for a grain, so the screens write its quantities in sacas and kilos and need nothing more.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, the company has no contract | `Empty` with icon `FileSignature`, title "Nenhum contrato cadastrado", text "Cadastre os contratos de compra e de venda de grão, cada um para uma safra. Eles definem o preço e quando cada entrega é paga ou cobrada.", button "Cadastrar contrato" (only with `contract:create`). Known when `Situação: Todos` also returns none |
| Empty, default filters | `Empty` with icon `FileSignature`, title "Nenhum contrato aberto", text "Os contratos encerrados aparecem em “Situação: Todos”.", button "Cadastrar contrato" (only with `contract:create`) |
| Empty, "Situação: Removidos" | `contract-by-mistake.md` |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum contrato corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Empty, a number searched | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum contrato com o número {número}. Digite o número inteiro, como 004/2026.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os produtos." (or "os parceiros", "as safras"); the other filters keep working |
| Success of a row action | the toast of that action and the refreshed list |

## Responsive

360 px as above; the primary button "Novo contrato" goes under the title, full width. From 768 px the table shows its columns; between 768 and 1279 px "Cobertura" and "Margem bruta" share one cell (cobertura on top; under it, the label "Margem bruta" and the margin), the payment text moves under "Entregue", and the "Situação" badge leaves its column for the second line of the first column, beside the kind badge ("[Venda] [Aberto] Soja · Soja 2025/26"). From 1280 px every column has its own place. The pager is the phone version on phones.

## Accessibility

- Table `caption` "Lista de contratos de compra e venda"; the first column is the link; the kind, the situation, and the marks are words in badges with icons.
- The "Entregue" `Progress` bar is `aria-hidden`: the numbers beside it are the content. The coverage bar is `role="img"` with the figures in its label (`contract-coverage-bar.md`). The margin marks are words ("Parcial", "Preço a fixar"), never color alone.
- The result count is announced politely after a filter changes. Focus after "Encerrar", "Remover" or "Trazer de volta" goes to the page heading.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-12 (the sale contract shows covered 500, uncovered 9.500, margin R$ 5,00 per saca and R$ 2.500,00 in total; the purchase contract has nothing left without destination) | the columns "Cobertura" and "Margem bruta" |
| AC-15 (a partly fixed sale contract shows the margin of the fixed half, marked partial; with nothing fixed, no margin: "preço a fixar") | the margin cell and its two marks |

The rest of the contract ACs are in `contract.md`, `contract-form.md`, `fixation-dialog.md`, and `contract-link-dialog.md`.

## Open points

- Names, the computed figures, the order, and the `status` parameter are answered by the API as built (`design-system.md`, 14.1: Q34, Q36, Q42).
- The contract's number (Q43, decided by feature #43) is the first thing in the first column, and the list has a search by it; the API compares the whole number, so the search runs on Enter and not while typing.
- A position per harvest (bought, sold, uncovered, in stock) is backlog #21 and is not designed.

## On a farm

Decided by the user, 2026-10-26 (`docs/product/features/farm-vs-grain-merchant.md`, AC-4; `backend/crates/finance/docs/company-kinds.md`). When the active company's kind is `farm`, the list shows only sale contracts and the screen hides what needs a purchase contract. The API still answers both kinds; only the screen restricts.

- The list always asks `GET /contracts?kind=sale`; the filter "Tipo" is not drawn and `tipo` in the URL is ignored. The kind badge ("Venda") stays out of the first column, since every row is a sale.
- Row actions "Registrar compra neste contrato" / "Registrar fixação por compra" and "Ligar a contrato de compra" are not drawn; "Cobertura" and "Margem bruta" columns are not drawn (they come from links to purchase contracts); "Fixado" and the sale's fixation action stay.
- The header button "Novo contrato" opens the form with `tipo=venda` fixed (`contract-form.md`, "On a farm").
- Everything is decided from `kind` in the company in the session, with no extra call.

## A paid broker replaced or removed (K3)

On saving the contract, with a payment on the broker's bill, `title:read` and `commission:read`: dialog "O corretor já recebeu parte", "{nome} ainda tem {R$} a receber neste contrato.". While something is left, whatever his commission: "Pagar ao corretor atual" (marked), "Não pagar", "Passar para o novo corretor" (only when replacing); the last two ask "Motivo". Buttons "Cancelar" and "Continuar".

- **Per saca and percentage** follow `LEFTOVER_BY_RATE_OFFERED` (`lib/brokerage.ts`), `true` since the server settles a load redone after the choice. With `false`, the window only says what is left and "Ele continua com esse valor.".
- **Under the options.** Per saca or percentage: "Vale só para o que já foi ganho.", and when replacing also "O corretor novo recebe a comissão dele nas cargas com data a partir de hoje.". Fixed amount with "Passar…" chosen: "O corretor novo recebe {R$} além da comissão dele: {comissão nova}."
- **Loads waiting for a price** (percentage), after the amount: "As entregas que esperam preço não estão nesse valor, e a escolha vale também para elas.", or "…não estão nesse valor e continuam com {nome}." when there is no choice.
- **What is sent.** `brokerage_leftover: { keeps, passes, reason }`, in cents, from the bill read again each time the window opens: `keeps` is what was paid, or the whole bill for "Pagar" of a fixed amount; `passes` is what is left or `null`. "Pagar" per saca or percentage sends nothing: he keeps all he earned, a load that enters meanwhile included. Before "Não pagar" or "Passar…" goes, the bill is read once more; if it changed, the window stays with the new figure and "O valor que falta mudou enquanto você escolhia. Confira e continue."; if it can't be read, nothing goes and the window offers "Tentar de novo". The new broker's own commission (`brokerage.rate`) goes as typed. With nothing left, nothing is sent.
- **Refusals.** 422 `invalid` on `keeps` or `passes` (he was paid again meanwhile): under "Corretor", with "Salve de novo para escolher sobre o que falta agora."; saving again opens the window with the new figure. On `brokerage_leftover`: the form's `Alert` with "Atualizar"; without `title:read` and `commission:read`, only the message. 422 `period_closed` with the month of the new broker's date: under "Data de pagamento ao corretor", "O mês {mm/aaaa} está fechado no financeiro. Informe outra data para pagar o novo corretor."; any other month: the form's `Alert`. The bill could not be read: the message with "Tentar de novo", and "Continuar" disabled.

## Percentage on the gross or the net

COR K10 (user, 2026-12-29). On a purchase contract with "Percentual", "Percentual sobre": "Valor bruto" (default) or "Valor líquido" ("Menos os impostos retidos na compra."). The commission's sentence and the contract page say "do valor bruto de cada compra" or "do valor líquido de cada compra"; contracts made before the rule say bruto. A sale has no choice.
