# Contratos de sócios

**Route:** `/comercial/contratos-de-socios` · **Layout:** App · **Users:** the office clerk who registers a sócio's sale and follows its loads, and the owner · **Permission to open:** owner or `partner_contract:read`; the actions need `partner_contract:create` and `partner_contract:update` · **Company kinds:** grain merchant only (sócios exist only in its finance settings; a farm gets the "not available" state, 6.7, without calling the API)

Rules: `docs/product/features/shareholder-contracts.md` (AC-1 to AC-35; build/po-shareholder-contracts @ 8330394e), user decisions of 2026-11-07 (5a to 11a) in `docs/delivery/decisions.md`. Architecture: ADR 0019, `docs/adr/0019-partner-contracts.md` (`build/arch-partner-contracts` @ 7b30a0a8); PO answers on `build/po-shareholder-contracts` @ f9bd475e. **Every call and field name in these four documents follows its API sketch; if they ever differ, the ADR wins.** Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 6.9, 6.12, 7.1, 7.2, 8, 9.

The feature has four design documents:

| Document | What it covers |
|---|---|
| `partner-contracts.md` (this one) | the list, how a partner contract is named, the menu entry |
| `partner-contract-form.md` | register and edit, with the seller's balance as advice (AC-6) |
| `partner-contract.md` | the contract's page: progress, loads, the sócio's notes (AC-15, AC-16) |
| `partner-contract-link.md` | linking a load on the withdrawal and on the ticket (AC-10 to AC-13, AC-25, AC-32) |

The harvest position's section "Contratos de sócios" (AC-26 to AC-29) is in `harvest-position.md`.

## Purpose

A sócio sells **his own grain**, kept in the company's warehouse, to a buyer. The contract is in his name: "Marco vende 5.000 sc de Soja 2025/26 a Trading Y, a R$ 121,00". The company only stores the grain and charges the drying and cleaning fee on each load. The list follows these contracts: how much was agreed, how much has left, and how much is still to go.

**Kept apart from the company's contracts, on purpose.** These contracts have their own menu entry, their own list and their own number sequence, and never appear in "Contratos" (AC-20, AC-31). Every screen names them with the words **"Contrato de sócio"** next to the number (AC-3), because `004/2026` of a sócio and `004/2026` of the company are different contracts.

## How a partner contract is named

The same idea as `contract.md` ("How a contract is named"), with its own words. It names the seller (the sócio) and the buyer, because the company is on neither side.

| Form | Text |
|---|---|
| Full (the page title, a picker option, a link's text) | "Contrato de sócio 004/2026 · Marco para Trading Y" |
| In a sentence (a confirmation, a dialog's line) | "o contrato de sócio 004/2026, de Marco para Trading Y" |
| Short (a table cell, a chip) | the badge **Contrato de sócio** followed by "004/2026"; never the number alone |

- **Names:** the sócio and the buyer are the partners' names as the API sends them. "Sócio removido" or "Comprador removido" when a name is `null`; a purged partner shows with no name, as the sócios list does (AC-5).
- **The number** is shown as the API sends it, in `tabular-nums`. Every partner contract has one (AC-3); there is no "sem número" case.

**The badge "Contrato de sócio"** (a new contract badge, 6.9): `outline` neutral with the icon `UserRound`. It plays the role of the kind badge (Compra or Venda), which a partner contract does not have, so it is never mistaken for one. It is not a color signal: the word is the signal.

## Menu entry

Group **Comercial**, label **"Contratos de sócios"**, route `/comercial/contratos-de-socios`, icon `FileUser`, visible with `partner_contract:read` (the owner always), kinds `grain_merchant` only. Its place is right after "Contratos" (`system/navigation.md`).

## Layout

Desktop:

```
+--------------------------------------------------------------------------------------------------+
| Contratos de sócios                                          [ + Novo contrato de sócio ]        |
| 3 contratos                                                                                      |
| Vendas que um sócio faz do grão dele, guardado no armazém. O comprador paga direto ao sócio:     |
| estes contratos não entram nas vendas, nas contas nem no resultado da empresa.                   |
|                                                                                                  |
| [ (lupa) Buscar pelo número do contrato   (x) ]                                                  |
| [ Situação: Abertos v ] [ Sócio: Todos v ] [ Comprador: Todos v ] [ Safra: Todas v ]             |
| [ Produto: Todos v ]                                                          Limpar filtros     |
| +----------------------------------------------------------------------------------------------+ |
| | Contrato                          Produto · Safra       Preço          Entregue        Situação [..] |
| |----------------------------------------------------------------------------------------------| |
| | [Contrato de sócio] 004/2026      Soja · Soja 2025/26   R$ 121,00 / sc  1.200,00 de     [Aberto] [..] |
| | Marco para Trading Y              Entrega 10/11 a 30/11  5.000,00 sc  [barra]                   |
| | [Contrato de sócio] 002/2026      Milho · Milho 2026    R$ 58,00 / sc   3.150,00 de     [Aberto] [..] |
| | Carlos para Trading Z                                  3.000,00 sc [Entregue acima]           |
| +----------------------------------------------------------------------------------------------+ |
| 1–3 de 3                                                                                         |
+--------------------------------------------------------------------------------------------------+
```

`max-w-6xl` like `contracts.md`.

- **First column:** two lines. The badge and the number as the link to `/comercial/contratos-de-socios/{id}`, then "{sócio} para {comprador}" in `text-muted-foreground`.
- **Produto · Safra:** the delivery period on the second line ("Entrega 10/11/2026 a 30/11/2026").
- **Preço:** the price per saca. There is never a badge "A fixar", because slice 1 is fixed price only (AC-34).
- **Entregue:** "{entregue} de {contratado} sc" with a `Progress` bar (decoration); above the contract, the badge **Entregue acima** (`warning`, `TriangleAlert`; `title` "Entregue acima do contrato: {n} sc.", AC-13).
- **No column of money totals, coverage or margin:** none of them exists for a partner contract (AC-9, AC-20).

Phone (360 px): "Situação" stays inline and the other filters go into the "Filtros" sheet. Each contract is a list item:

```
+--------------------------------+
| [Contrato de sócio] 004/2026 [..]|
| [Aberto]                        |
| Marco para Trading Y            |
| Soja · Soja 2025/26             |
| 5.000,00 sc · R$ 121,00 / sc    |
| Entregue 1.200,00 de 5.000,00 sc|
+--------------------------------+
```

## Components

`PageHeader`, `FilterBar` (`SearchInput`, `Select`, `PartnerCombobox`, `ProductCombobox` for grain, `HarvestSelect`, "Limpar filtros", the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Progress`, `Quantity`, `Money`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is the **open contracts**, newest first, 20 per page.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Número (search) | placeholder "Buscar pelo número do contrato"; helper "Digite o número inteiro, como 004/2026, e tecle Enter." | the whole number, on Enter (as `contracts.md`); a search sets "Situação" to Todos unless the person chose another | `numero` | `number` |
| Situação | "Situação: Abertos" | Abertos (default), Encerrados, Todos | `situacao` | `status` |
| Sócio | "Sócio: Todos" | a `Select` of the **current** sócios of the settings (`GET /finance/settings`, `shareholders`), then, under a `SelectSeparator` "Não são mais sócios", the sellers of existing contracts who left the settings (AC-5), read from `GET /partner-contracts/sellers` (each `{ partner_id, name, is_shareholder }`; the ones with `is_shareholder: false` go under the separator, "Sócio removido" when `name` is `null`) | `socio` (the partner id) | `seller_id` |
| Comprador | "Comprador: Todos" | `PartnerCombobox`, first option "Todos os compradores" | `comprador` | `buyer_id` |
| Safra | "Safra: Todas" | `HarvestSelect`, "Todas as safras" first | `safra` | `harvest_id` |
| Produto | "Produto: Todos" | `ProductCombobox` of grain, "Todos os produtos" first | `produto` | `product_id` |

- A change goes back to page 1; "Limpar filtros" puts "Situação" back to Abertos.
- **An id the screen does not find:** the same rule as `contracts.md` ("Sócio: Parceiro não encontrado").

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Contrato | the badge (its text is the API's `label`, "Contrato de sócio") and the number (link), then "{sócio} para {comprador}" | left | `label`, `number`, `seller_id`, `seller_name`, `buyer_id`, `buyer_name` |
| Produto · Safra | "{produto} · {safra}", then "Entrega {de} a {até}" | left | `product_name`, `harvest_name`, `delivery_from`, `delivery_until` |
| Preço | `Money` with `per="sc"` | right, `tabular-nums` | `price_per_sack` |
| Entregue | "{entregue} de {quantidade} sc", `Progress`, and "Entregue acima" when `over_delivered` is above zero | right, `tabular-nums` | `delivered`, `quantity`, `over_delivered` |
| Situação | **Aberto** or **Encerrado** (6.9) | left | `status` |
| (Ações) | `MoreHorizontal` menu | right | — |

Quantities are in sacas with the kilos in the cell's `title` (7.2). The order is the API's, newest first.

## Row actions

The menu button is named "Ações do contrato de sócio {número}". Each item shows only when the member may use it.

| Item | Visible when | What it does |
|---|---|---|
| Ver contrato | always | goes to the contract's page |
| Editar | owner or `partner_contract:update`; open | goes to `/comercial/contratos-de-socios/{id}/editar` |
| Encerrar contrato | owner or `partner_contract:update`; open | the confirmation in `partner-contract.md` |
| Reabrir contrato | owner or `partner_contract:update`; closed | the confirmation in `partner-contract.md` (AC-4) |
| Ver histórico | owner or `change_record:read` | `/auditoria/alteracoes?entidade=partner_contract&registro={id}` (audit actions `finance.partner_contract.*`, ADR 0019 Decision 9) |
| Remover | owner or `partner_contract:update`; after a `Separator`, in `text-destructive`. **Disabled** with the second line "Tem cargas ligadas. Encerre o contrato." when a load is linked, which the list knows by `delivered` above zero (AC-7; the list items have no `loads`) | the confirmation in `partner-contract.md` |

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo contrato de sócio (owner or `partner_contract:create`) | goes to `/comercial/contratos-de-socios/novo`. Below 640 px the button goes under the title, at full width | none |
| Open, filter, page | changes the URL, then the query | `GET /partner-contracts?page=&per_page=&status=&seller_id=&buyer_id=&harvest_id=&product_id=&number=` |
| Encerrar, Reabrir, Remover | as in `partner-contract.md` | `POST /partner-contracts/{id}/close` and `/reopen` with `{ version }`; `DELETE /partner-contracts/{id}?version=` (204) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the header and the filter bar, then 6 skeleton rows (4 list items on a phone) |
| Loading, again | the rows at `opacity-60`, `aria-busy` |
| Empty, the company has none | `Empty`, icon `FileUser`. Title "Nenhum contrato de sócio". Text "Cadastre aqui a venda que um sócio faz do grão dele, guardado no armazém. O comprador paga direto ao sócio, e nada entra nas contas da empresa." Button "Cadastrar contrato de sócio" (only with `partner_contract:create`) |
| Empty, no sócio in the settings | the same `Empty`, with the text "Só um sócio cadastrado nas configurações pode vender por aqui. Nenhum sócio foi informado ainda." and, for an owner, the button "Informar os sócios" (`/financeiro/configuracoes#socios`); for others, "Peça a um dono da companhia para informar os sócios em Configurações." |
| Empty, default filters | `Empty`, title "Nenhum contrato de sócio aberto", text "Os encerrados aparecem em «Situação: Todos»." |
| Empty, filtered or a number searched | as `contracts.md` ("Nada encontrado", "Limpar filtros") |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Success of a row action | the action's toast and the list read again |

## Responsive

360 px as above. Between 768 and 1279 px, "Produto · Safra" and "Preço" share one cell (product on top, price under it). From 1280 px every column has its place. Nothing scrolls sideways at 320 px.

## Accessibility

- Table `caption` "Lista de contratos de sócios". The first column's link is named with the full form ("Contrato de sócio 004/2026 · Marco para Trading Y"), so a screen reader never hears the number alone.
- The badges are words with icons; the `Progress` bar is `aria-hidden`, since the numbers beside it are the content.
- The result count is announced politely after a filter changes. After "Encerrar", "Reabrir" or "Remover", focus goes to the page heading.

## Acceptance criteria covered

AC-3 (the label beside the number, own sequence), AC-5 (former sócios in the filter, removed names), AC-7 (Remover only without loads), AC-13 ("Entregue acima"), AC-20 and AC-31 (a list of its own, never in "Contratos"), AC-30 (the permission to open). The other ACs are in the three documents of this feature and in `harvest-position.md`.

## Open points

See `partner-contract-link.md`, "Decisions and open points", for the whole feature's list.
