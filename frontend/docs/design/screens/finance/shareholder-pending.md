# A lançar (itens pendentes da conta corrente)

**Route:** none of its own. A section at the top of the statement (`shareholder-statement.md`, `/financeiro/conta-corrente-de-socios/{partner_id}`), a badge and an alert on the list (`shareholder-accounts.md`), and a block in the Position (`shareholder-position.md`) · **Layout:** App · **Users:** the office clerk and the owner resolve; whoever reads the account sees the items · **Permission:** to see: owner or `shareholder_account:read`; to resolve: owner, or `shareholder_account:read` + `shareholder_account:post` + `settlement:create` · **Company kinds:** `grain_merchant` only · **Status:** proposed

Rules: ADR 0047 D4.5 (the worklist, causes and resolutions), D4.1 (the persisted exception), D4.3, D6.4, D8.1, D8.2. Contract: `GET /shareholder-ledger-pending` (`finance_shareholder_ledger_pending_list`, `full_read`) and `POST /shareholder-ledger-pending/{id}/resolve` `{ resolution, reason?, version }` (`finance_shareholder_ledger_pending_resolve`) — **neither is in the OpenAPI fragment yet**; the fields below are the ones the screen needs (gap 1). Patterns: `patterns-dialogs.md`, `patterns-states.md`, `period-close-month.md` (closed-month text). Texts: all proposto unless *existente*.

## Purpose

Some effects on the ledger happen with **nobody signed in** (an integration key posted a ticket, a purchase was priced or undone by an event) or in a **closed month**. The system never writes a ledger row without a member behind it and never changes a closed month. Those effects wait here, as **“A lançar”**, for a member to finish them.

- Items are **outside every balance**: not in the saldo, not in the opening, closing or running balance, not in any total (D4.5). Every place that shows them says so.
- One item has one cause and one or two ways to finish it. Finishing it is always a written decision (a click with the choice; a reason when the choice says "already settled elsewhere").

```mermaid
flowchart TD
    A["Evento sem membro, ou desfazer em mês fechado"] --> B["Item A lançar (pendente)"]
    B --> C{"Causa"}
    C -->|"grain_sale"| D["Lançar na conta corrente (baixa da conta a pagar)"]
    C -->|"grain_sale"| D2["Quitada por outra baixa (motivo; só sem valor em aberto)"]
    C -->|"grain_sale_undo"| E["Estornar o crédito (ReverseEntryDialog)"]
    C -->|"closed_month_offset"| F["Desfazer a baixa (mês aberto)"]
    D --> G["Item resolvido; extrato atualizado"]
    D2 --> G
    E --> G
    F --> G
```

## Where items are seen

| Where | What |
|---|---|
| List (`shareholder-accounts.md`) | an `Alert` `warning` "{n} item a lançar" / "{n} itens a lançar" and a column badge "{n} a lançar" per sócio |
| Statement (`shareholder-statement.md`) | the section **“A lançar”** above the table, with a notice in the header: "{n} item a lançar: fora do saldo até alguém lançar." |
| Position (`shareholder-position.md`) | a block "A lançar (fora das somas)" with the same lines, read-only, and the link "Ver na conta corrente" (changes listed at the end) |
| Conversion preview (`shareholder-conversion.md`) | `pending_items: n` of the preview: a warning line "Este sócio tem {n} item a lançar. Eles não entram no saldo mostrado." |
| Export (CSV, print) | a separate block, never mixed with the entries (`shareholder-statement.md`) |

## The section “A lançar” (on the statement)

`h2` "A lançar" with the count and, at the right, the sum **of the open amounts as a muted line "Fora do saldo: R$ {x}"** (a sum of items, never added to anything). A `ul`; each item is a card-like row (`border`, `rounded-md`, not a table: each has its own sentence and action). An item is **not** a ledger entry: no running balance, no date column, no "Estornado" mark.

```
A lançar · 2 itens                                       Fora do saldo: R$ 5.400,00
+--------------------------------------------------------------------------------+
| (clock) Compra de grão precificada sem ninguém conectado          R$ 5.000,00 |
| Conta: Compra de milho 12/01/2026. Em aberto: R$ 5.000,00.                     |
| Falta lançar o crédito dele na conta corrente.   Desde 12/01/2026  [ Lançar ]  |
+--------------------------------------------------------------------------------+
| (clock) Compra desfeita, crédito ainda na conta                   R$ 400,00   |
| Conta: Compra de milho 13/01/2026. O crédito de R$ 400,00 continua no extrato. |
| Estorne o crédito para desfazer a baixa.         Desde 13/01/2026 [ Estornar ] |
+--------------------------------------------------------------------------------+
```

Item text by cause (all proposto; `{conta}` is the conta's description, linked to the title with `title:read`; the amount is `amount`; "Desde" is `created_at`):

| `cause` | Title line | Body line | Primary action |
|---|---|---|---|
| `grain_sale` | "Compra de grão precificada sem ninguém conectado" | "Conta: {conta}. Em aberto: R$ {x}. Falta lançar o crédito dele na conta corrente." | "Lançar" (opens `ResolvePendingDialog`, choice A) · secondary link "Já foi quitada de outro jeito" (choice B) |
| `grain_sale_undo` | "Compra desfeita, crédito ainda na conta" | "Conta: {conta}. O crédito de R$ {x} continua no extrato. Estorne o crédito para desfazer a baixa." | "Estornar o crédito" → `ReverseEntryDialog` for the named `entry_id` (`shareholder-entry-dialogs.md`); the item is resolved in the same step |
| `closed_month_offset` | "Baixa em mês fechado, estorno já lançado" | "O estorno entrou em {dd/MM/yyyy}, mas a baixa de {mm/aaaa} ficou porque o mês está fechado. Falta desfazer a baixa." | "Desfazer a baixa" when that month is open; otherwise the button is disabled with the second line "O mês {mm/aaaa} está fechado. Reabra o mês antes." and the link "Ver o fechamento de {mm/aaaa}" |

Without the permission to resolve, the action buttons are not drawn and the item reads "Peça a quem pode lançar na conta corrente de sócios." as its last line. A `Badge` with `Clock` and the word "A lançar" is on each item (never colour alone).

## `ResolvePendingDialog`

A `Dialog` (fields), `sm:max-w-md`. Opened by "Lançar", "Já foi quitada de outro jeito" or "Desfazer a baixa". It names the item, says what will change, and has one confirm. "Estornar o crédito" does **not** use this dialog: it uses `ReverseEntryDialog` so the reason rules are the same everywhere.

### Choice A: “Lançar na conta corrente” (cause `grain_sale`, resolution `post`)

```
+--------------------------------------------------------------+
| Lançar na conta corrente                                [x]  |
| Compra de milho 12/01/2026 · Marco Antônio Martins Ramos     |
|                                                              |
| A conta a pagar de R$ 5.000,00 é baixada contra a conta      |
| corrente, sem mexer em nenhuma conta do banco, e o crédito   |
| entra no extrato dele. O saldo passa de "Zerado" para        |
| "A favor de Marco: R$ 5.000,00".                             |
|                                                              |
|                     [ Voltar ] [ Lançar ]                    |
+--------------------------------------------------------------+
```

No field except what the API needs: `{ resolution: "post", version }`. The amount is the conta's **whole open amount** (D4.5); the date of the entry is the API's rule (gap 2). Confirm "Lançar" (pending "Lançando…"): `POST /shareholder-ledger-pending/{id}/resolve`. 200/201: toast "Item lançado."; the section, the statement and the conta are read again; focus to the "A lançar" heading (the item is gone).

### Choice B: “Já foi quitada de outro jeito” (`settled_elsewhere`)

Only offered when the conta has **no open amount** (the item shows it: "Em aberto: R$ 0,00"). Field: **Motivo** (`Textarea`, 10 to 200, one paragraph; "Escreva o motivo (pelo menos 10 caracteres)." proposto; API `reason`, required). Text: "A conta já foi quitada por outra baixa (dinheiro, encontro de contas). Nada entra na conta corrente. Fica registrado quem decidiu e por quê." Confirm "Registrar" (pending "Registrando…"). If the conta still has an open amount the API answers 422 `shareholder_pending_title_open`: `Alert` "Esta conta ainda tem valor em aberto: lance na conta corrente." and the dialog offers "Lançar" instead.

### Choice C: “Desfazer a baixa” (`closed_month_offset`, resolution `reverse_offset`)

`{ resolution: "reverse_offset", version }`. Text: "A baixa de {mm/aaaa} é desfeita. {A conta a pagar volta ao que era antes da compra | A cobrança volta a ser uma conta “Estornado”}. O estorno que já está no extrato não muda." The exact sentence by the item's origin (a purchase's conta: "A conta a pagar segue o desfazer da compra."; a conversion's receivable: "A conta a receber passa a ficar Estornado."). Confirm "Desfazer a baixa" (`destructive`; pending "Desfazendo…"). Disabled with the closed-month text above when that month is closed.

## Errors (all dialogs)

| Answer | Where | Text |
|---|---|---|
| 422 `shareholder_pending_title_open` | `Alert` in the dialog | "Esta conta ainda tem valor em aberto: lance na conta corrente." |
| 422 `period_closed` | under the date, or `Alert` | "O mês {mm/aaaa} está fechado. Lance com uma data de um mês aberto." (API) |
| 409 `conflict` (the item changed or was resolved by someone else) | `Alert` + "Atualizar" | "Este item mudou desde que você abriu. Atualize e tente de novo." |
| 404 | the dialog closes | toast "Este item não existe mais."; the section is read again |
| 403 | `Alert`; permissions refreshed | "Você não tem permissão para esta ação." |
| 422 `invalid` (reason) | under the field | the API's message |
| Network | `Alert` | "Sem conexão com o servidor. Confira a internet e tente de novo." |

## States

| State | What the user sees |
|---|---|
| Loading | with the statement; the section shows 2 skeleton rows |
| No item | the section is **not drawn** (no empty block: it is not a place the clerk visits); the list shows no badge |
| Error reading the items | a muted line in the statement "Não foi possível ver os itens a lançar." with "Tentar de novo"; the statement works |
| Resolved items | not listed here (they leave the worklist). The history of what was decided is in the audit (`finance.shareholder_ledger_pending.resolve`) and, for `post` and `reverse_offset`, in the statement's entries |
| Success | toasts above; focus to the section heading (the opener is gone) |

## Responsive and accessibility

- 360 px: the item is a block: title line and amount on top, the body, "Desde …", the action full width at 44 px. The dialogs are full width with the footer stacked and the confirm on top.
- The section is a `section` with `h2`; the list is a `ul`; each button's name carries the item ("Lançar o crédito da compra de milho de 12/01/2026, R$ 5.000,00"). The count is in the heading ("2 itens"; singular "1 item"). The "fora do saldo" sentence is text, not colour. Dialog focus: the first control (the field, or "Voltar"); after success, the section heading.

## Changes to other files (not edited here)

- `shareholder-position.md`: a block "A lançar (fora das somas)" after "Não cobrado", from the same read.
- The assistant never resolves an item (the route is `closed`; there is no confirmation card for it yet).

## Acceptance criteria covered

AC-20 (a sócio's grain credit is never lost when an event had nobody signed in), AC-8 (nothing in the ledger is written without a member; reversals never touch a closed month), AC-9 (each resolution audited), AC-2 (the balance stays computed from entries only).

## Contract gaps and questions

1. **Shapes.** `GET /shareholder-ledger-pending` should answer, per item: `id`, `partner_id`, `partner_name`, `cause`, `title_id`, `title_description`, `entry_id`, `offset_id`, `offset_month` (`yyyy-MM`, for the closed-month text and the link), `amount`, `open_amount` (of the conta), `created_at`, `version`. And the resolve's answer: the item and the entry created (when any).
2. **Date of the `post` entry.** The body has no date. Which one does the API use: the conta's issue date (as D4.3), today, the item's date? **Recomendação:** today (Brasília) when its month is open, else the first open month; and the dialog should then show it ("Data do lançamento: {dd/MM/yyyy}").
3. **Q-UX-6 (usuário): o nome “A lançar”.** Recomendado “A lançar”. Alternativas: “Pendentes da conta corrente”, “Falta lançar” (this last is already the word of `procurement` for another thing and would be confusing).
