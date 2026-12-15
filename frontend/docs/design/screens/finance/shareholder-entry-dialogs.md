# Lançar na conta do sócio e estornar um lançamento (dialogs)

**Route:** none of its own: dialogs opened from `shareholder-accounts.md` ("Novo lançamento") and `shareholder-statement.md` ("Novo lançamento", "Estornar") · **Layout:** App · **Users:** the office clerk and the owner · **Permission:** owner, or `shareholder_account:post` + `shareholder_account:read` + `transaction:create` (a cash entry creates a bank movement); estornar a `history` entry is owner only · **Company kinds:** `grain_merchant` only · **Status:** proposed

Rules: SA; AC-4, AC-5, AC-6, AC-7, AC-8, AC-11; ADR 0047 D2.1, D2.3, D5, D8.1, D8.2. Contract: `finance_shareholder_entry_register` (`POST /shareholder-accounts/{partner_id}/entries`), `finance_shareholder_entry_reverse` (`POST /shareholder-entries/{id}/reverse`). Patterns: `patterns-dialogs.md` (6.4, 6.5), `inputs-numbers-dates.md` (7.1, 7.5), `patterns-finance.md` (account select), `patterns-not-charged.md` (the estorno dialog). Texts: all proposto unless marked *existente* (note in `shareholder-accounts.md`).

## Purpose

Two jobs: **post** money that goes between a sócio and the company through a bank or cash account (Aporte, Retirada de sócio, Acerto em dinheiro), and **estornar** an entry. Both move the account and the ledger together, in one step, and both show what will change before the person confirms. A typing mistake is never edited: it is estornada and posted again (Q-5).

```mermaid
flowchart TD
    A["Extrato ou lista: Novo lançamento"] --> B["NewEntryDialog: tipo, sócio, conta, valor, data"]
    B -->|"Lançar"| C["POST /shareholder-accounts/{id}/entries"]
    C -->|"201"| D["Toast; saldo e extrato lidos de novo"]
    C -->|"422 period_closed / invalid"| B
    C -->|"409 conflict"| E["Atualizar e tentar de novo"]
    F["Extrato: Estornar"] --> G["ReverseEntryDialog: motivo, data"]
    G -->|"Estornar"| H["POST /shareholder-entries/{id}/reverse"]
    H -->|"201"| I["Toast; original fica Estornado; linha Estorno nova"]
    H -->|"409/422"| G
```

## 1. `NewEntryDialog`

A `Dialog` (it has fields; `sm:max-w-lg`), one step: a single dialog that shows its effect line live and posts on "Lançar". It is not a two-step preview because the API has no preview for this write, and the figure it shows is plain arithmetic of what the person typed over the balance he can see (and the `version` guards a stale one). The answer carries `ledger_balance` after the entry, which the toast and the page then show as the real figure.

```
+--------------------------------------------------------------+
| Novo lançamento                                         [x]  |
| Conta corrente de sócios                                     |
|                                                              |
| Tipo *                                                       |
| (o) Aporte   ( ) Retirada de sócio   ( ) Acerto em dinheiro  |
| O sócio põe dinheiro na companhia. Entra na conta bancária e |
| vira crédito dele.                                           |
|                                                              |
| Sócio *                [ Marco Antônio Martins Ramos     v ] |
| Conta bancária ou caixa * [ Sicredi Principal            v ] |
| Valor *                R$ [ 5.000,00 ]                       |
| Data *                 [ 20/01/2026 ] [cal]      [ Hoje ]    |
| Descrição (opcional)   [                               ]     |
|                                                       0/200  |
|                                                              |
| Depois deste lançamento                                      |
| Saldo: A favor de Marco: R$ 5.000,00   (hoje: Zerado)        |
| Sicredi Principal: entram R$ 5.000,00                        |
|                                                              |
|                       [ Cancelar ] [ Lançar ]                |
+--------------------------------------------------------------+
```

### Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Tipo | `RadioGroup` of three: "Aporte" *(existente)*, "Retirada de sócio" *(existente)*, "Acerto em dinheiro" *(existente)*. Under the choice a helper line by kind (below). For a former sócio only "Acerto em dinheiro" is drawn, with the note "Quem saiu da lista de sócios só recebe Acerto em dinheiro." (AC-11) | yes | "Aporte" (opened from the list or the statement); a former sócio: "Acerto em dinheiro" | "Escolha o tipo." | `kind` (`aporte`, `shareholder_draw`, `cash_settlement`) |
| Sentido (only for "Acerto em dinheiro") | `RadioGroup`: "Recebido do sócio" (the sócio pays the company: entra na conta, crédito) and "Pago ao sócio" (the company pays him: sai da conta, débito) | yes for this kind | none preselected (a settlement in the wrong direction doubles an error) | "Escolha se recebeu ou pagou." | `direction` (`credit` = recebido do sócio; `debit` = pago ao sócio); refused for the other kinds |
| Sócio | `Select` of the current sócios (names); opened from a statement the sócio is fixed (read-only line) and not editable; a former sócio is listed there only when opened from his own statement | yes | the statement's sócio; from the list: the only sócio when exactly one, otherwise none | "Escolha o sócio." | path `partner_id` |
| Conta bancária ou caixa | `AccountSelect` (`patterns-finance.md`): live accounts of the company, with the balance beside the name; needs `account:read` | yes | none (the clerk always chooses where the money moved) | "Escolha a conta." | `account_id` |
| Valor | `MoneyInput` (7.1): R$ with cents, typed from the right, capped as every money input | yes | empty | "Informe um valor." · "Informe um valor maior que zero." · "Informe um valor de até R$ 100.000.000.000,00." | `amount` (cents) |
| Data | `DateInput` (7.5) + the `link` button "Hoje"; max today (Brasília); not before the account's opening date | yes | today | "Informe a data." · "Informe uma data válida." · "A data não pode ser depois de hoje." · the API's message for an account's opening date | `occurred_on` |
| Descrição | single-line `Input`, counter "{n}/200", trimmed; the API refuses control characters | no | empty | "Use no máximo 200 caracteres." | `description` (1..200 or null) |
| (hidden) | the number of entries of this sócio the client read | — | from the statement or list read when the dialog opened (gap 1 of `shareholder-accounts.md`) | — | `version` |

**Helper line by kind** (changes with the choice, `text-muted-foreground`):

| Kind | Helper |
|---|---|
| Aporte | "O sócio colocou dinheiro na companhia. Entra na conta e vira crédito dele." |
| Retirada de sócio | "O sócio tirou dinheiro da companhia. Sai da conta e vira débito dele." |
| Acerto em dinheiro, Recebido do sócio | "O sócio pagou o que devia. Entra na conta e vira crédito dele." |
| Acerto em dinheiro, Pago ao sócio | "A companhia pagou o que devia ao sócio. Sai da conta e vira débito dele." |

### The effect block ("Depois deste lançamento")

A `role="status"` region (polite, updated after a 300 ms pause in typing), drawn once Tipo, Sentido (when needed) and Valor are filled:

- "Saldo: {direção em palavras}: R$ {x}" and, in parentheses, the current balance ("hoje: Zerado"), by integer arithmetic on the sócio's current balance (the one in the screen). It is marked "estimativa" only in the hidden text; the real figure comes in the answer.
- "{Conta}: entram R$ {x}" (Aporte, Recebido) or "saem R$ {x}" (Retirada, Pago).
- When the value passes the balance and flips who owes whom (Acerto em dinheiro above the balance, AC-6): an `Alert` info, no block: "Este valor passa do saldo: a conta passa a ficar a favor de {quem}." (never a limit, never a warning in red: Q-4).
- A Retirada de sócio makes no refusal for lack of balance in the bank account of the sócio; the account's own rules apply (ADR 0045, the API's message).

### Actions and effects

| Action | What it does | Call |
|---|---|---|
| Lançar (Enter in the last field) | one commit: the account's movement (`In` or `Out`) and the ledger entry | `POST /shareholder-accounts/{partner_id}/entries` `{ kind, direction?, account_id, amount, occurred_on, description, version }` |
| Cancelar, Esc, X | closes; asks nothing (what was typed can be typed again) | none |

- Pending: "Lançando…", `Spinner`, fields and both buttons disabled, Esc and X blocked.
- **201:** the dialog closes; toast by kind: "Aporte lançado." · "Retirada de sócio lançada." · "Acerto em dinheiro lançado." (singular, no figures, no names: they are personal); the statement, the list, the Position and the transactions list are read again; focus goes to the new row (or the page heading); polite status "Saldo agora: {direção}: R$ {x}" from the answer's `ledger_balance`.
- The money in the bank account shows in `/financeiro/lancamentos` with a fixed description without any name: "Aporte de sócio", "Retirada de sócio", "Acerto em dinheiro com sócio" (ADR 0047 D8.1; the sócio is reached only through the entry). The row there is not editable or removable: its menu says "Este lançamento é da conta corrente de um sócio: estorne pela conta corrente." *(existente, AC-7)* with the link "Ver na conta corrente" (changes for `transactions.md`, see the end).

### Errors (the dialog stays open and keeps what was typed)

| Answer | Where | Text |
|---|---|---|
| 422 `invalid` on `amount`, `occurred_on`, `description`, `direction`, `account_id` | under the field | the API's message |
| 422 `period_closed` (`scope shareholder_ledger`, or the account's closed month) | under "Data", with the link "Ver o fechamento de {mm/aaaa}" | "O mês {mm/aaaa} está fechado. Lance com uma data de um mês aberto." (API) |
| 422 `not_a_shareholder` | `Alert` destructive; the sócios are read again | "Só um sócio cadastrado nas configurações tem conta corrente." *(existente, AC-1/AC-11)* |
| 404 (account or sócio gone) | `Alert`; the lists are read again | "Esta conta ou este sócio não existe mais." |
| 409 `conflict` | `Alert` destructive with "Atualizar" (reads the balance and the version again, keeps the fields) | "A conta corrente mudou. Atualize e tente de novo." |
| 403 | `Alert`; permissions refreshed; the button disappears | "Você não tem permissão para esta ação." |
| Network | `Alert` | "Sem conexão com o servidor. Confira a internet e tente de novo." |

A double click on "Lançar" is harmless: the `version` makes the second post answer 409; the button is disabled while pending.

## 2. `ReverseEntryDialog`

A `Dialog` (it has fields), `sm:max-w-md`. Opened by "Estornar" in a statement row or in the detail `Sheet` (`shareholder-statement.md`). The dialog names the entry and says what changes by kind, so the clerk never estorna by accident.

```
+--------------------------------------------------------------+
| Estornar o lançamento?                                  [x]  |
| Retirada de sócio · 10/01/2026 · R$ 2.000,00 · Caixa         |
|                                                              |
| O lançamento fica no extrato como Estornado e entra uma      |
| linha de Estorno. O saldo passa de "A favor da empresa:      |
| R$ 2.000,00" para "Zerado". O Caixa recebe R$ 2.000,00.      |
|                                                              |
| Motivo do estorno *                                          |
| [                                                          ] |
| Obrigatório, pelo menos 10 caracteres.              0/200    |
|                                                              |
| Data do estorno *   [ 20/01/2026 ] [cal]          [ Hoje ]   |
|                                                              |
|                  [ Cancelar ] [ Estornar ]                   |
+--------------------------------------------------------------+
```

### Effect text by kind (the second paragraph; figures from the entry, balance by arithmetic)

| Kind of the entry | What the dialog says (proposto) |
|---|---|
| Aporte, Retirada de sócio, Acerto em dinheiro | "O lançamento fica no extrato como Estornado e entra uma linha de Estorno. O saldo passa de {antes} para {depois}. {A conta} {recebe/perde} R$ {x}, no dia do estorno." The account gets **its own opposite movement**; the original movement is never removed (a closed month's balance never moves) |
| Baixa contra a conta corrente | "A conta {descrição} volta a ter R$ {x} em aberto na parcela {n}. O saldo passa de {antes} para {depois}. Nenhuma conta do banco é mexida." |
| Lançamento do histórico (owner only) | "Este lançamento veio do histórico. Ao estornar, {a baixa que ele fechou volta a ficar em aberto / nada mais muda}. O saldo passa de {antes} para {depois}." (the exact variant by `history_source`) |
| Venda de grão do sócio, only when an "A lançar" item of cause `grain_sale_undo` names it | "A compra foi desfeita e este crédito continua na conta. Ao estornar, o crédito sai do saldo e a baixa da conta a pagar é desfeita. O saldo passa de {antes} para {depois}." and the item is resolved in the same step |

### Fields

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Motivo do estorno | `Textarea` 3 rows, one paragraph (pasted line breaks become a space), counter "{n}/200", trimmed; helper "Obrigatório, pelo menos 10 caracteres." | yes, 10 to 200 | empty | "Escreva o motivo do estorno (pelo menos 10 caracteres)." *(existente: #140's)* · "Use no máximo 200 caracteres." | `reason` |
| Data do estorno | `DateInput` + "Hoje"; max today | yes | today | "Informe a data." · "A data não pode ser depois de hoje." | `occurred_on` |
| (hidden) | entries of this sócio the client read | — | from the page | — | `version` |

- The reason is free text that may name a person: never in a toast, an `aria-live` message, the URL or a browser draft.
- Initial focus: "Motivo do estorno". Enter inside the field inserts nothing and does not submit.
- Confirm "Estornar" (`destructive`; pending "Estornando…"; fields, buttons, Esc and X blocked): `POST /shareholder-entries/{id}/reverse` `{ reason, occurred_on, version }`. **201:** closes; toast "Lançamento estornado."; the row shows "Estornado" and the new "Estorno" line appears; focus to the original row's menu button (or the heading if the page changed).

### Errors

| Answer | Where | Text |
|---|---|---|
| 422 `invalid` (reason, date) | under the field | the API's message |
| 422 `period_closed` (the reversal's own month, or the original offset's month for a baixa/histórico) | under "Data" for the reversal's month; an `Alert` when it is the original's month | "O mês {mm/aaaa} está fechado. Lance com uma data de um mês aberto." (API); for the original's month: "A baixa original é de {mm/aaaa}, que está fechado. Reabra o mês antes de estornar." and the link "Ver o fechamento de {mm/aaaa}" (`account:read`) |
| 409 `shareholder_entry_already_reversed` | `Alert`; the page is read again | "Este lançamento já foi estornado." *(existente)* |
| 422 `shareholder_entry_is_reversal` | `Alert` | "Um estorno não pode ser estornado." |
| 422 `shareholder_entry_reverse_at_origin` (stale screen) | `Alert` | the API's "Estorne pela operação de origem: {…}." |
| 409 `conflict` | `Alert` + "Atualizar" | "A conta corrente mudou. Atualize e tente de novo." |
| 403 (`history` by a non-owner, or lost permission) | `Alert`; permissions refreshed | "Só o dono da companhia pode estornar um lançamento do histórico." / "Você não tem permissão para esta ação." |
| 404 | closes; toast "Este lançamento não existe mais."; read again | — |
| Network | `Alert` | "Sem conexão com o servidor. Confira a internet e tente de novo." |

## Responsive

360 px: both dialogs are full width with 16 px margins; footers stacked with "Lançar"/"Estornar" on top; `RadioGroup` options stack one per line with the helper under the chosen one; the "Hoje" link goes under the date at 44 px; the effect block is the last content before the footer and does not scroll away (the dialog body scrolls, the footer stays). The sócio and account selects open as full-height `Sheet` pickers on phones (as the other finance pickers do).

## Accessibility

- `role="dialog"` named by the title and described by the description line; first focus: "Tipo" (new) or "Motivo do estorno" (reverse). The radio groups are real `RadioGroup`s with legends; the helper line is tied by `aria-describedby`.
- The effect block is `role="status"`, announced after the person pauses, never at each digit. Errors are `role="alert"`; field errors tied by `aria-describedby` and `aria-invalid`; the counters are not live.
- The direction of money is always in words ("entram", "saem", "crédito", "débito", "a favor de"); colour is never the signal. "Estornar" is `destructive` and always carries its word.
- 44 px targets on phones; Esc closes (blocked while pending).

## Changes to other files (not edited here)

- `transactions.md`: a lançamento of origin `shareholder_ledger` shows the origin line "Conta corrente de sócio" with the link "Ver na conta corrente" (`shareholder_entry_id`, only with `shareholder_account:read`); its menu has no "Editar" or "Remover", only the disabled item with the text *(existente, AC-7)* "Este lançamento é da conta corrente de um sócio: estorne pela conta corrente." The category "Conta corrente de sócio" is left out of the expense report and of every expense/income figure.
- `settlement-edit-dialog.md` / the baixa's page: a baixa that is the source key of a `history` entry answers "Esta baixa está na conta corrente de um sócio: estorne pela conta corrente." (422 `settlement_in_shareholder_account`).

## Acceptance criteria covered

AC-4 (Aporte: account `In` and credit in one step; the clerk sees both), AC-5 (Retirada de sócio from the Caixa; the name always in full), AC-6 (Acerto em dinheiro in both directions; above the balance it flips; no limit), AC-7 (the account's lançamento is created and estornado only here), AC-8 (reversal with a reason, own date, original "Estornado", never edited), AC-11 (a former sócio: only Acerto em dinheiro and estornos), AC-9 (writes audited by the API).

## Questions for the user (pt-BR wording and business)

1. **Q-UX-1: Rótulos do sentido do "Acerto em dinheiro".** Recomendado: "Recebido do sócio" / "Pago ao sócio". Alternativas: "O sócio pagou a empresa" / "A empresa pagou o sócio".
2. **Q-UX-2: A data do estorno pode ser escolhida (padrão hoje)?** A API aceita `occurred_on`. Recomendado: sim, padrão hoje, nunca depois de hoje (o contador pode precisar da data certa). Alternativa: sempre hoje, sem campo.
