# Encontro de contas: estornar (#126, E0-UX)

**Route:** none of its own. A dialog opened by the button “Estornar” of an encontro on the conta's page (`title.md`, `encontro-title-marks.md`), from either of the two contas · **Layout:** App · **Users:** the **owner** only (Q-2 (encontro), user 2026-12-15). `settlement:delete` is not enough; the office clerk never sees the button · **Company kinds:** farm and grain merchant · **Status:** proposed; texts marked (proposed) wait for the user

Feature: `docs/product/features/offset-settlement.md` (AC-17, AC-18, AC-21, AC-28, Q-2 and Q-3 (encontro)). Contract: ADR 0048 D3 and its `.openapi.yaml` (`finance_offset_reverse`, `POST /offsets/{id}/reverse`). It is the same dialog as the estorno of “Não cobrar” (`patterns-not-charged.md` section 6): the same field, the same rules, the same words; only the text about what reopens changes.

## Purpose

The owner undoes an encontro recorded by mistake, says why, and both contas reopen together. Nothing is deleted: the encontro and its two baixas stay in the history as “Estornado”, with who, when and why. The assistant never reverses (it has no such operation); asked to, it says that an owner does it on this screen.

```mermaid
flowchart TD
    A["Dono: Estornar o encontro (na linha da conta)"] --> B["Dialog: motivo do estorno"]
    B -->|"Estornar"| C["POST /offsets/{id}/reverse { reason, title_id, version }"]
    C -->|"200"| D["Toast; a conta é lida de novo; as duas contas reabrem"]
    C -->|"422 invalid"| B
    C -->|"422 period_closed"| E["Alert: mês fechado; um dono reabre o mês antes"]
    C -->|"409 conflict"| F["Atualizar a conta"]
    C -->|"404"| G["Fecha; toast: já foi estornado"]
    C -->|"403"| H["Alert; o botão some"]
```

## 1. Where the action is

| Screen | Where | Visible when |
|---|---|---|
| Conta's page, “Baixas” (`encontro-title-marks.md`) | the button “Estornar” on the encontro's row (name “Estornar o encontro de contas de 25/09/2026, R$ 49.185,00”), on **either** contas of the encontro | the member is an owner (`can_reverse_encontro` of the title read) and the encontro is live (not yet reversed) |

For anyone else the button is **not drawn** and nothing is said. There is no “Editar”: an encontro is never edited (AC-18); `PATCH /settlements/{id}` is never called for it, and `DELETE /settlements/{id}` is never called (it answers 422 `offset_reason_required`).

## 2. The dialog

`Dialog` (it has a field; never an `AlertDialog`), `sm:max-w-md`.

```
+--------------------------------------------------------------+
| Estornar o encontro de contas?                          [x]  |
| Compra de milho × Adiantamento para a colheita               |
| 25/09/2026 · R$ 49.185,00                                    |
|                                                              |
| As baixas das duas contas serão estornadas. As duas contas   |
| voltam a ficar em aberto em R$ 49.185,00. O encontro         |
| continua no histórico, com o estorno.                        |
|                                                              |
| Motivo do estorno                                            |
| [                                                          ] |
| [                                                          ] |
| Obrigatório, pelo menos 10 caracteres.              0/200    |
|                                                              |
|                  [ Cancelar ] [ Estornar ]                   |
+--------------------------------------------------------------+
```

- Title: “Estornar o encontro de contas?” and the first sentence of the body are the approved text (“As baixas das duas contas serão estornadas.”). The rest of the body is proposed.
- Description (`DialogDescription`): “{descrição da conta a pagar} × {descrição da conta a receber}” on one line, then “{data do acordo} · {R$}” (both from the encontro, the figures are the API's). Both contas are named so the owner sees that **both** reopen, whichever page he is on.
- Body sentence: “As baixas das duas contas serão estornadas. As duas contas voltam a ficar em aberto em {R$}. O encontro continua no histórico, com o estorno.” (proposed, after the approved first sentence).
- Initial focus: the field. Confirm “Estornar” (`destructive`; pending `Spinner` and “Estornando…”; field and both buttons disabled, Esc and `X` blocked).

| Label | Type | Required | Validation message | API field |
|---|---|---|---|---|
| Motivo do estorno | `Textarea`, 3 rows, counter “{n}/200”, trimmed, one paragraph (no control or invisible character: `Enter` inserts nothing, pasted line breaks become a space), the same rules as “Não cobrar” | yes, 10 to 200 characters | “Escreva o motivo do estorno (pelo menos 10 caracteres).” · “Use no máximo 200 caracteres.” | `reason` |
| (hidden) | the id of the conta of the page | | | `title_id` (required for an encontro; the API refuses another conta's id with 422 `invalid`) |
| (hidden) | the conta's `version` read when the page loaded | | | `version` |
| (hidden) | the encontro's id | | | path `{id}` |

Helper under the field: “Obrigatório, pelo menos 10 caracteres.”; with 1 to 9 characters after blur it becomes “Faltam {x} caracteres.” (“Falta 1 caractere.” when {x} is 1). The reason is free text that may name a person: never in a toast, an `aria-live` message, the URL, or the browser's saved draft.

### When the partner asked for his data to be deleted (Q-3 (encontro))

The reversal still works (the owner may need to undo it). The typed reason is **validated and then discarded**: the system stores “Removido a pedido do titular” in its place (ADR 0048 D3.1). When the screen knows the partner was purged, it says so before the field, in an `Alert` `info`: “O parceiro pediu a exclusão dos dados. O motivo que você escrever não será guardado: o estorno fica registrado com “Removido a pedido do titular”.” (proposed). The field stays required (10 to 200). How the screen knows: **Shared change 1** (`partner_purged` on the encontro of the title read); without it the Alert is not drawn and the behavior is the same.

## 3. Calls and answers

`POST /offsets/{id}/reverse` with `{ reason, title_id, version }`. Success is 200 with the acting conta: the dialog closes, toast “Encontro de contas estornado. As duas contas voltaram a ficar em aberto.” (proposed; no figures, no reason), the page reads the conta again (and, when it came from the review list, that list), focus goes to the heading “Baixas”.

| Answer | Where | Text |
|---|---|---|
| 422 `invalid` on `reason` | under the field | “Escreva o motivo do estorno (pelo menos 10 caracteres).” |
| 422 `period_closed` (the month of the encontro's date is closed, Q-18) | `Alert` destructive at the top; the dialog stays open | the API's message, and under it: “O encontro é de {mês/ano}. Um dono precisa reabrir o mês antes de estornar.” (proposed); the link “Reabrir mês” goes to the month-close screen when the person may reopen (`period-close`, not specified here; **Shared change 2**). After the month is reopened the same dialog works |
| 409 `conflict` | `Alert` destructive | “Esta conta mudou desde que você abriu. Atualize e tente de novo.” with `Atualizar` (closes the dialog and reads the conta) |
| 404 | the dialog closes | toast “Este encontro de contas já foi estornado.” (proposed); the page reads again |
| 403 `forbidden` | `Alert` destructive | “Só o dono da companhia pode estornar o encontro de contas.” (proposed) or the API's message; permissions refreshed; the button disappears |
| 422 `offset_is_shareholder_ledger`, `offset_is_intercompany` (stale screen) | `Alert` destructive | the API's message; “Fechar” |
| Network failure | `Alert` destructive | “Sem conexão com o servidor. Confira a internet e tente de novo.” |

## 4. Closed month (the state the owner must understand)

The screen does not know in advance that the month is closed (no field says so), so the button stays and the answer decides. The Alert names the month of the encontro's date, not of today, so it is clear why a recent action is refused: the **agreement date** counts. The dialog does not offer to reverse in another month and does not suggest changing the date.

```
+--------------------------------------------------------------+
| (!) O mês de setembro de 2026 está fechado.                  |
|     Um dono precisa reabrir o mês antes de estornar.         |
|     [ Reabrir mês ]                                          |
+--------------------------------------------------------------+
```

The API's own message goes first when it carries one; the wording above is the screen's complement (proposed). The word is “mês”, never “período”.

## 5. States

| State | What the user sees |
|---|---|
| Ready | as the wireframe |
| Pending | “Estornando…”; nothing else works |
| Errors | section 3, the dialog keeps what was typed |
| Closed month | section 4 |
| Partner purged | the `info` Alert of section 2; the line of the encontro already shows “Removido a pedido do titular” as its reason (stored text, never edited by the screen) |
| Already reversed (stale) | 404: closes, toast, the line gains “Estornado” |
| Not an owner | the button is not drawn |

## 6. Responsive

360 px: the dialog is full width with 16 px margins; the footer is stacked with “Estornar” on top; the description wraps to up to three lines; the buttons are 44 px. The button “Estornar” on the page is full width on the phone (`encontro-title-marks.md`).

## 7. Accessibility

- `role="dialog"` named by the title, described by the description line; errors are `role="alert"`; the `Alert` of the closed month moves focus to itself so a screen reader hears the month and the action.
- Field with visible label, helper and error by `aria-describedby`; the counter is not live.
- The destructive red of “Estornar” always comes with the word. The estorno's row on the page is a word with an icon (“Estornado”, `Undo2`), never color alone.
- Focus returns to the “Estornar” button that opened it; when the row changed, to the heading “Baixas”.

## 8. Acceptance criteria covered

AC-17 (owner only: the button is not drawn, 403 text; the reason 10 to 200; both sides reopen; “Estornado” with who, when, why; stale version 409; second reversal 404; closed month refused until “Reabrir mês”), AC-18 (no edit), AC-21 (the audit records who and the reason: seen in “Ver o histórico desta conta”), AC-28 and Q-3 (the purged partner's reversal), AC-23's last part (the assistant never reverses: nothing here is offered to it).

## 9. Texts marked “proposed”

“Estornando…” and the body's second and third sentences · “Encontro de contas estornado. As duas contas voltaram a ficar em aberto.” · “Este encontro de contas já foi estornado.” · “Só o dono da companhia pode estornar o encontro de contas.” · “O encontro é de {mês/ano}. Um dono precisa reabrir o mês antes de estornar.” · the purged-partner `Alert`. Approved or taken from “Não cobrar”: “Estornar o encontro de contas? As baixas das duas contas serão estornadas.” (the spec), “Motivo do estorno”, “Escreva o motivo do estorno (pelo menos 10 caracteres).” (#140).

## 10. Shared changes and gaps

1. **`partner_purged`** (boolean) on the encontro of the title's settlement (`offset`), so the screen warns the owner that the typed reason will not be kept. Without it, no warning.
2. **Month close screen**: the link “Reabrir mês” needs the route of `period-close`, not specified on this branch. Until then the Alert shows the sentence only, without the link.
3. **Audit labels** for `change-records.md` (`audit/`): `finance.offset.create` “Encontro de contas”, `finance.offset.reverse` “Estorno de encontro de contas”; the partner-purge action is `finance.partner_purged` (label “Dados de parceiro excluídos a pedido do titular”, proposed): a record of the company with counts only, no reason text, and no entry on the conta.
