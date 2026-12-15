# Encontro de contas: o diálogo (#126, E0-UX)

**Route:** none of its own. A dialog opened from the conta's page (`title.md`, `/financeiro/contas-a-pagar/{id}` and `/financeiro/contas-a-receber/{id}`) · **Layout:** App · **Users:** the office clerk and the owner (`settlement:create` or owner); the scale operator and the farm manager never see it · **Company kinds:** farm and grain merchant (the same flow) · **Status:** proposed; texts marked (proposed) wait for the user

Feature: `docs/product/features/offset-settlement.md` (AC-1 to AC-10, AC-15, AC-22, AC-22a, AC-22c, AC-24, AC-25). Contract: ADR 0048 and its `.openapi.yaml` (`finance_offset_encontro_candidates`, `finance_offset_register`, documents of ADR 0016). Same family as `not-charged-dialog.md` (#140): the same shape (fields, then a look before writing), the same reason rules and the same naming of states. Related: `encontro-reverse-dialog.md`, `encontro-title-marks.md`, `encontros.md`, `settlement-dialog.md` (it also saves first and sends the file after).

## Purpose

The clerk has a partner who owes the company and is owed by it, and the two agreed to settle one against the other. The dialog lets the clerk pick the partner's other conta, say how much, on which date, and why, look at the result, and record it. No bank account or caixa moves. Afterwards both contas show it, and only an owner can undo it.

One job, one primary action: **Registrar encontro**.

```mermaid
flowchart TD
    A["Mais ações: Encontro de contas"] --> B["GET /titles/{id}/encontro-candidates"]
    B -->|"422 (sócio, parceiro removido, conta excluída)"| X["Alert com o texto da API; Fechar"]
    B -->|"lista vazia"| E["Estado vazio: Fechar"]
    B -->|"200"| C["Etapa 1: escolher a conta, valor, data, motivo, acordo"]
    C -->|"Conferir (valida na tela)"| D["Etapa 2: Confira antes de registrar"]
    D -->|"Voltar"| C
    D -->|"Registrar encontro"| F["POST /offsets (purpose encontro)"]
    F -->|"403, 409, 422"| G["Alert; fica na etapa 2 ou volta à 1"]
    F -->|"201 sem acordo"| H["Fecha; toast; a conta é lida de novo"]
    F -->|"201 com acordo"| I["POST /documents (contrato, as duas baixas)"]
    I -->|"ok"| H
    I -->|"falha"| J["Etapa 2: Encontro registrado; o acordo não foi enviado"]
    J -->|"Tentar de novo"| I
    J -->|"Concluir"| H
```

The dialog has two steps (6.4): fill, then look. The agreement file is chosen in step 1 as a field and sent right after the save, in the same dialog, as the Dar baixa dialog does with the comprovante (`document-attachments.md`, `POST /settlements` then `POST /documents`). The record never depends on the upload.

## 1. Where the action is

| Screen | Where | Visible when |
|---|---|---|
| Conta's page (`title.md`) | menu "Mais ações", item **Encontro de contas** (icon `ArrowLeftRight`), above "Não cobrar" and before the `Separator` that precedes "Remover". It is not a button next to "Dar baixa": "Dar baixa" stays the one primary action of the page | owner or `settlement:create`; and the title read says `can_encontro` is true (the API leaves out an employee payment, the month's withheld tax, an inter-company conta, a sócio's conta, a purged partner's conta, a conta with nothing open, a payable "Sem favorecido") |
| Lists (`titles.md`) | row menu "Ações da conta {descrição}", the same item, named "Encontro de contas da conta {descrição}"; it reads `GET /titles/{id}` first when the row has no `version` | same |

When `can_encontro` is false the item is **not drawn** and nothing is said (the clerk never asked for it; `permissions-errors.md` section 8). A sócio's conta is the only case where the reason matters to the person: it is explained in the dialog only when the API refuses on a stale screen (section 7).

Open variant, **Q-19 (encontro)**: whether a manual conta in a payroll category may enter an encontro.

| Variant | Screen effect |
|---|---|
| (a) refused (recommended) | `can_encontro` is false for such a conta and the candidates leave it out; the screen is the same as above. A stale screen gets the API's "Esta conta não pode entrar em um encontro de contas." in the Alert of section 7 |
| (b) allowed | nothing changes on the screen; the item is drawn for those contas too |

The screen follows `can_encontro` and the candidates and never decides this itself, so the answer changes no design.

## 2. Step 1: "Encontro de contas com {parceiro}"

`Dialog`, `sm:max-w-lg` (the candidates need the width), scrolling inside when taller than the screen. Description (`DialogDescription`): "Esta conta: {descrição} · parcela {n} · em aberto {R$}".

```
+----------------------------------------------------------------------+
| Encontro de contas com João Pereira                             [x]  |
| Esta conta: Compra de milho em 23/09/2026 · parcela 1 · em aberto    |
| R$ 49.185,00                                                         |
|                                                                      |
| Parcela desta conta           (only with 2 or more open parcelas)    |
| [ 1 · vence 23/10/2026 · em aberto R$ 49.185,00             v ]      |
|                                                                      |
| Compensar com qual conta a receber?                                  |
| ( ) Adiantamento para a colheita                                     |
|     Parcela 1 · emitida em 02/08/2026 · vence 30/10/2026             |
|     Em aberto R$ 60.000,00                                           |
| ( ) Adubo de setembro                                                |
|     Parcela 2 · emitida em 15/09/2026 · vence 15/11/2026             |
|     Em aberto R$ 8.000,00                                            |
|                                                                      |
| Valor                                                                |
| [ R$ 49.185,00 ]                                         [ Tudo ]    |
| Até R$ 49.185,00, o menor valor em aberto das duas contas.           |
|                                                                      |
| Data do acordo                                                       |
| [ __/__/____ ] [cal]                                     [ Hoje ]    |
| A partir de 23/09/2026, a emissão da conta mais nova.                |
|                                                                      |
| Motivo                                                               |
| [                                                                  ] |
| [                                                                  ] |
| Obrigatório. Diga o que foi combinado. Se o acordo foi antes da      |
| data acima, escreva aqui quando foi. Não escreva dados pessoais.     |
|                                                                0/200 |
|                                                                      |
| Acordo (opcional)                                                    |
| [ Escolher arquivo ]  PDF ou foto do acordo, até 20 MB (foto: 10 MB) |
|                                                                      |
|                              [ Cancelar ] [ Conferir ]               |
+----------------------------------------------------------------------+
```

### Components

`Dialog`, `DialogDescription`, `Select` (parcela of this conta), `RadioGroup` with one `RadioGroupItem` per candidate (each a bordered row, `Label` wrapping it), `MoneyInput` (7.1), `DateInput` (7.5), `Textarea`, `FileInput` (6.17, documents variant, single), `Button`, `Alert`, `Skeleton`, `Empty`, `Spinner`.

### Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Parcela desta conta | `Select` of this conta's open parcelas ("{n} · vence {data} · em aberto {R$}"); drawn only with 2 or more open parcelas (one installment per side, Q-3) | yes | the open parcela with the oldest due date | "Escolha a parcela." | `payable.installment_number` or `receivable.installment_number`, by the conta's kind |
| Compensar com qual conta a receber? (this conta a receber: "…conta a pagar?") | `RadioGroup`, one row per candidate (title and parcela), sorted by due date | yes | the only candidate when there is exactly one (the person still sees step 2); nothing selected otherwise | "Escolha a conta." | the other side: `title_id`, `installment_number`, `version` |
| Valor | `MoneyInput` (7.1), R$ | yes | the smaller of the two open amounts, once a candidate is chosen; the link `Tudo` puts it back | "Informe o valor." · "Informe um valor maior que zero." · "O valor passa do que está em aberto em uma das contas." (proposed; the API's "O valor passa do que falta pagar desta parcela." comes back with `field` naming the side and is shown as it is) | `amount` (cents) |
| Data do acordo | `DateInput` (7.5), the calendar opens on today, `min` the earliest allowed date, `max` today (Brasília); the `link` button `Hoje` fills today | yes | **empty**: never the NF's date, the purchase's, a due date, nor today without a tap | "Informe a data do acordo." · "Informe uma data válida." · "A data do acordo não pode ser depois de hoje." (proposed) · "A data do acordo não pode ser antes da emissão das contas." (proposed) | `settled_on` |
| Motivo | `Textarea`, 3 rows, counter "{n}/200", trimmed on send, one paragraph (`Enter` inserts nothing and does not submit; pasted line breaks become a space) | yes, 1 to 200 characters | empty | "Informe o motivo do encontro de contas." · "Use no máximo 200 caracteres." | `reason` |
| Acordo (opcional) | `FileInput`, `accept` `.pdf,.jpg,.jpeg,.png,.heic,.heif`; PDF up to 20 MB, photo up to 10 MB (ADR 0048 D10.5; the documents' limits, 10 per target); after choosing: name, size, "Trocar arquivo", `X` "Remover o arquivo" | no | none | the device checks of `document-attachments.md` 3.1: "Use um arquivo PDF, JPG, PNG ou HEIC." · "O arquivo passa de 20 MB. Escolha um menor." (photo: "A foto passa de 10 MB. Escolha uma menor." (proposed)) · "O arquivo está vazio." | sent after the save, `POST /documents` with `doc_type` `contrato`, linked to both settlements |
| (hidden) | | | | | `purpose` = `encontro`; `payable` and `receivable` as `{ title_id, installment_number, version }` |

Rules of the fields:

- **Earliest allowed date (Q-1 (encontro), user 2026-12-15).** It is the later of the two contas' issue dates (the candidate's `issued_on`, and this conta's: its `created_at` in Brasília time, the same rule the API uses). It is shown as soon as a candidate is chosen: "A partir de {dd/MM/yyyy}, a emissão da conta mais nova." (proposed). Before a candidate is chosen the line is not drawn. A date equal to it is accepted. The hint to write an earlier verbal agreement in the reason is the second sentence of the Motivo helper, so it is read at the place where the person will type it.
- **The date is never guessed.** Picking a candidate or an amount never fills it. `Hoje` is a deliberate tap.
- **The reason is free text that may name a person.** Never in a toast, an `aria-live` message, the URL, or the browser's saved draft. It is shown on both contas to whoever can read them, and is replaced by “Removido a pedido do titular” if the partner asks for his data to be deleted (see `encontro-title-marks.md`, section 6).
- **The amount helper** "Até {R$}, o menor valor em aberto das duas contas." reads from the two open amounts the API gave; it is a hint, the API stays the authority (AC-5). A partial amount is allowed; the remainder of each side stays open.
- **Inline validation** on blur; on "Conferir" the first invalid field takes focus and an `Alert` is not used for field errors.
- The Valor, Data, Motivo and Acordo fields are disabled until a candidate is chosen, except when there is exactly one (then it is already chosen). Reason: the amount and the date depend on the chosen conta.

### The candidate row

Each candidate is a `RadioGroupItem` row, `min-h-14` (44 px target at least), with:

| Part | Content |
|---|---|
| First line | the `description` (truncated to one line on the phone, with `title`), and at the right the badge of the origin when it is not manual ("Compra de grão", "Venda", ...; `outline`) |
| Second line (muted) | "Parcela {n} · emitida em {dd/MM/yyyy} · vence {dd/MM/yyyy}" (`issued_on`, `due_on`) |
| Third line | "Em aberto" and `Money`, right-aligned, tabular (`open_amount`) |

**When the owner rule applies to this candidate** (`requires_owner` true) and the person is **not an owner**, the row is shown **disabled** (`aria-disabled`, not selectable, muted) with a fourth line that gives the reason, one of the three texts below. Owners see no such line. A non-owner who gets a refusal anyway (a race) sees the same text in the Alert of section 7.

| Case | Text under the row | Shown when |
|---|---|---|
| The caller created the payable after the partner's debt | “Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da empresa.” (proposed, AC-22a) | always |
| Unknown author | “Não se sabe quem lançou esta conta a pagar (ela é anterior a este controle). Este encontro de contas precisa ser feito por um dono da empresa.” (proposed, AC-22a) | always |
| Created by an integration | “Esta conta a pagar foi lançada por uma integração depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da empresa.” (proposed, ADR 0048 D-A8) | only if **Q-21 (encontro)** is decided as (b); with (a) this case never appears, the candidate is selectable and nobody sees this text |

Open variant, **Q-21 (encontro)**: a payable created by an integration key. The screen is identical in both variants; what changes is whether the API ever says `requires_owner` for that payable. Recommendation: (b).

Which of the three texts to show needs the API to say it. The candidate has only `requires_owner` (boolean). **Shared change 1** asks for `owner_reason` (`own`, `unknown`, `integration`, or null) on each candidate. Until it exists the row says the generic “Só um dono da empresa pode fazer este encontro de contas.” (proposed) and the exact text of the three comes from the 403 if the person gets there.

## 3. Step 2: "Confira antes de registrar"

```
+----------------------------------------------------------------------+
| Confira antes de registrar                                      [x]  |
| Encontro de contas com João Pereira                                  |
|                                                                      |
|   Encontro de contas                                                 |
|   R$ 49.185,00                                                       |
|                                                                      |
| Conta a pagar     Compra de milho em 23/09/2026 · parcela 1          |
|   Em aberto agora   R$ 49.185,00                                     |
|   Fica em aberto    R$ 0,00 (a conta fica paga)                      |
| Conta a receber   Adiantamento para a colheita · parcela 1           |
|   Em aberto agora   R$ 60.000,00                                     |
|   Fica em aberto    R$ 10.815,00                                     |
| Data do acordo    25/09/2026                                         |
| Motivo            Acordo de 25/09: milho abatido do adiantamento     |
| Acordo            acordo-assinado.pdf (1,2 MB)    (or: Sem arquivo)  |
|                                                                      |
| As duas contas serão baixadas em R$ 49.185,00, sem movimentar conta  |
| bancária ou caixa. Só um dono pode estornar, com um motivo.          |
|                                                                      |
|                  [ Voltar ] [ Registrar encontro ]                   |
+----------------------------------------------------------------------+
```

- The figure `R$ 49.185,00` is the display figure (`text-2xl`, tabular, always with `R$` and the words “Encontro de contas” beside it). Source of every other figure: the open amounts of step 1 and the typed amount; the screen subtracts two numbers the API gave and the API remains the authority on save. (The ADR has no server preview for the encontro; if the Architect adds one the step reads it: **Shared change 4**.)
- “Fica em aberto” at R$ 0,00 reads “R$ 0,00 (a conta fica paga)” for a payable and “(a conta fica recebida)” for a receivable; above 0 it reads “R$ {x}” alone. Pairs are a `dl`; the two sides come in the order payable, receivable, whichever conta the dialog was opened from.
- The confirmation sentence is the approved text: “As duas contas serão baixadas em {valor}, sem movimentar conta bancária ou caixa.” The second sentence, “Só um dono pode estornar, com um motivo.”, is the same notice as in “Não cobrar”.
- Step 2 is announced by a visually hidden `aria-live="polite"` text, “Passo 2 de 2” (the dialog still says “Passo” until the conversion to “Etapa”, 6.4); focus goes to `Voltar`; the confirm is never the focus on arrival.
- “Registrar encontro” (`default`; pending `Spinner` and “Registrando…”; every field and both buttons disabled, Esc and `X` blocked) calls `POST /offsets`:

```json
{ "purpose": "encontro",
  "payable":    { "title_id": "…", "installment_number": 1, "version": 3 },
  "receivable": { "title_id": "…", "installment_number": 1, "version": 5 },
  "amount": 4918500, "settled_on": "2026-09-25",
  "reason": "Acordo de 25/09: milho abatido do adiantamento" }
```

- Closing in step 2 (Esc, `X`, `Voltar` then `Cancelar`) asks nothing; nothing was written.

## 4. After saving

| Case | What happens |
|---|---|
| 201, no file | the dialog closes; toast “Encontro de contas registrado.” (no figures, no reason, no name); the conta is read again; focus goes to the heading “Baixas” |
| 201, with file | the dialog stays on step 2 with “Registrando…” changed to “Enviando o acordo…” (the encontro is already saved; the buttons stay disabled); then `POST /documents` (multipart) with `doc_type` `contrato` and the two settlement ids (`payable.settlement_id`, `receivable.settlement_id` of the answer). On success: as “201, no file”, toast “Encontro de contas registrado e acordo anexado.” (proposed) |
| 201, the upload fails | the dialog does not close: step 2 turns into the state below. The encontro stays saved |

```
+----------------------------------------------------------------------+
| Encontro de contas registrado                                   [x]  |
|                                                                      |
| (!) O encontro de contas foi registrado, mas o acordo não foi        |
|     enviado. Tente de novo ou conclua e anexe o acordo depois.       |
|                                                                      |
|     acordo-assinado.pdf (1,2 MB)                                     |
|                                                                      |
|                 [ Concluir ] [ Tentar de novo ]                      |
+----------------------------------------------------------------------+
```

`Alert` `warning`, `role="alert"`; focus on “Tentar de novo”. “Concluir” closes the dialog and reads the conta. The API's message for the file (type, size, 10 documents per target) is shown under the file name. “Anexe o acordo depois” requires the conta's Documentos section to offer the type “Contrato” on a baixa of an encontro (**Shared change 5**); until then the sentence reads “…ou conclua.” (proposed).

## 5. Errors (the dialog stays open and keeps what was typed)

| Answer | Where | Text |
|---|---|---|
| 422 `invalid` on `settled_on`, `reason`, `amount` | under the field; the dialog goes back to step 1 when it was in step 2 | the API's message |
| 422 `settlement_exceeds_installment` | under “Valor”, naming the side by the API's `field`: “…da conta a pagar” or “…da conta a receber” | “O valor passa do que falta pagar desta parcela.” |
| 422 `period_closed` | under “Data do acordo” | the API's message (month close, ADR 0045) and, under it, “Escolha uma data de um mês aberto ou peça a um dono para reabrir o mês.” (proposed) |
| 422 `encontro_title_kinds`, `encontro_title_excluded`, `encontro_partner_mismatch`, `offset_title_intercompany` | `Alert` destructive at the top (the screen never offers these cases: it is a stale screen) | the API's message: “Escolha uma conta a pagar e uma conta a receber.” · “Esta conta não pode entrar em um encontro de contas.” · “As duas contas precisam ser do mesmo parceiro.”; button “Fechar” |
| 422 `encontro_shareholder` | `Alert` destructive | “Encontro de contas de sócio é feito na conta corrente do sócio.” with the link “Ver a posição do sócio” (`/financeiro/posicao-de-socios/{partner_id}`, only with `shareholder_account:read`); “Fechar” |
| 422 `encontro_partner_purged` | `Alert` destructive | “Os dados deste parceiro foram excluídos a pedido do titular; não é possível fazer um encontro de contas com ele.” (proposed, ADR 0048 D2.2 7a); “Fechar” |
| 403 `forbidden` with one of the three owner texts (AC-22a) | `Alert` destructive at the top of step 1, the dialog goes back to step 1, the candidates are read again | the API's text, as in section 2; “Fechar” |
| 403 `forbidden` without text (permission lost; an integration key never reaches the screen) | `Alert` destructive | “Você não tem permissão para fazer um encontro de contas.” (proposed); permissions refreshed, the item disappears |
| 409 `conflict` | `Alert` destructive | “Uma das contas mudou desde que você abriu. Atualize e tente de novo.” (proposed, as “Não cobrar”) with `Atualizar` (reads the conta and the candidates again; what was typed is kept when the choice is still valid) |
| 404 `not_found` | the dialog closes | toast “Uma das contas não existe mais.” (proposed); the page reads again |
| Network failure | `Alert` destructive | “Sem conexão com o servidor. Confira a internet e tente de novo.” |

Each `Alert` is `role="alert"`. A refused save writes nothing, so “Tentar de novo” is always safe.

## 6. States

| State | What the user sees |
|---|---|
| Loading the candidates | the dialog opens at once with its title and description; the candidates area shows three `Skeleton` rows; the other fields are drawn disabled; hidden text “Carregando…” |
| No candidate | `Empty` (`ArrowLeftRight`) in the candidates area: title “Nenhuma conta para o encontro” (proposed), text “{Parceiro} precisa ter uma conta a receber em aberto para um encontro com esta conta a pagar.” (a receivable: “…uma conta a pagar em aberto para um encontro com esta conta a receber.”) (proposed); only “Fechar” |
| Error loading the candidates | `Alert` destructive with the API's message and `Tentar de novo` |
| Closed month | only known when the API answers: `period_closed` under “Data do acordo” (section 5). An earlier month is never blocked by the screen |
| Partner purged | the item is not drawn (`can_encontro` false); on a stale screen the Alert of section 5 |
| Sócio | the item is not drawn; on a stale screen the Alert of section 5 |
| No permission | the item is not drawn |
| Success | section 4 |

## 7. Responsive

- 360 px: the dialog is full width with 16 px margins and scrolls inside; the footer stacks with “Conferir” or “Registrar encontro” on top; `Tudo` and `Hoje` go under their fields at 44 px; each candidate row wraps (description on up to two lines, the date line under it, “Em aberto” on its own line); step 2's `dl` stacks (label over value) and the display figure stays on one line (`text-2xl`; a value too large to show follows 7.12); the file picker button is full width, 44 px.
- From 640 px the footer is side by side.
- The candidates list scrolls inside its own area (`max-h-72`) so the fields below stay reachable; the area is focusable (`tabIndex={0}`) and named “Contas do parceiro”.

## 8. Accessibility

- `role="dialog"` named by the title and described by the description line; the step 2 `dl` is inside the described region so the figures are read when it appears.
- The candidates are a real `RadioGroup` with a visible legend; the arrows move between rows; a disabled row keeps its reason text tied by `aria-describedby`, so a screen reader hears the three texts; the reason is not a tooltip.
- Fields have visible labels; helper and error are tied by `aria-describedby`; the counter is not live.
- Initial focus: the candidates group (the first control the person must use); step 2 focuses `Voltar`; closing returns focus to the menu button that opened the dialog, or to the heading “Baixas” after a save.
- Status and refusals are words with icons; color is never the only signal; “Registrar encontro” is not red (nothing is destroyed) and the reversal's red is kept for `encontro-reverse-dialog.md`.
- Targets are 44 px on the phone. The upload's progress is announced politely (“Enviando o acordo…”).

## 9. Acceptance criteria covered

AC-1 (create; both amounts, one installment per side), AC-2 and AC-3 (stale-screen refusals), AC-5 (amount, partial), AC-6 (date: empty, never prefilled, the earliest allowed date shown, the verbal-agreement hint, the closed month), AC-7 (reason), AC-8 (no interest or discount field exists), AC-9 (the item is drawn only for eligible contas), AC-11 (the confirmation sentence: no account moves), AC-15 (the agreement, optional, `contrato`, both settlements), AC-22 (permission: not drawn), AC-22a (the three texts, disabled candidates), AC-22c (an integration key never reaches the screen), AC-24 (both company kinds), AC-25 (sócio, Alert). Not here: AC-23 (assistant: a preview of its own, `assistant-texts.md`).

## 10. Texts marked "proposed" (for the user's approval)

“A partir de {data}, a emissão da conta mais nova.” · “O valor passa do que está em aberto em uma das contas.” · “A data do acordo não pode ser depois de hoje.” · “A data do acordo não pode ser antes da emissão das contas.” · “A foto passa de 10 MB. Escolha uma menor.” · the three owner texts and the generic “Só um dono da empresa pode fazer este encontro de contas.” · “Registrar encontro”, “Registrando…”, “Enviando o acordo…”, “Confira antes de registrar” · “Encontro de contas registrado.” · “Encontro de contas registrado e acordo anexado.” · “O encontro de contas foi registrado, mas o acordo não foi enviado. Tente de novo ou conclua e anexe o acordo depois.” · “Nenhuma conta para o encontro” and its text · “Escolha uma data de um mês aberto ou peça a um dono para reabrir o mês.” · “Você não tem permissão para fazer um encontro de contas.” · “Uma das contas mudou desde que você abriu. Atualize e tente de novo.” · “Uma das contas não existe mais.” · the Motivo helper. Approved already (Q-11, 2026-12-10): “Encontro de contas”, the dialog title, the field names Valor, Data do acordo, Motivo, Acordo (opcional), the confirmation sentence, and the error texts for kinds, partner, excluded, sócio.

## 11. Contract gaps and shared changes (for the Architect, then the frontend integration)

1. **Owner reason on each candidate**: `owner_reason` (`own`, `unknown`, `integration`, null) beside `requires_owner`, so the right text shows before the attempt. Fallback: generic line plus the 403's text.
2. **This conta's issue date**: the title read has `created_at` only; the screen converts it to Brasília time, which is what `not_charged::issued_on` does. A field `issued_on` on the title read would remove the duplicated rule.
3. **`can_encontro`** on the title read and on the list item (the ADR gives it on the title read).
4. **Optional server preview**: none exists; step 2 subtracts two numbers the API gave. If the Architect adds a preview with a token, step 2 uses it like “Não cobrar”.
5. **Documents**: the Documentos section of the conta (`document-attachments.md`) must offer the type “Contrato” on a baixa of an encontro, for “anexe o acordo depois”.
6. **`schema.ts`** is not changed by this spec; the integration task regenerates it.
