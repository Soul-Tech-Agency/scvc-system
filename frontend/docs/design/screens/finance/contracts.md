# Contratos

**Route:** `/comercial/contratos` · **Layout:** App · **Users:** the grain buyer and the office clerk (what was agreed, what is missing), the owner or manager (what is covered and what the margin is); read-only for anyone with only `contract:read` · **Permission to open:** owner or `contract:read`; the actions need `contract:create`, `contract:update`, `contract:delete`, `fixation:create`, `purchase:create`, `contract_link:create` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/CLAUDE.md` (Contract, Fixation, ContractLink, Contract, Fixation, and ContractLink usecases), `docs/product/features/contract-payment-modalities.md`, `backend/crates/finance/docs/stock-and-pricing.md` (Pricing, Titles). Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 6.9 (contracts), 6.12, 7.1, 7.2, 8.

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
| [ Situação: Abertos v ] [ Tipo: Todos v ] [ Safra: Todas v ] [ Produto: Todos v ]                      |
| [ Parceiro: Todos v ] [ Pagamento: Todos v ]                                         Limpar filtros    |
| +----------------------------------------------------------------------------------------------------+ |
| | Contrato                 Preço              Entregue             Cobertura           Margem  Situação [..] | |
| |----------------------------------------------------------------------------------------------------| |
| | Empresa B                R$ 65,00 / sc      0,00 de 10.000,00 sc  Coberto 500,00 sc   R$ 5,00 / sc [Aberto] | |
| | [Venda] Soja · Soja 2025/26  A prazo · 30 dias  [barra]           de 10.000,00 sc    R$ 2.500,00 no total | |
| | Produtor A               R$ 60,00 / sc      0,00 de 500,00 sc     Com destino         R$ 5,00 / sc [Aberto] | |
| | [Compra] Soja · Soja 2025/26  Sobre rodas   [barra]               500,00 de 500,00 sc R$ 2.500,00 no total | |
| | Ana                      [A fixar]          200,00 de 500,00 sc   Sem destino         —       [Aberto] | |
| | [Compra] Soja · Soja 2025/26  Lousa + R$ 1,00 / sc · por fixação, no dia  [barra]  0,00 de 500,00 sc | |
| +----------------------------------------------------------------------------------------------------+ |
| 1–14 de 14                                                                                             |
+--------------------------------------------------------------------------------------------------------+
```

The first column has two lines: the partner's name as the link to the contract, and below it the kind badge (Compra or Venda) with "{produto} · {safra}" in `text-muted-foreground`. "Preço" has the price per saca ("R$ 65,00 / sc") or the badge "A fixar" (with, for a purchase contract, "Lousa + R$ 1,00 / sc" under it); below it the payment in short form (told in `contract-form.md`, "How the payment is told"). "Entregue" is "{entregue} de {quantidade} sc" with a `Progress` bar under it (decoration; the numbers are the information); for a contract a fixar it adds the line "Fixado {x} sc". "Cobertura" is, for a sale contract, "Coberto {x} sc de {quantidade} sc"; for a purchase contract, "Com destino {x} sc de {quantidade} sc" (the module's word for a purchase contract is "sem destino" for what is not linked). "Margem" is the margin per saca with the total under it, and a mark when it is partial or there is none (below).

**The margin cell** by case (`ContractLink`): nothing linked: "—". Linked and priced on both sides: "R$ 5,00 / sc" over "R$ 2.500,00 no total". A side only partly priced: the same figures with the badge **Parcial** (`warning`), whose `title` says "A margem usa só a parte que já tem preço." A side with nothing priced: the badge **Preço a fixar** (`info`) and no number.

Phone (360 px): the six filters are in a "Filtros" sheet except "Situação", which stays inline; each contract is a list item:

```
+--------------------------------+
| Empresa B   [Venda] [Aberto] [..]|
| Soja · Soja 2025/26             |
| 10.000,00 sc · R$ 65,00 / sc    |
| A prazo · 30 dias               |
| Entregue 0,00 de 10.000,00 sc   |
| Coberto 500,00 sc               |
| Margem R$ 5,00 / sc [Parcial]   |
+--------------------------------+
```

## Components

`PageHeader`, `FilterBar` (`Select`, `PartnerCombobox`, `ProductCombobox` for grain, `HarvestSelect`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Progress`, `Quantity`, `Money`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Dialog` (the fixation and the link, see Row actions), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is the **open contracts**, newest first, 20 per page. Closed contracts are history and one choice away.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Situação | "Situação: Abertos" | Abertos (`open`, default); Encerrados (`closed`); Todos | `situacao` (`open`, `closed`, `todos`) | `status` (assumed, Q36) |
| Tipo | "Tipo: Todos" | Todos; Compra (`purchase`); Venda (`sale`) | `tipo` | `kind` |
| Safra | "Safra: Todas" | `HarvestSelect` of any crop, first option "Todas as safras" | `safra` (the id) | `harvest_id` |
| Produto | "Produto: Todos" | `ProductCombobox` limited to grain, first option "Todos os produtos" | `produto` (the id) | `product_id` |
| Parceiro | "Parceiro: Todos" | `PartnerCombobox`, first option "Todos os parceiros" | `parceiro` (the id) | `partner_id` |
| Pagamento | "Pagamento: Todos" | Todos; A prazo (`term`); Por fixação (`on_fixation`); Sobre rodas (`on_delivery`) | `pagamento` | `payment_modality` |

A change in any filter goes back to page 1. "Limpar filtros" puts the situation back to Abertos.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Contrato | the partner's name as a link to `/comercial/contratos/{id}`; below it the kind badge and "{produto} · {safra}" | left | `partner.name`, `kind`, `product.name`, `harvest.name` |
| Preço | "R$ 65,00 / sc", or the badge "A fixar" with "Lousa + R$ 1,00 / sc" for a purchase; below it the payment in short form | left | `pricing`, `price_per_sack`, `premium`, `payment_modality`, `payment_term_days`, `payment_due_on` |
| Entregue | `Quantity` in sacas over the contract's quantity, a `Progress` bar, and "Fixado {x} sc" for a contract a fixar | right, `tabular-nums` | `delivered`, `quantity`, `fixed` |
| Cobertura | "Coberto" or "Com destino" in sacas, over the quantity | right, `tabular-nums` | `covered`, `quantity` |
| Margem | as described above | right, `tabular-nums` | `margin_per_sack`, `margin_total`, `margin_partial` |
| Situação | the badge Aberto or Encerrado | left | `closed_at` |
| (Ações) | `MoreHorizontal` menu | right | — |

Quantities are in sacas with the kilos in the `title` of the cell (7.2, finance). The order is the API's; it is not given in the docs and is assumed to be `created_at DESC, id DESC`.

## Row actions

Each item shows only when the member may do it and the contract allows it. The menu button is named "Ações do contrato com {parceiro}".

| Item | Visible when | What it does |
|---|---|---|
| Ver contrato | always | goes to `/comercial/contratos/{id}` |
| Registrar fixação | owner or `fixation:create`; a sale contract a fixar, open | opens the dialog of `fixation-dialog.md` |
| Registrar compra neste contrato (a contract a fixar: "Registrar fixação") | owner or `purchase:create`; a purchase contract, open | goes to `/comercial/compras/nova?contrato={id}` |
| Ligar a contrato de venda (a sale contract: "Ligar a contrato de compra") | owner or `contract_link:create`; open | opens the dialog of `contract-link-dialog.md` |
| Editar | owner or `contract:update` | goes to `/comercial/contratos/{id}/editar` |
| Encerrar contrato | owner or `contract:update`; open | the confirmation below |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=contract&registro={id}` |
| Remover | owner or `contract:delete`; separated by a `Separator`, `text-destructive`. Disabled with the second line "Tem entregas ou fixações." when `delivered` or `fixed` is above zero | the confirmation below |

**Encerrar confirmation (`simple`):** title "Encerrar o contrato de {compra|venda} com {parceiro}?"; text "Ele não recebe mais entregas, fixações nem ligações. O que já foi feito e as ligações continuam no histórico. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Encerrar contrato". Success: toast "Contrato encerrado." and the list reloads.

**Remover confirmation (`simple`):** title "Remover o contrato de {compra|venda} com {parceiro}?"; text "Ele sai da lista de contratos, e as ligações dele também. Só é possível sem entregas nem fixações. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Contrato removido." If the API refuses (a contract with entregas or fixações; the module names no code for it), its message shows in a toast and the dialog stays open (section 9).

## Actions

Routes follow the API's standard and are assumed until `openapi.json` has them.

| Action | What it does | Call |
|---|---|---|
| Novo contrato (`contract:create`) | goes to `/comercial/contratos/novo` | none |
| Open the list; filter; page | changes the URL, then the query | `GET /contracts?page=&per_page=&kind=&partner_id=&product_id=&harvest_id=&payment_modality=&status=` (finance, contract list) |
| Encerrar contrato | the confirmation above | `POST /contracts/{id}/close` (finance, close contract) |
| Remover | the confirmation above | `DELETE /contracts/{id}` (finance, contract remove) |
| Limpar filtros | as above | same list call |

## What the response must carry

Designed with the recommended option of Q34 and Q42.

| Part | Needed |
|---|---|
| Contract | `kind`, `partner: { id, name }`, `product: { id, name, category, subcategory, unit }`, `harvest: { id, name }`, `quantity`, `pricing`, `price_per_sack`, `premium`, `payment_modality`, `payment_term_days`, `payment_due_on`, `delivery_from`, `delivery_until`, `notes`, `closed_at` |
| Computed | `delivered`, `fixed`, `covered`, `uncovered`, `average_linked_price`, `margin_per_sack`, `margin_total`, `margin_partial`; with Q42, `effective_price` and `unpriced_delivered` |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, the company has no contract | `Empty` with icon `FileSignature`, title "Nenhum contrato cadastrado", text "Cadastre os contratos de compra e de venda de grão, cada um para uma safra. Eles definem o preço e quando cada entrega é paga ou cobrada.", button "Cadastrar contrato" (only with `contract:create`). Known when `Situação: Todos` also returns none |
| Empty, default filters | `Empty` with icon `FileSignature`, title "Nenhum contrato aberto", text "Os contratos encerrados aparecem em «Situação: Todos».", button "Cadastrar contrato" (only with `contract:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum contrato corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os produtos." (or "os parceiros", "as safras"); the other filters keep working |
| Success of a row action | the toast of that action and the refreshed list |

## Responsive

360 px as above; the primary button "Novo contrato" goes under the title, full width. From 768 px the table shows its columns; between 768 and 1279 px "Cobertura" and "Margem" share one cell (cobertura on top, margem under it) and the payment text moves under "Entregue". The pager is the phone version on phones.

## Accessibility

- Table `caption` "Lista de contratos de compra e venda"; the first column is the link; the kind, the situation, and the marks are words in badges with icons.
- The `Progress` bar is `aria-hidden`: the numbers beside it are the content. The margin marks are words ("Parcial", "Preço a fixar"), never color alone.
- The result count is announced politely after a filter changes. Focus after "Encerrar" or "Remover" goes to the page heading.

## Acceptance criteria covered

From `docs/product/features/contract-payment-modalities.md`:

| AC | Where |
|---|---|
| AC-12 (the sale contract shows covered 500, uncovered 9.500, margin R$ 5,00 per saca and R$ 2.500,00 in total; the purchase contract has nothing left without destination) | the columns "Cobertura" and "Margem" |
| AC-15 (a partly fixed sale contract shows the margin of the fixed half, marked partial; with nothing fixed, no margin: "preço a fixar") | the margin cell and its two marks |

The rest of the contract ACs are in `contract.md`, `contract-form.md`, `fixation-dialog.md`, and `contract-link-dialog.md`.

## Open points

- Names and the computed figures (Q34, Q42), the list's order, and the `status` parameter (Q36) are in `design-system.md`, 14.2.
- A contract number (Q43) would be the natural first column's second line; not designed.
- A position per harvest (bought, sold, uncovered, in stock) is backlog #21 and is not designed.
