# Categorias

**Route:** `/financeiro/categorias` · **Layout:** App · **Users:** the owner or manager (decides the sectors the money is told by), the financial clerk; read-only for anyone with only `category:read` · **Permission to open:** owner or `category:read`; the actions need `category:create`, `category:update`, `category:delete` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/categories-and-report.md` (Category, Category and report usecases, Errors). Contract: `src/infra/http/category.rs` (`finance_category_*`). Patterns: `design-system.md` 6.1, 6.4, 6.5, 6.6, 6.9 (categories), 8.

## Purpose

The categories say what a conta or a lançamento is for (energia, salários, combustível), so the company can see how much goes to each sector. A category is a despesa or a receita, and that never changes.

The system keeps six of its own, which the generated contas use: "Compra de grão", "Frete", "Comissão de corretagem" (the broker's conta, `BrokerCommission`), and "Impostos retidos" (the month's withheld tax, `WithheldTax`) (despesas), "Venda de grão" and "Taxa de secagem e limpeza" (receitas). The two new ones (Comissão de corretagem and Impostos retidos) reach the companies that already exist as `backend/crates/finance/docs/categories-and-report.md` (Category) says, so a company's list may show them from the day the features are released. "Impostos retidos" is not the company's own suggestion "Impostos", which stays an ordinary category. They can be renamed and not removed. The company also starts with suggestions (Energia, Salários, Combustível, Manutenção, Impostos, Outras despesas, Outras receitas), which are ordinary categories.

A company always has categories: they are created the first time the list is read, so this list is never empty.

## Layout

```
+------------------------------------------------------------------------------+
| Categorias                                           [ + Nova categoria ]    |
| 11 categorias                                                                |
| Para que serve cada conta e cada lançamento.                                 |
|                                                                              |
| [ Tipo: Todos v ]                                                            |
| +--------------------------------------------------------------------------+ |
| | Nome                          Tipo        Origem                     [..]| |
| |--------------------------------------------------------------------------| |
| | Combustível                   [Despesa]                              [..]| |
| | Compra de grão                [Despesa]   [Do sistema]               [..]| |
| | Energia                       [Despesa]                              [..]| |
| | Taxa de secagem e limpeza     [Receita]   [Do sistema]               [..]| |
| | Venda de grão                 [Receita]   [Do sistema]               [..]| |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

**Payroll categories (#158).** Who sees Contas a pagar without the pay (`title_without_salary:read` and not `salary:read`) doesn't see the categories with `is_payroll` here, nor in the count, nor in any `CategorySelect`, except the one of the payment to an employee: the API still sends them to who has `employee_payment:create`, for that form alone.

The order is the API's (`kind, name, id`): despesas first, then receitas. The list is small: `per_page=100`, with the pager only past 100.

Phone (360 px): the filter stays inline; list rows: the name, the type badge, and "Do sistema" below, the actions button at the top right.

## Components

`PageHeader`, `FilterBar` (`Select`), `DataTable` with `mobileRow`, `Badge` (6.9), `DropdownMenu`, `Dialog` (create and rename), `ConfirmDialog` (`simple`), `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filter

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Tipo | "Tipo: Todos" | Todos; Despesas (`expense`); Receitas (`income`) | `tipo` (the API's value) | `kind` |

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Nome | the name; plain text (the row has no page: renaming is a dialog) | left | `name` |
| Tipo | the badge Despesa or Receita | left | `kind` |
| Origem | the badge "Do sistema" for a system category; empty otherwise | left | `system_key` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Renomear | owner or `category:update` | opens the dialog below |
| Ver contas desta categoria | owner or `title:read` | goes to `/financeiro/contas-a-pagar?categoria={id}&situacao=todas` (a despesa) or `/financeiro/contas-a-receber?categoria={id}&situacao=todas` (a receita) |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=category&registro={id}` |
| Remover | owner or `category:delete`; separated by a `Separator`, `text-destructive`. Disabled with the second line "Usada pelo sistema." for a system category | the confirmation below |

The menu button is named "Ações da categoria {nome}".

**Remover confirmation (`simple`):** title "Remover a categoria {nome}?"; text "Ela sai da lista de categorias. Só é possível se nenhuma conta nem lançamento a usa. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Categoria removida." and the list reloads. If the API refuses with `category_in_use`, its message shows in an `Alert` inside the dialog, with the line "Mude a categoria das contas e dos lançamentos que a usam e tente de novo." and the link "Ver contas desta categoria". With `system_category` the message shows alone.

## Dialog: Nova categoria, Renomear categoria

```
+--------------------------------------------------------------+
| Nova categoria                                          [x]  |
| Diga para que serve e se é uma despesa ou uma receita.       |
|                                                              |
| Nome                                                         |
| [____________________________________________]              |
| Tipo                                                         |
| (•) Despesa    ( ) Receita                                   |
|                                                              |
|                        [ Cancelar ] [ Cadastrar categoria ]  |
+--------------------------------------------------------------+
```

When renaming, the title is "Renomear a categoria {nome}", the description "Só o nome muda. O tipo não pode ser alterado.", "Tipo" is a `LabeledValue`, and for a system category an `Alert` info adds "Esta categoria é usada pelo sistema nas contas que ele gera. Você pode mudar o nome, mas não removê-la." The button is "Salvar".

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Nome | `Input`, text, autofocus, max 200 characters (the API's limit) | yes | empty; the current name when renaming | "Informe o nome da categoria." · from the API (`category_name_in_use`, 409, no `field`) when it is taken: "Já existe uma categoria com este nome nesta companhia." | `name` |
| Tipo | `RadioGroup`: Despesa (`expense`), Receita (`income`) | yes (new only) | the filter's value when the list is filtered to one kind, else none | "Escolha se é despesa ou receita." | `kind` |

`sm:max-w-md`. The footer follows 6.4. Esc and the close button close it with no question.

## Actions

| Action | What it does | Call |
|---|---|---|
| Nova categoria (`category:create`) | opens the dialog; on 201 it closes, toast "Categoria cadastrada.", the list reloads | `POST /categories` with `name`, `kind` (`expense` or `income`) (`finance_category_register`) |
| Renomear | opens the dialog; on 200 it closes, toast "Alterações salvas." | `PATCH /categories/{id}` with `name` only; any other field is a 400 (`finance_category_update`) |
| Open the list; filter | changes the URL, then the query | `GET /categories?page=1&per_page=100&kind=` (`finance_category_list`; the first read creates the system categories and the suggestions) |
| Remover | the confirmation above | `DELETE /categories/{id}` (`finance_category_remove`; 422 `system_category` or `category_in_use`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header; 6 skeleton rows (5 list items on a phone) |
| Empty, no category | not expected (the first read creates the system categories), but drawn in case the API answers an empty list: `Empty` with icon `Tags`, title "Nenhuma categoria cadastrada", text "Para que serve cada conta e cada lançamento." (the page description), and, with `category:create`, the button "Nova categoria" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma categoria corresponde ao tipo escolhido.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| 409 `category_name_in_use` | under "Nome": the API's message, with the focus on the field. The generic 409 `conflict` (two registrations at the same time) is a toast and the person tries again |
| Saving, removing | "Salvando…", "Cadastrando…", "Removendo…" on the buttons; the dialogs do not close until the API answers |
| Success | the toasts above |

## Responsive

360 px as above; the primary button goes under the title, full width. The dialogs are full width with a stacked footer (6.4); the two type options stack at 44 px.

## Accessibility

- Table `caption` "Lista de categorias"; the type and "Do sistema" are words in badges with icons (Despesa `ArrowUpFromLine`, Receita `ArrowDownToLine`, Do sistema `Lock`). The `Select` of the type lists "Todos", "Despesas", and "Receitas" (the plurals; the badges say the singulars).
- The dialog's focus starts on "Nome" and returns to the button or menu item that opened it; the rename of a system category keeps its explanation as visible text.
- Focus after a removal goes to the page heading.

## Acceptance criteria covered

None (no feature spec). Derived from Category: a name is unique among the categories not removed; the kind is fixed; a system category is renamed and never removed (`system_category`); a category in use by a conta or a lançamento is not removed (`category_in_use`); `list` is ordered by `kind, name, id` and filters by `kind`; the categories are created on the first read.

## Open points

- None. The generated contas' categories (the four system ones) are chosen by the system; the only way to change a generated conta's category is its edit form (`title-form.md`).
