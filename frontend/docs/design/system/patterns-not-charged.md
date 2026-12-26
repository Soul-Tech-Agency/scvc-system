# Pattern: "Não cobrar" (section 6.29, #140)

The one way to give up a charge or a debt, in every module (finance titles now; the grain debts of `inventory` follow it). The owner decides, item by item, with a reason, after a preview with the amount; nothing is deleted and the owner can undo it with a reason. Screens: `screens/finance/not-charged-dialog.md` (one company, N1), `screens/finance/not-charged-pair.md` (both companies, N2). Feature: `docs/product/features/waive-charges.md` (rev 3), contract: ADR 0042 amendment (#140).

Texts marked **(proposed)** wait for the user's approval (the list is in the report of the task and in each screen spec). Every other text is the spec's or an existing one.

## 1. The words

| Meaning | Word on screen | Never |
|---|---|---|
| The action on a receivable | **Não cobrar** | perdoar, anular, cancelar, baixar, dar baixa |
| The state of a receivable | **Não cobrado** (badge, filter, section, line) | Perdoado, Cancelado, Quitado |
| The action on a payable (W-2 (a), decided) | **Dívida perdoada pelo credor** (proposed) | Não cobrar (the company is the debtor, it does not "not charge") |
| The state of a payable | **Perdoado pelo credor** | |
| Undo | **Estornar** (the Não cobrado), as for a baixa | Desfazer, excluir |
| Between companies (N2) | **Não cobrar** too; the lines say "entre companhias" | |

"Não cobrado" is **not** a baixa: no money moved, no account is touched, no comprovante. It is never in the "Baixas" table, never inside "Pago" or "Recebido", and never has a bank account in it. "Pago" and "Recebido" are **not reduced** by the Não cobrado: `settled_amount` is money only (ADR 0042 amendment), so the screen shows it as the API sends it, with no subtraction. Wherever the money columns show a split (the parcelas of a conta), "Pago"/"Recebido" read `settled_money` and the Não cobrado has its own column; the sum "Valor = Pago + Não cobrado + Em aberto" is the API's, not the screen's. It does not mix with the #84 "Isenção da taxa de retirada" (a different thing with a different word).

## 2. Who sees the action

- The **owner of the company** only (D-2). Everybody else: the item is **not drawn** (no disabled state, no hint; the permission matrix has no such permission). A hand-made request gets 403 and the screen shows the API's message and refreshes the permissions (section 8 of `permissions-errors.md`).
- Not offered either (never drawn) on: a conta of origin `employee_payment` or `monthly_withholding`; a conta whose operation was undone (`origin_status` `reverted`) and a conta already with nothing open (`open_amount` 0).
- A conta a pagar: drawn, as "Dívida perdoada pelo credor" (W-2 (a), decided).
- One item at a time: no checkbox column, no "selecionar tudo", no bulk menu, in any list (AC-3).

## 2a. The assistant

The assistant may read the Não cobrado data and **prepare the preview** for the owner, but never applies or reverses it: only the owner confirms, on this screen (user, 2026-12-14 night 4). A preview prepared by the assistant opens the dialog at step 2 with its figures; "Confirmar" is the owner's own click, and `preview_stale` still applies.

## 3. The dialog: two steps, "Preencher" then "Conferir"

A `Dialog` (it has fields; never an `AlertDialog`), `sm:max-w-md` (`sm:max-w-2xl` between companies). It uses the "two steps in one dialog" rule of 6.4: the second step needs the server's preview of the first. The preview is the API's (`.../preview`), never computed by the screen, because it carries the `preview_token` that makes "Confirmar" write exactly what was shown.

| Step | Title (proposed) | Footer | Call |
|---|---|---|---|
| 1 | "Não cobrar esta conta" | `Cancelar` · **`Conferir`** (`default`) | `POST .../preview` on "Conferir" |
| 2 | "Confira antes de confirmar" | `Voltar` · **`Confirmar`** (`destructive`) | `POST ...` (register) with the `preview_token` |

- The description line is the conta: "{descrição} · {parceiro} · em aberto {R$}", with the open amount of when the dialog opened, also after a lost answer reads the conta again.
- Step 2 is announced by a visually hidden `aria-live="polite"` text, "Passo 2 de 2"; focus goes to `Voltar` (the safe first control); `Enter` there goes back. "Confirmar" is never the focus on arrival.
- **Fields of step 1** (order and rules are the same everywhere):

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Valor que não será cobrado (payable: "Valor perdoado") | `MoneyInput` (7.1) | yes | the open amount; the link `Tudo` puts it back | "Informe o valor." · "Informe um valor maior que zero." · "O valor passa do que está em aberto." | `amount` (cents) |
| Data | `DateInput` (7.5), today or earlier; the `link` button `Hoje` fills today | yes | **empty** (never a due date, never today without a tap) | "Informe a data." · "Informe uma data válida." · "A data não pode ser depois de hoje." | `settled_on` |
| Motivo | `Textarea`, 3 rows, counter "{n}/200", trimmed | yes, 10 to 200 characters | empty | "Escreva o motivo para Não cobrar (pelo menos 10 caracteres)." · "Use no máximo 200 caracteres." | `reason` |

  - The maximum is 200 (decided), kept as one constant, `REASON_MAX`, that the counter and the message read.
  - The reason is **one paragraph**: the API refuses control characters, so `Enter` inserts nothing (it does not submit either) and pasted line breaks become a space. Helper under the field: "Obrigatório. Escreva com as suas palavras, pelo menos 10 caracteres. Fica registrado com o seu nome." While it has 1 to 9 characters after blur the helper turns into "Faltam {x} caracteres." ("Falta 1 caractere." when {x} is 1; `aria-live` off; the error shows on "Conferir").
  - The reason is free text that may name a person: never in a toast, an `aria-live` message, the URL, or the browser draft (it is shown on the title and in the audit to whoever sees the title).
  - **Commission question (Z-5), slice N1d (not in N1c: until then it is not drawn and a conta with a live commission is refused).** Only when the title has a commission (`has_commission` on the title or the preview; provisional name, see `not-charged-dialog.md` section 9): under "Motivo", a `RadioGroup` with the legend **"Estornar a comissão também?"** (proposed), options "Não" (**preselected**) and "Sim". Helper: "Escolha agora. Com Sim, a comissão do corretor sobre este valor é estornada." (proposed). The field is `reverse_commission` (boolean; provisional name until the ADR amendment is final). Never preselected "Sim"; never hidden when the title has a commission. Without a commission the question is not drawn.
  - Inline validation on blur; on "Conferir" the first invalid field takes focus. The installment is not chosen: the API closes the open ones oldest due date first and says so in step 2.
- **Step 2 content** (the `NotChargedPreview`, a `dl`): the item; "Valor da conta"; "Em aberto agora"; **"Não cobrado"** in the display figure (`text-2xl`, tabular, with `R$`), the one number the eye must find; "Fica em aberto"; "Parcelas que fecham" (one line each: "Parcela {n} · vence {data} · fecha {R$}"); "Data"; "Motivo" as typed. With "Sim", a block **"Comissão do corretor"** (proposed) follows "Parcelas que fecham": "Comissão estornada: {R$} · {corretor}" and, only when the API says the commission was already paid, an `Alert` `warning`: "A comissão de {R$} já foi paga a {corretor}. O sistema propõe um débito de {R$} ao corretor, a descontar das próximas comissões." (proposed). Figures come from the preview (`commission_reversal`, `broker_debit_proposal`; provisional names); the screen computes nothing. With "Não": the line "A comissão não muda." (proposed). A fixed line: "Nenhuma conta do banco é mexida." No amount is refused for its size and no second confirmation exists (D-13).
- Pending: the confirm shows `Spinner` and "Confirmando…"; every field and both buttons disabled; Esc and `X` blocked.
- Success: the dialog closes; toast "Não cobrado registrado." (a payable: "Dívida perdoada pelo credor registrada."; proposed; no figures with a person, no reason); the page reads the conta again; focus goes to the heading of the "Não cobrado" section (the button that opened the dialog may be gone).
- Esc, `X` and `Cancelar` close with no question in step 1 (what was typed can be typed again); in step 2 the same.

### Errors (the dialog stays open and keeps what was typed)

| Answer | Where | Text |
|---|---|---|
| 422 `invalid` on `amount`, `settled_on`, `reason` | under the field, step 1 (a preview error in step 2 sends the person back to step 1 with the message) | the API's message |
| 422 `settlement_exceeds_installment` | under "Valor" | "O valor passa do que está em aberto." |
| 422 `period_closed` | under "Data" | the API's message |
| 422 `not_charged_origin_excluded`, `not_charged_receivable_only`, `title_reversed` | `Alert` destructive at the top | the API's message (the screen never offers these cases: it is a stale screen); "Fechar" |
| 422 `offset_title_intercompany` | `Alert` destructive | "Contas de acerto entre companhias só deixam de ser cobradas pelas duas companhias juntas." (proposed) |
| 409 `conflict` | `Alert` destructive | "Esta conta mudou desde que você abriu. Atualize e tente de novo." with `Atualizar` (closes the dialog and reads the conta) |
| 409 `preview_stale` (step 2) | `Alert` warning | "A conta mudou depois da prévia. Confira de novo antes de confirmar." with `Conferir de novo` (asks the preview again and shows the new figures in step 2; nothing was written) |
| 404 | the dialog closes | toast "Esta conta não existe mais." and the list or page is read again |
| 403 | `Alert` destructive | "Só o dono da companhia pode Não cobrar." (user, 2026-12-15, capital N); a payable: "Só o dono da companhia pode registrar dívida perdoada pelo credor." (proposed) or the API's message; permissions refreshed; the item disappears |
| Network failure of the preview | `Alert` destructive | "Sem conexão com o servidor. Confira a internet e tente de novo." |
| No answer to the register (network, 408, 5xx) | `Alert` destructive, step 2 stays | "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado." `Confirmar` sends the same register again; if it was saved, the dialog closes with the toast "Este registro já tinha sido salvo. Nada foi duplicado." When the person goes back and "Conferir" answers that the conta changed, the dialog sends the unanswered register again first, so a change of their own is never shown as someone else's; `Conferir` stays off meanwhile, and if that answer is lost too, step 1 shows the same message with `Enviar de novo`, focused |
| 422 `idempotency_key_reused`, `idempotency_record_removed` (the dialog was closed after an unanswered register) | `Alert` destructive | the API's message with `Registrar outro`, which sends what is on the screen as a new register (in step 1, it checks the fields again) |

## 4. The line "Não cobrado" (`NotChargedLine`)

One component, used on the conta's page, in the history, and by the statements of N6 (position between companies, sócio's position, "Dívidas de grão"). One line per waiver, the live ones and the reversed ones (both stay).

Live:

```
Não cobrado: R$ 1.405,00 · Combinado com o dono: não será cobrado. · Ana Souza, 14/12/2026   [ Estornar ]
```

Reversed (the line keeps its text, gains the badge and a second line; never struck through):

```
Não cobrado: R$ 1.405,00 · Combinado com o dono: não será cobrado. · Ana Souza, 14/12/2026   [Estornado]
Estornado por Carlos Lima em 15/12/2026: Foi lançado na conta errada.
```

- Text pattern: "Não cobrado: {valor} · {motivo} · {quem}, {data}" and, when reversed, "Estornado por {quem} em {data}: {motivo do estorno}" as a **second line**, never joined to the first with "—" (approved; the PO spec's AC-6 still has the "—" and is to be updated). A payable reads "Perdoado pelo credor: …". Between companies the prefix is "Não cobrado entre companhias: …" and a muted second line gives the other side by name only, never its figures: "Feito junto com a {outra companhia}." (proposed).
- **A name that is not there** (`created_by_name` or `reversed.by_name` is `null`: the member is no longer found; approved by the user, 2026-12-16, T-1 (não cobrar)). The existing pattern (P-100, "{nome} (não é mais membro)") puts the mark after a name; here there is no name, so the **mark takes the name's place**: "… · (não é mais membro), 14/12/2026" and "Estornado por (não é mais membro) em 15/12/2026: {motivo}". It is plain text (no color, no icon, no badge), read aloud as written, the same words on the page, the history and the statements; never blank, never "—" alone, never "Usuário removido". The frontend has one function for it, used by every `NotChargedLine`. It does not touch the audit's own actor display (`patterns-history.md`).
- **The reason of the estorno can be `null`**: the second line is then "Estornado por {quem} em {data}." with no colon.
- Amounts: `Money` right-aligned in the table form, tabular. In a grain debt the amount is `Quantity` in sc.
- `Estornado` is a `secondary` badge with `Undo2`; the live line has no badge (the section heading says what it is).
- The reason is shown to **everyone who can see the title**, on the screens and in the audit (user, 2026-12-14 night 4): there is no "Motivo protegido" variant and no hidden reason.
- Phone: each line is a block: amount and badge on the first row, reason under it, "{quem}, {data}" under that, "Estornar" full width, 44 px.

## 5. The badge and the status (W-8 (a), decided)

The user chose an own status. Variants, icons and colors: `patterns-badges.md` (finance block). Rules:

| The conta | Shows |
|---|---|
| Open amount 0 and only Não cobrado settled it | status **Não cobrado** (`secondary`, `CircleSlash`) in place of Paga/Recebida (a payable: **Perdoado pelo credor**) |
| Money and Não cobrado together closed it | Paga/Recebida plus the selo **Não cobrado: R$ x** |
| Part not charged, part still open | Em aberto or Parcial plus the selo |
| Reversed (no live one) | no selo; the usual status |

**Per parcela** (`installments[]` has only `open`, `partial`, `settled`): a parcela `settled` with `settled_money` 0 and `not_charged` above 0 shows the status "Não cobrado" (payable: "Perdoado pelo credor"); with money too, "Paga"/"Recebida" and the figure sits in the "Não cobrado" column (proposed; screen: `not-charged-dialog.md` section 3).

**In the lists**, `status` `not_charged` is never inside "Pagas"/"Recebidas" (`settled`): see `titles.md` and `not-charged-dialog.md` section 4.

The **selo** is a `secondary` `Badge` with `CircleSlash`, text "Não cobrado: {R$}" (a payable: "Perdoado pelo credor: {R$}"), always the live sum (`not_charged_amount`). The reason is never in the selo. The status word is always text with an icon; color is never the only signal.

## 6. The estorno of a Não cobrado

A `Dialog` (it has a field), `sm:max-w-md`. Opened by "Estornar" in the line (owner only; the button name carries the date and the amount: "Estornar o Não cobrado de 14/12/2026, R$ 1.405,00").

```
+--------------------------------------------------------------+
| Estornar o Não cobrado?                                 [x]  |
| Manutenção L200 · Não cobrado em 14/12/2026 · R$ 1.405,00    |
|                                                              |
| A conta volta a ficar em aberto em R$ 1.405,00. O Não       |
| cobrado continua no histórico, com o estorno.                |
|                                                              |
| Motivo do estorno                                            |
| [                                                          ] |
| Obrigatório, pelo menos 10 caracteres.              0/200    |
|                                                              |
| A comissão estornada junto com o Não cobrado continua        |
| estornada.         (only when it reversed a commission)      |
|                                                              |
|                  [ Cancelar ] [ Estornar ]                   |
+--------------------------------------------------------------+
```

When the Não cobrado being reversed also reversed a commission ("Sim" to "Estornar a comissão também?"; the line carries it, provisional field `commission_reversed`), the dialog shows, before the buttons and tied to the description, the note **"A comissão estornada junto com o Não cobrado continua estornada."** (approved). The estorno never gives the commission back and never asks anything about it. A broker debit that was created stays as it is; the estorno does not touch it either.

| Label | Type | Required | Validation message | API field |
|---|---|---|---|---|
| Motivo do estorno | the same `Textarea` rules as "Motivo" (10 to 200, one paragraph) | yes | "Escreva o motivo do estorno (pelo menos 10 caracteres)." · "Use no máximo 200 caracteres." | `reason` |

- Confirm "Estornar" (`destructive`; pending "Estornando…"); initial focus in the field. Call: `POST /offsets/{offset_id}/reverse` `{ reason, version }` (between companies: section 4 of `not-charged-pair.md`). Success: toast "Não cobrado estornado. A conta voltou a ficar em aberto."; the page reads again; focus to the section heading.
- Errors: 404 (already reversed): closes, toast "Este Não cobrado já foi estornado."; 409 `conflict`: "Esta conta mudou desde que você abriu. Atualize e tente de novo." with `Atualizar`; 403: "Só o dono da companhia pode estornar o Não cobrado." (proposed); 422 `offset_is_intercompany` (stale screen): `Alert` "Este Não cobrado vale para as duas companhias. Estorne pelo acerto entre companhias." (proposed).

### Texts of the estorno, receivable and payable (proposed, 2026-12-15)

| Part | Receivable | Payable ("Dívida perdoada pelo credor") |
|---|---|---|
| Dialog title | "Estornar o Não cobrado?" | "Estornar a dívida perdoada?" |
| Description line | "{descrição} · Não cobrado em {data} · {R$}" | "{descrição} · Perdoada em {data} · {R$}" |
| Body | "A conta volta a ficar em aberto em {R$}. O Não cobrado continua no histórico, com o estorno." | "A conta volta a ficar em aberto em {R$}. A dívida perdoada continua no histórico, com o estorno." |
| Field label | "Motivo do estorno" | "Motivo do estorno" |
| Field error | "Escreva o motivo do estorno (pelo menos 10 caracteres)." | same |
| Button (pending) | "Estornar" ("Estornando…") | "Estornar" ("Estornando…") |
| Success toast | "Não cobrado estornado. A conta voltou a ficar em aberto." | "Dívida perdoada estornada. A conta voltou a ficar em aberto." |
| Line button name | "Estornar o Não cobrado de {data}, {R$}" | "Estornar a dívida perdoada de {data}, {R$}" |
| 404 toast | "Este Não cobrado já foi estornado." | "Esta dívida perdoada já foi estornada." |
| 403 | "Só o dono da companhia pode estornar o Não cobrado." | "Só o dono da companhia pode estornar a dívida perdoada." |

Menu item names (accessible name, owner only): conta's page "Não cobrar" / "Dívida perdoada pelo credor" (the page is the context); list row "Não cobrar a conta {descrição}" / "Dívida perdoada pelo credor na conta {descrição}". The icon is decorative (`aria-hidden`).

## 7. Accessibility, shared

- `role="dialog"` named by the title, described by the description line; step 2's `dl` is inside the described region so the figures are read when it appears; error `Alert`s are `role="alert"`.
- Fields have visible labels, helper and error tied by `aria-describedby`; the counter is not live.
- Targets 44 px on phones; footers stacked with the confirm on top (6.4).
- The destructive color of "Confirmar" and "Estornar" always comes with the word; the display figure always has "R$" and the word "Não cobrado" beside it.

## 7a. In the reports: money apart from Não cobrado

A report that has "Pago" or "Recebido" never adds a Não cobrado to them, and a Não cobrado never enters a total. When a report shows it, it is a **separate block**, named with the state's word ("Perdoado pelo credor" for the payables of the expense report), with the help line that says what it is and that it is outside the totals, with the same comparison columns as the figure it sits beside, neutral in color, and absent when there is nothing to show. The expense report's block is `screens/finance/expense-report.md`, section "Perdoado pelo credor".

## 8. Reuse by other modules

The grain-debt dialog of #127 (`screens/inventory/grain-debt-actions.md`, on another branch) is the same flow with a quantity: it should adopt the same reason rule (10 to 200, "Escreva o motivo para Não cobrar (pelo menos 10 caracteres)."), the two steps (its "warning" `Alert` already is the preview), and the `NotChargedLine`. It keeps no date (its transfer is dated today). Aligning it belongs to whoever owns that file.
