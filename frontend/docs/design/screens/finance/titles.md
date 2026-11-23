# Payables and receivables (contas a pagar e a receber)

## Purpose, users, route

- **Purpose:** what the company owes and is owed, by installment and due date: manual titles (energy, salaries, a loan) and the ones operations generate (a grain purchase, a sale, a withdrawal's fee, a freight, an input purchase). The daily question: "what is due today and what is late?"
- **Users:** the office clerk (daily: pays, receives, registers bills), the owner (cash position, overdue).
- **Routes:** list `/financeiro/titulos`; detail `/financeiro/titulos/[id]` (a page: installments, baixas, origin); new `/financeiro/titulos/novo` (a page: installments make it more than 8 fields). Menu: Financeiro > Contas a pagar e a receber, owner or `title:read`. Both company kinds.
- **API:** `GET /titles?page&per_page&kind&partner_id&category_id&status&due_from&due_to&origin`, `POST /titles`, `GET /titles/{id}`, `PATCH /titles/{id}` (`description`, `category_id`, `installments`), `DELETE /titles/{id}`. `POST /titles/{id}/purge` exists and is not offered (Q49, decided U-B 2026-11-23: titles keep "Excluir" only).
- `TitleData`: `id`, `kind`, `partner_id`, `description`, `category_id`, `origin`, `origin_id`, `amount` (sum of installments), `installments[]` (`number`, `due_on`, `amount`, `settled`, `status`, `overdue`), `created_at`, `deleted_at`.
- Labels: `README.md`.

## List

```
Contas a pagar e a receber                                 [+ Nova conta]
[ A pagar | A receber | Todas ]                                  (Tabs = kind)
+---------------------------------------------------------------------------------+
| [Parceiro v] [Categoria v] [Situação: Em aberto v] [Origem v]                   |
| [Vencimento de ..] [até ..]  [Limpar filtros]                                   |
+---------------------------------------------------------------------------------+
| Próx. vencimento  Parceiro          Descrição                    Situação     Parcelas  Valor (R$)   Em aberto (R$) [..]|
| 15/11/2026        Copel             Energia novembro             [Vencida]    1/1       1.240,00     1.240,00           |
| 21/11/2026        João da Silva     Compra de Milho em 21/11/2026 [Em aberto] 0/2       21.960,00    21.960,00          |
| 30/11/2026        Coop. Vale        Venda de Soja em 19/11/2026  [Parcial]    0/1       48.000,00    18.000,00          |
+---------------------------------------------------------------------------------+
| Total da página                                                  69.440,00 / 41.200,00 (same kind only)        |
| 1-20 de 64                         [20 v] por página       [<] 1 2 3 [>]            |
+---------------------------------------------------------------------------------+
```

- **Kind** as `Tabs` "A pagar" / "A receber" / "Todas" (URL `kind`; default **A pagar**, the clerk's first task). With "Todas", a Tipo column (badge) appears and the page total is hidden (it would mix signs).
- **Columns:** Próx. vencimento (earliest `due_on` among installments not settled, computed from `installments`; `–` when all are settled), Parceiro, Descrição (the link to the detail; origin as a muted second line "Compra", "Frete"... when not manual), Situação (title-level, computed: "Vencida" if any installment is overdue, else "Parcial" if anything is settled and something is open, else "Em aberto", or "Paga"/"Recebida" when all are settled), Parcelas ("{settled installments}/{total}"), Valor (R$) (`amount`), Em aberto (R$) (`amount` − Σ`settled`), row actions.
- **Order:** the API's (next open due date, settled titles last).
- **Filters** (URL, API names): `partner_id` (`EntityCombobox` partners), `category_id` (`Select` of categories of the tab's kind: expense for A pagar, income for A receber), `status` (`Select`: "Todas" (no `status`), "Em aberto" `open`, "Vencidas" `overdue`, "Quitadas" `settled`), `origin` (`Select`: Todas, Manual, Compra, Venda, Retirada, Frete, Compra de insumo), due period `due_from`/`due_to` (`PeriodFilter` date mode; presets Hoje, Esta semana, Este mês, Próximos 30 dias, Vencidas até hoje).
- **Default filter:** `status=open` shown as a chip "Em aberto" (the API's `open` is assumed to include overdue and partial installments: Q41). The chip can be cleared to see settled titles too.
- **Row actions** (`DropdownMenu`, "Ações da conta {descrição}"): "Dar baixa" (primary, also a visible `ghost` button on `lg`: opens the settlement dialog of `settlements.md` on the first open installment; `settlement:create`), "Ver detalhes", "Editar" (`title:update`; manual titles, or generated titles for description/category/installments within the rules), "Excluir" (`title:delete`; only manual titles without baixas: hidden otherwise), destructive last.
- **Total da página:** sum of Valor and Em aberto of the visible rows when one kind is shown (not across pages, 5.1; Q26).
- **`base`:** cards: partner (title), description muted, status badge, due date, "Em aberto R$ …" `text-lg`, a "Dar baixa" button in the card (44 px).
- **`md`:** Parcelas and Valor hidden below `lg`.
- **Keyboard:** `n` new; `b` "Dar baixa" on the focused row; `j`/`k`, Enter.

## Detail `/financeiro/titulos/[id]`

```
< Contas a pagar e a receber
Compra de Milho em 21/11/2026     [A pagar] [Em aberto]          [Dar baixa] [...]
João da Silva · Compra de grão · origem: Compra (link)

Valor R$ 21.960,00   Pago R$ 0,00   Em aberto R$ 21.960,00

Parcelas
| Nº | Vencimento  | Valor (R$) | Pago (R$) | Situação    |              |
| 1  | 21/12/2026  | 10.980,00  | 0,00      | [Em aberto] | [Dar baixa]  |
| 2  | 20/01/2027  | 10.980,00  | 0,00      | [Em aberto] | [Dar baixa]  |

Baixas
| Data       | Parcela | Conta        | Valor   | Juros e multa | Desconto | Total   |            |
| (none yet: "Nenhuma baixa ainda.")                                                       |

Detalhes: Categoria, Origem, Cadastrada em, Código (copy)
```

- Header: description, kind badge, title status; partner (link to `/parceiros?parceiro=`), category, origin with a link to the operation (purchase `/financeiro/compras?compra=`, sale `?venda=`, withdrawal `?retirada=`, freight `?frete=`, input purchase `/financeiro/compras-de-insumo/[id]`).
- Summary figures: Valor, Pago/Recebido (Σ`settled`), Em aberto.
- **Parcelas:** one row per installment with "Dar baixa" when not settled.
- **Baixas:** `GET /settlements?title_id={id}` (`settlements.md`), each with "Estornar baixa" in its row menu (`settlement:delete`).
- Actions: "Dar baixa" (first open installment), `DropdownMenu` "Mais ações": "Editar", "Excluir" (manual without baixas), "Ver histórico de alterações" (audit link, 14.4).
- A title generated by an operation shows an `Alert` (info): "Esta conta foi gerada por {uma compra | uma venda | uma retirada | um frete | uma compra de insumo}. O valor total vem da operação." When its operation is `reverted` (README): `Alert` warning: "A {operação} foi desfeita, mas esta conta já tinha baixas e foi mantida. Resolva as baixas por aqui." (from `stock-and-pricing.md` step 5).

## Form: new and edit `/financeiro/titulos/novo`, `/financeiro/titulos/[id]/editar`

```
Nova conta
Tipo          (o) A pagar   ( ) A receber
Parceiro      [ Copel                                 v]
Descrição     [ Energia novembro                       ]
Categoria     [ Energia                               v]
Parcelas      Valor total [ R$ 1.240,00 ]  Nº de parcelas [1]  Primeiro vencimento [15/12/2026] Intervalo [30] dias  [Gerar parcelas]
| Nº | Vencimento   | Valor (R$)   |     |
| 1  | [15/12/2026] | [ 1.240,00 ] | [x] |
[+ Adicionar parcela]                     Soma das parcelas: R$ 1.240,00
                                      [Cancelar]  [Cadastrar e adicionar outra]  [Cadastrar conta]
```

| Label | Component | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Tipo | `RadioGroup` | yes | the list's tab (A pagar) | "Escolha se é a pagar ou a receber." | `kind` |
| Parceiro | `EntityCombobox` partners + "Cadastrar parceiro" | yes | none | "Escolha o parceiro." | `partner_id` |
| Descrição | `Input` | yes | empty | "Informe a descrição." | `description` |
| Categoria | `Select` of categories of the kind (Despesa for A pagar, Receita for A receber); "Cadastrar categoria" at the end (`category:create`) | yes | none | "Escolha a categoria." | `category_id` |
| Parcelas: Vencimento | `DateInput` per row | yes | from the generator | "Informe o vencimento." | `installments[i].due_on` |
| Parcelas: Valor | `MoneyInput` per row | yes | from the generator | "Informe um valor maior que zero." | `installments[i].amount` |

- **Installment generator** (UI only, not sent): Valor total, Nº de parcelas (1–60), Primeiro vencimento (default today), Intervalo em dias (default 30) → "Gerar parcelas" fills the table, splitting cents evenly with the remainder on the last installment. Rows stay editable; "Soma das parcelas" updates live (`aria-live="polite"`).
- At least one installment ("Adicione pelo menos uma parcela."). Installments are sent sorted by due date (the API numbers them).
- **Edit** (title "Editar conta", primary "Salvar"): sends only changed fields. Tipo and Parceiro are read-only with the lock icon ("Não pode ser alterado depois de criado."). Installments are editable only while no installment has a baixa; otherwise the table is read-only with the help "Estorne as baixas para mudar as parcelas.". On a generated title the installments' total is locked: the generator is hidden, the row values stay editable, and the sum must stay equal to the original total ("A soma precisa continuar em R$ {total}.").

## Actions

| Action | What it does |
|---|---|
| Cadastrar conta | `POST /titles`. 201: toast "Conta cadastrada.", go to its detail. |
| Cadastrar e adicionar outra | same; stays, keeps Tipo and Categoria, clears the rest, focus on Parceiro. |
| Salvar | `PATCH /titles/{id}`. 200: toast "Conta salva.", back to the detail. |
| Excluir | `ConfirmDialog` level 1: "Excluir a conta {descrição}?" / "Ela deixa de aparecer nas listas e no relatório." (**proposed copy**) / "Cancelar", "Excluir". `DELETE /titles/{id}`. Toast "Conta excluída.", back to the list. |
| Dar baixa | `settlements.md` |

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` + `field` (`kind`, `partner_id`, `description`, `category_id`, `installments`, `installments.{i}.due_on`, `installments.{i}.amount`) | under the field or the row |
| 422 `category_kind_mismatch` | under Categoria |
| 422 `title_total_fixed` | under the installments table (the sum) |
| 422 `title_has_settlements` | top `Alert`; the installments table becomes read-only |
| 422 `title_generated` (remove) | toast; the action is hidden for generated titles, so this only happens on a race |
| 404 `not_found` (partner or category gone) | top `Alert` with the message |
| 409 `conflict` (version: someone settled or edited it) | `Alert` "Recarregar" |
| 403 | toast |

## States

| State | Text |
|---|---|
| Loading | table skeleton; detail block skeletons |
| Empty, never had | `Empty` icon `Receipt`, "Nenhuma conta a pagar ainda" / "Nenhuma conta a receber ainda" (by tab), "Cadastre contas como energia e salários. Compras, vendas, retiradas e fretes geram as suas sozinhos.", "Nova conta" (`title:create`) |
| Empty with the default "Em aberto" | "Nada em aberto" / "Todas as contas estão quitadas." / "Ver quitadas" (clears the status) |
| Empty, filtered | "Nada encontrado" / "Nenhum resultado para os filtros escolhidos." / "Limpar filtros" |
| Error | `ErrorState` |
| No permission | "Você não tem acesso a esta tela" |
| Not found (detail) | "Não encontramos esta conta" / "Voltar para a lista" |

## Responsive and accessibility

- 360 px: cards; the form's installments become stacked cards (Nº, Vencimento, Valor, remove) with "Adicionar parcela" below; fixed bottom bar with the primary.
- Overdue is badge text + icon + the date; never only red.
- Table caption "Contas a pagar" / "Contas a receber"; money read with "reais" (`sr-only`).
- Installment rows: the remove button `aria-label` "Remover parcela {n}"; the sum is announced politely.

## Acceptance criteria covered

No feature spec. Follows `crates/finance/CLAUDE.md` Title, Installment, and usecases: at least one installment; category of the right kind; a generated title keeps its total; installments change only without baixas; only manual titles without baixas are removed; list ordered by next open due date; filters kind, partner, category, status, due period, origin.

## Questions

Q41 (does `status=open` include partial and overdue?), Q42 (title names elsewhere), Q44 (find an operation's title), Q26 (totals per filter).
