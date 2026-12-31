# Parceiros

**Route:** `/parceiros` · **Layout:** App · **Users:** the office clerk (all day), the owner or manager; read-only for anyone with only `partner:read` · **Permission to open:** owner or `partner:read`

Rules: `backend/crates/party/docs/partners.md` (Partner entity, Partner usecases, Value objects), `backend/crates/shared_kernel/docs/value-objects.md` (PartnerType, Document). Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 8.

**Delta #79:** `partner-incomplete.md` adds the badge "Cadastro incompleto", the filter "Só incompletos" and "—" for a missing document.

## Purpose

Find a partner fast, and open, remove, or register one. Partners are the people and companies the company does business with: customers, producers, carriers, grain merchants, drivers, brokers (the ones who earn a commission on a contract), suppliers (the stores and companies the company buys from), and employees (whose work data is in `screens/staff/`). The list is the home of the area; the clerk searches many times a day, so search is the first control and it works with a name, without accents, or a document with or without punctuation.

## Layout

```
+------------------------------------------------------------------------------+
| Parceiros                                               [ + Novo parceiro ]  |
| 134 parceiros                                                                |
|                                                                              |
| [ (lupa) Buscar por nome, documento ou telefone (x) ]  [ Tipo: Todos v ]     |
| +--------------------------------------------------------------------------+ |
| | Nome              Documento           Telefone          Tipos        [..]| |
| |--------------------------------------------------------------------------| |
| | João da Silva     123.456.789-09      (14) 99999-1111 +2 [Produtor]  [..]| |
| | Transportes Alfa  12.345.678/0001-95  (14) 3333-2222    [Transportadora] [Cerealista] [..]| |
| +--------------------------------------------------------------------------+ |
| 1–20 de 134        Linhas por página [20 v]      < Anterior 1 2 3 Próxima >  |
+------------------------------------------------------------------------------+
```

Phone (360 px): search full width, the type `Select` below, then list rows: name as a link, document and phone below in `text-muted-foreground` (the principal followed by the "+N" badge on the same line), type badges at the end, actions button at the top right.

## Components

`PageHeader`, `FilterBar` (`SearchInput`, `Select`, "Limpar filtros"), `DataTable` with `mobileRow` and the pager, `Badge` (type, outline), `Document`, `Phone`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label / placeholder | Options | URL | API parameter |
|---|---|---|---|---|
| Search | placeholder "Buscar por nome, documento ou telefone"; hidden label "Buscar parceiros" | free text, 300 ms debounce | `busca` | `search` |
| Type | trigger shows "Tipo: Todos" | Todos os tipos; Cliente (`customer`), Produtor (`producer`), Transportadora (`carrier`), Cerealista (`grain_merchant`), Motorista (`driver`), Corretor (`broker`), Fornecedor (`supplier`), Funcionário (`employee`) | `tipo` | `type` |

The default view is every partner, newest first (the API's order), 20 per page. `pagina` and `por_pagina` complete the URL. A change of search or type goes back to page 1.

The search finds names containing the term ("joao" finds "JOÃO") and documents that start with it, typed with or without punctuation; and, from 4 digits (with or without the leading 55 and punctuation: "1432", "(14) 3222-1"), partners with **any** phone starting with those digits (AC-22a). A mixed term ("joao 1499") searches names only; fewer than 4 digits do not search phones. The screen sends the text as typed. A partner found by a phone that is not its principal shows the principal in the row (the API does not say which phone matched); the partner's page shows all of them.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | a link to `/parceiros/{id}` | left | `name` |
| Documento | `Document` (masked) | left, `tabular-nums` | `document` |
| Telefone | the principal `Phone` (masked) and, when the partner has more phones, an outline `Badge` "+N" after it (N = the other phones, 1 to 4) with the hidden words "e mais N telefones"; not a control, the other numbers are on the partner's page | left, `tabular-nums` | `phone` (the principal) and `phones` (length minus 1) |
| Tipos | one outline `Badge` per type, in the partner's order, wrapping | left | `types` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

| Item | Visible when | Call |
|---|---|---|
| Editar (or "Ver" without `partner:update`) | the viewer can open it (always, for who sees the list) | goes to `/parceiros/{id}` |
| Contas para pagamento | owner or `partner_payment_account:read` | goes to `/parceiros/{id}/contas-para-pagamento` (`payment-accounts.md`) |
| Impostos retidos | grain merchant only: owner or `withholding_tax:read` | goes to `/parceiros/{id}/impostos-retidos` (`producer-withholdings.md`) |
| Remover | owner or `partner:delete` | the dialog below, then `DELETE /partners/{id}` (`party_partner_remove`) → 200 with the partner, removed; 404 `not_found` (already gone: the list is read again), 409 `conflict` (a toast) |

**Remover confirmation (`simple`):** title "Remover o parceiro {nome}?"; text "Ele sai da lista de parceiros. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Parceiro removido." and the list reloads; if it was the only row on the last page, the page goes back by one.

**What he still has open (user, 2026-12-29, GER-07: "Precisa haver um aviso").** The server removes without checking, so the dialog reads, each time it opens, the same things that hold the purge (ADR 0058), plus the purchases and sales still without a price and the withdrawals still without a fee, which have no bill yet, and warns. It is a warning, not a refusal: the person can always go on. The same dialog (`RemovePartnerDialog`) serves "Remover parceiro" of `partner-form.md`.

| Check | Read (`per_page=1`, the total of the answer, unless said) | Needs | Rows, each a link in a new tab |
|---|---|---|---|
| "o estoque" | `GET /stock-balances?owner_id=`, then with `negative=true`: the second are the debts, the difference the balances | `stock_balance:read` | "{n} saldos no estoque" → `/estoque/saldos?dono={id}&safra=todas`; "{n} dívidas de grão" → `/estoque/dividas-de-grao?dono={id}` |
| "as compras de grão" (grain merchant only) | `GET /purchases?producer_id=&status=pending` | `purchase:read` | "{n} compras de grão sem preço" → `/comercial/compras?produtor={id}&situacao=pending&periodo=todos&safra=todas` |
| "as vendas" | `GET /sales?buyer_id=&status=pending` | `sale:read` | "{n} vendas sem preço" → `/comercial/vendas?comprador={id}&situacao=pending&periodo=todos&safra=todas` |
| "as retiradas" (grain merchant only) | `GET /withdrawals?producer_id=&status=pending` | `withdrawal:read` | "{n} retiradas sem taxa" → `/comercial/retiradas?produtor={id}&situacao=pending&periodo=todos&safra=todas` |
| "as contas" | `GET /titles?partner_id=&status=open&kind=`, once per kind | `title:read` | "{n} contas a receber em aberto ({R$})" → `/financeiro/contas-a-receber?parceiro={id}`; "{n} contas a pagar em aberto ({R$})" → `/financeiro/contas-a-pagar?parceiro={id}` |
| "os contratos" | `GET /contracts?partner_id=&status=open`, on a farm with `kind=sale` | `contract:read` | "{n} contratos de compra ou venda abertos", on a farm "{n} contratos de venda abertos" → `/comercial/contratos?parceiro={id}&safra=todas` |
| "os contratos de serviço" (grain merchant only) | `GET /service-contracts?partner_id=&status=open` | `service_contract:read` | "{n} contratos de serviço abertos" → `/comercial/contratos/servico?cliente={id}&safra=todas` |
| "os contratos de sócio" (grain merchant only) | `GET /partner-contracts?status=open` with `seller_id=`, then with `buyer_id=` | `partner_contract:read` | "{n} contratos de sócio abertos, como vendedor" → `/comercial/contratos-de-socios?socio={id}&safra=todas`; "…, como comprador" → `?comprador={id}&safra=todas` |

- **Checking:** "Conferindo saldos, contas e contratos…", with the confirm button disabled until every read answers (no retries, so a failure shows at once). Coming back from a link's tab reads again, with the rows still on screen.
- **Something open:** `Alert` warning "Este parceiro ainda tem:" with the rows above zero (the singular for one), then "Se você remover, isso continua no sistema, com "Parceiro removido" no lugar do nome, e não dá mais para lançar nada novo para ele."; with a balance or a grain debt, also "O estoque dele fica parado: não dá mais para lançar entrada, saída nem transferência." (a stock line needs an owner not removed). The confirm button says "Remover mesmo assim".
- **No permission for a check (missing, or a 403):** in the same `Alert`, "Não foi possível conferir {checks}, porque você não tem permissão para ver. Pode haver algo em aberto."; the request is not made without the permission.
- **A read that failed:** "Não foi possível conferir {checks} agora. Pode haver algo em aberto." and "Tentar de novo", which reads only what failed.
- **Everything checked and nothing found:** "Sem saldo no estoque, dívida de grão, compra ou venda sem preço, retirada sem taxa, conta ou contrato em aberto."; on a farm "Sem saldo no estoque, dívida de grão, venda sem preço, conta ou contrato em aberto." It names what was read and never says "Nada em aberto". Not shown when a check was refused or failed.
- **What no read answers by partner,** always at the end of an answer: "Crédito do cliente e adiantamento de contrato não são conferidos aqui."
- All of it is in one `status` region, so a screen reader hears the answer when it arrives.

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo parceiro (`partner:create`) | goes to `/parceiros/novo` | none |
| Search, filter, page | change the URL, then the query | `GET /partners?page=&per_page=&search=&type=` (`party_partner_list`) → `{ data: [{ id, name, phone, document, types, state_registration, address, created_at, deleted_at }], meta }`, newest first. `search` matches the name without accents or case, or the start of the document; a blank or punctuation-only `search` returns every partner |
| Limpar filtros | clears `busca` and `tipo`, goes to page 1 | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no partner yet | `Empty` with icon `Handshake`, title "Nenhum parceiro cadastrado", text "Cadastre quem negocia com a companhia: clientes, produtores, transportadoras, corretores, fornecedores, motoristas e funcionários.", button "Cadastrar parceiro" (only with `partner:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum parceiro corresponde à busca ou ao tipo escolhido. Confira o que você digitou ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Opening the removal | what the partner still has open, in the dialog ("What he still has open") |
| Removing | the dialog's confirm button "Removendo…" |
| Success | toast "Parceiro removido." |

## Responsive

360 px: described above. The primary button "Novo parceiro" goes under the title, full width. From 768 px the table shows all columns; between 768 and 1023 px the "Telefone" column stays and the type badges wrap onto two lines.

## Accessibility

- The search is a labelled `search` landmark region; the `Select` is labelled "Tipo".
- The table has a hidden `caption` "Lista de parceiros"; the first column is the link; the actions column header is the hidden text "Ações".
- Type is a word in a badge. The result count changes with the filters and is announced politely ("21 parceiros encontrados").
- Focus after removal goes to the page heading.

## Acceptance criteria covered

None (no feature spec of its own). Derived: `list` filters `type` and `search`; the search matches the normalized name and the start of the document; removed partners are not listed.

From `docs/product/features/contract-broker.md`: **AC-17** (a partner can be registered as `Corretor` and the list filters by it) is the filter option "Corretor" and the checkbox of `partner-form.md`. From the employees feature (`docs/product/features/employees.md`): **AC-1** (a partner can have the type `Funcionário` and the list filters by it) is the option "Funcionário" and its checkbox; a funcionário is registered in one step from `screens/staff/employee-form.md`. The type Fornecedor (the procurement feature) is the option "Fornecedor" and its checkbox, with the same badge as the others.

## Open points

- Sorting is not offered: the API's order is fixed.
- Purging a partner (owner only, irreversible) has no screen in the foundation; see Q11 in `design-system.md`, section 14.
