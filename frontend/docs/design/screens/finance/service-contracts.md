# Contratos de prestação de serviço (the list)

**Route:** `/comercial/contratos/servico` · **Layout:** App · **Users:** the office clerk (registers the contract, links tickets, bills), the owner or manager (what each client was billed, received, and still owes) · **Permission to open:** owner or `service_contract:read`; the actions need `service_contract:create`, `service_contract:update`, `service_contract:delete`, `service_statement:create` · **Company kinds:** grain merchant only (a farm has no tab and no route: the page shows the "not available" state, 6.7, without calling the API; the API answers 404, S15)

Rules: `docs/product/features/service-contracts.md` (AC-1, AC-5, AC-6, AC-7, AC-15, AC-24, AC-27), `docs/adr/0034-service-contracts.md` and its `.openapi.yaml` (`finance_service_contract_list`), `backend/crates/finance/docs/service-contracts.md`. Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 6.9, 6.26, 7.1, 7.2, 8, 9. The model is `contracts.md` and `partner-contracts.md`.

The feature has these documents:

| Document | What it covers |
|---|---|
| `service-contracts.md` (this one) | the list, the tab, how a service contract is named |
| `service-contract-form.md` | register and edit, the lines editor |
| `service-contract.md` | the contract's page: tickets, statements, signed copies, close, reopen, remove |
| `service-contract-ticket-suggestions.md` | "Sugerir tickets": choosing the tickets to link |
| `service-statement-form.md` | "Gerar medição": the choice, the preview, the confirmation |
| `service-statement.md` | a statement's page and its estorno |
| `service-contract-messages.md` | every error code, the flags of the preview, the provisional register, the API additions the screens need |

## Purpose

A cerealista also cleans and dries grain that is not its own: the client (Porto Cereais) stores the grain here and pays a fee for the service. There is no purchase and no sale, so this contract has **its own tab and its own list**. It never appears in "Compra e venda" (AC-6) and nothing here counts in coverage, margin, or the totals of the contracts.

The list answers three questions: which service contracts are running, how much was billed on each, and how much the client still owes.

## The tab

"Contratos" in the sidebar holds two lists as two tabs, drawn with `SectionNav` under the `PageHeader` of each page (navigation, "The entry Contratos"): **"Compra e venda"** (`/comercial/contratos`, `contract:read`) and **"Prestação de serviço"** (this page, `service_contract:read`, grain merchant only). `SectionNav` and not `Tabs`: the two are routes (5.1, AC-27 says "tab"). The bar is drawn only when the member may read both; a farm never has it.

## How a service contract is named

The same idea as `contract.md`, with its own words. The number is always there (the system suggests it, the user may type another, AC-7a), so there is no "sem número" case. Its sequence is the service contracts' own, per company and year, with the label "Contrato de prestação de serviço".

| Form | Text |
|---|---|
| Full (the page title, a picker option, a link's text) | "Contrato de serviço 001/2026 · Porto Cereais" |
| In a sentence (a confirmation, a dialog's line) | "o contrato de serviço 001/2026 com Porto Cereais" |
| Short (a table cell, a chip) | the badge **Serviço** followed by "001/2026"; never the number alone, because `001/2026` of a sale and `001/2026` of a service are different contracts |

- **Names:** the client's name is the partner's name as the API sends it ("Parceiro removido" when `null`).
- **The badge "Serviço"** (a new contract badge, 6.9): `outline` neutral with the icon `Wrench`. It plays the role of the kind badge (Compra, Venda). The word is the signal.
- The list's own first column leaves the badge out (the tab and the title already say it); pickers, chips, and messages that name a service contract elsewhere use the badge.

## Layout

Desktop (1280 px):

```
+----------------------------------------------------------------------------------------------------------+
| Contratos                                                                                                |
| [ Compra e venda ]  [ Prestação de serviço ]                                                              |
|                                                                                                          |
| Contratos de prestação de serviço                                     [ + Novo contrato de serviço ]     |
| 2 contratos                                                                                              |
| Limpeza e secagem que a companhia faz no grão de um cliente. Cada medição vira uma conta a receber.      |
| Estes contratos não entram nas compras, nas vendas nem nos totais dos contratos.                         |
|                                                                                                          |
| [ (lupa) Buscar pelo número   (x) ] [Situação: Abertos v] [Cliente: Todos v] [Safra: Todas v] [Mais filtros] |
| +------------------------------------------------------------------------------------------------------+ |
| | Contrato            Produto · Safra     Serviços             Volume cobrado   Valor cobrado Recebido A receber Situação [..] |
| |------------------------------------------------------------------------------------------------------| |
| | 001/2026            Soja · Soja 2025/26 Limpeza R$ 1,50 / sc  1.200,00 sc de    R$ 1.800,00 R$ 0,00  R$ 1.800,00 [Aberto] [..] |
| | Porto Cereais       01/11 a 31/12/2026  Secagem R$ 1,00 / sc  5.000,00 sc      |
| |                                         por ponto acima de 14% [barra]                       [Sem via assinada]    |
| | 002/2026            Milho · Milho 2026  Limpeza R$ 95,00 / t  3.050,00 sc      R$ 4.575,00 R$ 4.575,00 R$ 0,00 [Encerrado] [..] |
| | Granosul            01/03 a 30/04/2026                         (sem estimativa)                    [Assinado]            |
| +------------------------------------------------------------------------------------------------------+ |
| 1–2 de 2                                                                                                 |
+----------------------------------------------------------------------------------------------------------+
```

`max-w-7xl`. The prices in the wireframe are examples only: the system has no price of its own, and the list shows what the user typed (AC-3).

Phone (360 px): "Situação" is the one inline filter; the others are in the "Filtros" sheet. Each contract is a list item:

```
+--------------------------------+
| [Serviço] 001/2026          [..]|
| Porto Cereais                   |
| [Aberto] [Sem via assinada]     |
| [Isenta até 31/12/2026]         |
| Soja · Soja 2025/26             |
| 01/11/2026 a 31/12/2026         |
| Limpeza R$ 1,50 / sc            |
| Secagem R$ 1,00 / sc por ponto  |
| Cobrado 1.200,00 de 5.000,00 sc |
| [===------------]               |
| Valor cobrado   R$ 1.800,00     |
| Recebido        R$ 0,00         |
| A receber       R$ 1.800,00     |
+--------------------------------+
```

## Components

`PageHeader`, `SectionNav`, `FilterBar` (`SearchInput` for the number, `Select`, `PartnerCombobox`, `ProductCombobox` for grain, `HarvestSelect`, "Mais filtros" `Popover` and the "Filtros" `Sheet` on phones, chips, "Limpar filtros"; 6.26), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Progress`, `Quantity`, `Money`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is the **open contracts**, newest first, 20 per page. Closed contracts are one choice away.

**The search by number.** As `contracts.md`: the API compares the **whole number**, trimmed and without case, so the search is not debounced; it runs on Enter and on the clear `X`. Placeholder "Buscar pelo número do contrato", hidden label "Buscar contratos de serviço pelo número", helper "Digite o número inteiro, como 001/2026, e tecle Enter." A search by number sets "Situação" to Todos unless the person chose another.

| Control | Label (the closed control says it) | Options | URL | API parameter | Where (6.26) |
|---|---|---|---|---|---|
| Número (search) | placeholder "Buscar pelo número do contrato" | the whole number, applied on Enter | `numero` | `number` | search |
| Situação | "Situação: Abertos" | Abertos (`open`, default); Encerrados (`closed`); Todos | `situacao` (`open`, `closed`, `todos`) | `status` | main, phone inline |
| Cliente | "Cliente: Todos" | `PartnerCombobox`, first option "Todos os clientes" | `cliente` (the id) | `partner_id` | main |
| Safra | "Safra: Todas" | `HarvestSelect`, first option "Todas as safras" | `safra` (the id) | `harvest_id` | main |
| Produto | "Produto: Todos" | `ProductCombobox` of grain, first option "Todos os produtos" | `produto` (the id) | `product_id` | Mais filtros |
| Via assinada | "Via assinada: Todos" | Todos, Assinado, Sem via assinada | `assinado` (`sim`, `nao`) | `signed` | Mais filtros |

- A change goes back to page 1. "Limpar filtros" puts "Situação" back to Abertos.
- **Why Cliente is a main filter:** the clerk's question is "como está o Porto Cereais". The home has no counter for signed copies of service contracts (S17), so "Via assinada" is not a main filter here, unlike `contracts.md`.
- **A filter whose id the screen does not find:** the rule of `contracts.md` ("Cliente: Parceiro não encontrado").
- Empty result with `assinado=nao` and nothing found: "Todos os contratos desta lista têm via assinada." with `CheckCircle2` and "Limpar filtros", as `contract-signed-copies.md`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Contrato | the number as the link to `/comercial/contratos/servico/{id}`, then the client's name in `text-muted-foreground` | left | `number`, `partner_name`* |
| Produto · Safra | "{produto} · {safra}", then the period "dd/mm a dd/mm/aaaa" (the year once, when both dates are in the same year) | left | `product_name`*, `harvest_name`*, `delivery_from`, `delivery_until` |
| Serviços | one line per service line: "Limpeza · R$ 1,50 / sc"; "Limpeza · R$ 95,00 / t"; "Secagem · R$ 1,00 / sc por ponto acima de 14%" (`Money` with `per`); truncated with the whole text in `title` | left | `lines[]` (`service_type`, `pricing`, `price`, `base_moisture`) |
| Volume cobrado | `Quantity` in sacas ("1.200,00 sc", kilos in the `title`); with an estimate, "1.200,00 de 5.000,00 sc" and a `Progress` bar (decoration); without, "—" under it is not drawn | right, `tabular-nums` | `figures.billed_grams`, `estimated_quantity`, `figures.progress` |
| Valor cobrado | `Money`: the sum of the confirmed statements | right | `figures.billed_amount` |
| Recebido | `Money`: what was settled on their contas | right | `figures.received` |
| A receber | `Money`: valor cobrado minus recebido | right | `figures.open` |
| Situação | **Aberto** or **Encerrado** (6.9), and under it **Assinado** or **Sem via assinada** (`contract-signed-copies.md`; the same badges, the same `title`s). While the waiver is on (`waives_withdrawal_fee`), a third line: the `outline` neutral `Badge` "Isenta até 31/12/2026" (`ReceiptText` icon, date `tabular-nums`), **always visible, also on a closed contract** (#84 Q-9; the waiver outlives the contract). It stays when the date has passed (the contract's page says "A isenção terminou em …"). Not shown when "Não isenta". `title`: "A taxa de secagem e limpeza não é cobrada nas retiradas até esta data." | left | `status`, `signed`, `waives_withdrawal_fee`, `waives_withdrawal_fee_until` |
| (Ações) | `MoreHorizontal` menu | right | none |

\* the list item carries the names the way `contracts.md` does (flat names: `partner_name`, `product_name`, `harvest_name`); the ADR fragment's `ServiceContract` lists the ids only, so the names are an addition the backend confirms (see `service-contract-messages.md`, "What the screens need from the API").

- "A receber" is the word for the open amount, not "Em aberto": "Aberto" is the contract's situation and two near words in one row would be read as one.
- No coverage, no margin, no "Entregue" (AC-27, AC-6). No totals row: no new metric (S17).
- The price in a cell is what the user typed. Nothing in the list suggests, rounds, or fills a price.
- **Between 768 and 1535 px:** "Volume cobrado" and "Valor cobrado" share one cell (volume on top, valor under it), and "Recebido" and "A receber" share one; "Serviços" moves under "Produto · Safra", each line wrapping instead of being cut. **Below 1280 px** the "Situação" badges also move under the client in the "Contrato" cell. From 1536 px each column has its place. The sidebar takes up to 256 px, so these widths keep the table inside the content with no sideways scroll at 768, 1024, and 1280 px (6.1).

## Row actions

The menu button is named "Ações do contrato de serviço {número}". Each item shows only when the member may do it and the contract allows it.

| Item | Visible when | What it does |
|---|---|---|
| Ver contrato | always | goes to `/comercial/contratos/servico/{id}` |
| Gerar medição | owner or `service_statement:create`; open | goes to `/comercial/contratos/servico/{id}/medicoes/nova` |
| Sugerir tickets | owner or `service_contract:update`; open | goes to `/comercial/contratos/servico/{id}/sugerir-tickets` |
| Editar | owner or `service_contract:update`; open (a closed contract has no "Editar"; its edit page is read-only) | goes to `/comercial/contratos/servico/{id}/editar` |
| Encerrar contrato | owner or `service_contract:update`; open | the confirmation below |
| Reabrir contrato | owner or `service_contract:update`; closed | the confirmation in `service-contract.md` (AC-5a) |
| Ver histórico | owner or `change_record:read` | `/auditoria/alteracoes?entidade=service_contract&registro={id}` |
| Remover | owner or `service_contract:delete`; after a `Separator`, `text-destructive`. Always enabled: the list does not know the tickets or statements, so the API decides | the confirmation below |

**Encerrar confirmation (`simple`):** title "Encerrar o contrato de serviço 001/2026 com Porto Cereais?"; text "Ele não recebe mais tickets nem medições. Os tickets vinculados que ainda não foram cobrados ficam sem cobrança. As medições já feitas continuam e podem ser estornadas. Para cobrar de novo, reabra o contrato."; buttons "Cancelar" and "Encerrar contrato" (pending "Encerrando…"). Success: toast "Contrato encerrado." and the list reloads. (The contract's page, which knows the links, adds the count; `service-contract.md`.)

**Reabrir confirmation (`simple`):** the same as on the contract's page ("Reabrir o contrato de serviço 001/2026 com Porto Cereais?", `service-contract.md`). Success: toast "Contrato reaberto." and the list reloads.

**Remover confirmation (`simple`):** title "Remover o contrato de serviço 001/2026 com Porto Cereais?"; text "Ele sai da lista, com as vias assinadas. Só é possível sem tickets vinculados e sem medições. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover" (pending "Removendo…"). Success: toast "Contrato removido." If the API refuses with `service_contract_in_use`, its message shows in an `Alert` inside the dialog and the dialog stays open (the text is in `service-contract-messages.md`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo contrato de serviço (`service_contract:create`) | goes to `/comercial/contratos/servico/novo` | none |
| Open the list; filter; page | changes the URL, then the query | `GET /service-contracts?page=&per_page=&status=&partner_id=&product_id=&harvest_id=&number=&signed=` (`finance_service_contract_list`) |
| Encerrar contrato | the confirmation above | `POST /service-contracts/{id}/close` (`finance_service_contract_close`) |
| Reabrir contrato | the confirmation above | `POST /service-contracts/{id}/reopen` with `{ version }` (the list item's `version`; ADR 0034 D13.7) |
| Remover | the confirmation above | `DELETE /service-contracts/{id}` (`finance_service_contract_remove`) |
| Limpar filtros | as above | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, the tab bar, and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, the company has none | `Empty`, icon `Wrench`. Title "Nenhum contrato de serviço". Text "Cadastre aqui a limpeza e a secagem que a companhia faz no grão de um cliente. Você escolhe os serviços, digita os preços e cobra por medição." Button "Cadastrar contrato de serviço" (only with `service_contract:create`). Known when "Situação: Todos" also returns none |
| Empty, default filters | `Empty`, icon `Wrench`. Title "Nenhum contrato de serviço aberto". Text "Os encerrados aparecem em «Situação: Todos»." Button "Cadastrar contrato de serviço" (only with the permission) |
| Empty, filtered or a number searched | as `contracts.md`: `SearchX`, "Nada encontrado", "Nenhum contrato de serviço corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros." (a number: "Nenhum contrato de serviço com o número {número}. Digite o número inteiro, como 001/2026."), "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A farm (by address) | `NotAvailableState` without calling the API |
| A picker without permission | "Você não tem permissão para ver os parceiros." (or "os produtos", "as safras") in place of that filter; the others keep working |
| Success of a row action | the toast of that action and the list read again |

## Responsive

360 px as above. The primary button "Novo contrato de serviço" goes under the title, full width. The tab bar shares the width at 44 px (`SectionNav`); "Prestação de serviço" may wrap to two lines. From 768 px the table shows its columns (see Columns). The pager is the phone version on phones.

## Accessibility

- Table `caption` "Lista de contratos de prestação de serviço". The first column's link is named with the full form ("Contrato de serviço 001/2026 · Porto Cereais"), so a screen reader never hears the number alone.
- The situation and the signed mark are words in badges with icons. The `Progress` bar is `aria-hidden`: the numbers beside it are the content.
- The result count is announced politely after a filter changes. Focus after "Encerrar" or "Remover" goes to the page heading.
- `SectionNav` is a `nav` named "Contratos"; the current tab has `aria-current="page"`.

## Acceptance criteria covered

AC-27 (the tab "Prestação de serviço" with number, client, product, harvest, period, lines, billed volume, billed, received, open, "Assinado"; no coverage or margin; not shown to a farm), AC-7 (the `signed` filter and mark), AC-15 (the figures are the API's, never computed here), AC-6 (a list of its own, never in "Compra e venda"), AC-24 (the permissions that open and act), AC-5 (close and remove), AC-5a (reopen), AC-7a (the name of the numbering).

## Open points

- A reopen that answers 409 `conflict` (someone changed the contract) or 422 `service_contract_open` (someone already reopened it) shows the texts of `service-contract-messages.md`; the dialog closes on `service_contract_open` and the list reloads.
- The list item's names (`partner_name`, `product_name`, `harvest_name`) and the lines are an API addition to confirm (`service-contract-messages.md`).
