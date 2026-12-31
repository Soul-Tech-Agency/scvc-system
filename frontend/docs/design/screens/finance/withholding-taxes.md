# Impostos cadastrados

**Route:** `/financeiro/impostos-retidos/impostos` · **Layout:** App · **Users:** the owner and whoever the owner trusts with the taxes (the financial clerk); read-only for anyone with only `withholding_tax:read` · **Permission to open:** owner or `withholding_tax:read`; the actions need `withholding_tax:create`, `withholding_tax:update`, `withholding_tax:delete` · **Company kinds:** grain merchant only (on a farm the page shows the "not available" state, 6.7, without calling the API; company-kinds.md)

Rules: `backend/crates/finance/docs/withholdings.md` (WithholdingTax, Usecases: withholding tax register, get, list, update, remove; Routes; Errors), `docs/product/features/purchase-tax-withholding.md` (AC-1, AC-4, AC-11, AC-17). Patterns: `design-system.md` 3.5 (List, `SectionNav`), 6.1, 6.5, 6.9, 7.3, 8, 9. The operation names (`finance_withholding_tax_*`) follow the module's pattern and are confirmed when the backend is built.

## Purpose

Keep the taxes the company withholds from what it pays a producer: the Funrural today, others tomorrow, each with its percentage, who it is paid to, and the day of the month it falls due. The registry is small (one to four rows), so the list has no search and no pager. It is the place to change a percentage when the law changes: the new one applies to the purchases from then on, and the old purchases keep theirs (AC-4).

A tax that some purchase already withheld is never removed, only turned off (**Inativo**): it stops being withheld in new purchases and the old ones keep it (AC-11).

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------+
| Impostos retidos                                                      [ + Novo imposto ]       |
| 2 impostos                                                                                     |
| Os impostos que a companhia retém do produtor nas compras de grão e paga ao governo.           |
|                                                                                                |
| Retenções   Impostos cadastrados                                                               |
|             ---------------------                                                              |
| [ Situação: Todos v ]                                                                          |
| +--------------------------------------------------------------------------------------------+ |
| | Imposto      Percentual  Nas compras novas        Pago a              Vence       Situação [..] | |
| |--------------------------------------------------------------------------------------------| |
| | Funrural     1,63%       [Retido]                 Receita Federal     dia 20      [Ativo]  [..] | |
| | Imposto B    0,20%       [Não retido]             Receita Federal     dia 10      [Inativo][..] | |
| +--------------------------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------------------------+
```

"Vence" is "dia {n}" with the full sentence in the `title`: "Vence no dia {n} do mês seguinte à competência. Em dia sem expediente, antecipa para o dia útil anterior." (or "…Em dia sem expediente, mantém o dia." for `none`; from `due_day_adjustment`, which the list response carries) "Nas compras novas" is the badge **Retido** or **Não retido** (outline, with `CheckCircle2` or `CircleSlash`): the default a new purchase starts with, which each producer's setting and each purchase can override. An inactive row is `text-muted-foreground` with the badge **Inativo**.

Phone (360 px): the situation `Select` inline; each tax is a list item:

```
+--------------------------------+
| Funrural                   [..]|
| 1,63% · Receita Federal        |
| Retido nas compras novas       |
| Vence no dia 20  [Ativo]       |
+--------------------------------+
```

## Components

`PageHeader`, `SectionNav`, `FilterBar` (`Select`, "Limpar filtros"), `DataTable` with `mobileRow` (no pager: `per_page=100`), `Badge` (6.9), `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Situação | "Situação: Todos" | Todos; Ativos (`true`); Inativos (`false`) | `ativo` (`true` or `false`; absent for Todos) | `active` |

"Limpar filtros" puts it back to Todos. The default is every tax, because a company has few and an inactive one still explains old purchases.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Imposto | the name as a link to `/financeiro/impostos-retidos/impostos/{id}` | left | `name` |
| Percentual | the rate as `7.3` writes it ("1,63%") | right, `tabular-nums` | `rate` (a decimal string, `"1.63"`) |
| Nas compras novas | the badge Retido or Não retido | left | `withheld_by_default` |
| Pago a | the payee's name ("Parceiro removido" when `payee_name` is `null`), as a link to `/parceiros/{payee_id}` with `partner:read` | left | `payee_id`, `payee_name` |
| Vence | "dia {n}" | right, `tabular-nums` | `due_day` |
| Situação | the badge Ativo (`success`, `CheckCircle2`) or Inativo (`secondary`, `CircleSlash`) | left | `active` |
| (Ações) | `MoreHorizontal` menu | right | — |

The order is the API's: `name`, then `id`.

## Row actions

The menu button is named "Ações do imposto {nome}".

| Item | Visible when | What it does |
|---|---|---|
| Editar (or "Ver" without `withholding_tax:update`) | always | goes to `/financeiro/impostos-retidos/impostos/{id}` |
| Ver as retenções | owner or `purchase:read` | goes to `/financeiro/impostos-retidos?imposto={id}` |
| Desativar (an active tax) / Ativar (an inactive one) | owner or `withholding_tax:update` | the confirmation below |
| Remover | owner or `withholding_tax:delete`; after a `Separator`, `text-destructive` | the confirmation below |

**Desativar (`simple`):** title "Desativar o imposto {nome}?"; text "Ele deixa de ser retido nas compras novas. As compras que já retiveram o imposto continuam como estão."; buttons "Cancelar" and "Desativar" (pending "Desativando…"). It asks "Por que o imposto deixa de ser retido?" (at least 10 characters; the owners are told in the bell with it; user, 2026-12-29, FIS-P5), and "Desativar em vez de remover" asks the same. Ativar asks nothing. Success: toast "Imposto desativado."

**Ativar (`simple`):** title "Ativar o imposto {nome}?"; text "Ele volta a ser retido nas compras novas, como o padrão dele e o de cada produtor mandam."; buttons "Cancelar" and "Ativar" (pending "Ativando…"). Success: toast "Imposto ativado."

**Remover (`simple`):** title "Remover o imposto {nome}?"; text "Ele sai do cadastro, e o padrão de cada produtor para este imposto também. Só é possível se nenhuma compra reteve o imposto. Esta ação não pode ser desfeita."; the field "Motivo" (one line, required, at least 10 characters; user, 2026-12-30), with the help "Pelo menos 10 caracteres. Fica guardado no histórico."; buttons "Cancelar" and "Remover" (pending "Removendo…"). Without a reason, "Diga por que o imposto está sendo removido."; with a short one, "Escreva o motivo com pelo menos 10 caracteres."; a 422 `invalid` on `reason` goes under the field too. It is sent as `reason` in the `DELETE`, and nobody is told in the bell. Success: toast "Imposto removido." If the API refuses with `withholding_tax_in_use` ("Este imposto já foi retido em compras. Desative-o em vez de removê-lo."), its message shows in an `Alert` inside the dialog, which stays open, a button "Desativar em vez de remover" is added beside "Cancelar", and the field becomes the one of Desativar with what was typed kept in it and the focus on it, so a screen reader hears the new question (the button sends the deactivation with that reason and closes with the toast "Imposto desativado."). An active tax, for who has no `withholding_tax:update`: no such button, the field stays "Motivo", and the `Alert` adds "Peça a quem pode editar os impostos para desativá-lo.". Any other error is a toast (section 9).

## Actions

| Action | What it does | Call |
|---|---|---|
| Novo imposto (`withholding_tax:create`) | goes to `/financeiro/impostos-retidos/impostos/novo` | none |
| Open the list; filter | changes the URL, then the query | `GET /withholding-taxes?active=&per_page=100` (`finance_withholding_tax_list`) → `{ data: [{ id, name, rate, withheld_by_default, active, payee_id, payee_name, due_day, created_at, deleted_at }], meta }`, ordered by `name`, `id` |
| Desativar, Ativar | the confirmation | `PATCH /withholding-taxes/{id}` `{ active }`, with `withholding_reason` when it is turned off (`finance_withholding_tax_update`) |
| Remover | the confirmation | `DELETE /withholding-taxes/{id}` (`finance_withholding_tax_remove`); also removes the producers' settings for it |

After a row action the list is fetched again.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, the `SectionNav`, and the filter; 3 skeleton rows (3 list items on a phone) |
| Empty, none registered | `Empty` with icon `Percent`, title "Nenhum imposto cadastrado", text "Cadastre os impostos que a companhia retém do produtor, como o Funrural, com o percentual de cada um. As compras de grão passam a descontar o que for retido.", button "Cadastrar imposto" (only with `withholding_tax:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum imposto corresponde à situação escolhida.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Success | the toasts above |

## Responsive

360 px as above; the primary button "Novo imposto" goes under the title, full width.

## Accessibility

- Table `caption` "Lista de impostos retidos"; the first column is the link; the badges are words with icons (Retido, Não retido, Ativo, Inativo).
- The count under the title is announced politely after a filter changes. Focus after a removal goes to the page heading.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-1 (the tax is listed; a repeated name is refused) | the list; the refusal is in `withholding-tax-form.md` |
| AC-4 (a changed rate does not change old purchases) | the sentence of the edit form; the list shows the current rate only |
| AC-11 (an inactive tax is not withheld; one that was withheld is not removed, only deactivated) | Desativar, Ativar, and the `Alert` of Remover |
| AC-17 (a member without `withholding_tax:*` cannot change the registry) | the actions are absent without the permission; the page itself needs `withholding_tax:read` |

## Open points

- The module does not say whether the list of taxes is paginated; with a handful of rows it asks for `per_page=100` and shows no pager, as the other small lists do.
