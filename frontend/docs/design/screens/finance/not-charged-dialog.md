# Não cobrar uma conta (#140, N1 and N1-FE)

**Route:** none of its own. It adds a dialog and a section to screens that exist: the conta's page (`title.md`, `/financeiro/contas-a-receber/{id}` and `/financeiro/contas-a-pagar/{id}`) and the lists (`titles.md`) · **Layout:** App · **Users:** the **owner** only (the office clerk and every other member never see the action) · **Permission:** the company's owner; no permission grants it, and an integration key or the assistant cannot do it · **Company kinds:** farm and grain merchant · **Status:** proposed; texts marked (proposed) wait for the user

Feature: `docs/product/features/waive-charges.md` rev 3 (AC-1 to AC-10, AC-20 to AC-22, AC-28, AC-29, AC-34). Contract: ADR 0042 amendment #140 (`0042-amendment-140-not-charged.md`, section A2, and its `.openapi.yaml`: `finance_title_not_charged_preview`, `finance_title_not_charged_register`, `finance_offset_reverse`, `TitleNotChargedFields`). Pattern, words and shared texts: `system/patterns-not-charged.md` (6.29), read it first. Related: `settlement-dialog.md`, `intercompany-payment.md`, `not-charged-pair.md` (N2).

## Purpose

The owner decides, one conta at a time, that an amount will not be charged (or, for a payable, that the creditor forgave it), writes why, sees what will change, and confirms. The conta stops counting as money to receive. No account, no lançamento, no comprovante. Anyone can read it afterwards on the conta, in the history and in the reports; only the owner can undo it, with a reason.

```mermaid
flowchart TD
    A["Dono abre a conta (ou a linha da lista)"] --> B{"Mais ações: Não cobrar"}
    B --> C["Passo 1: valor, data, motivo"]
    C -->|"Conferir"| D["POST .../not-charged/preview"]
    D -->|"422"| C
    D -->|"200"| E["Passo 2: prévia com o valor"]
    E -->|"Voltar"| C
    E -->|"Confirmar"| F["POST .../not-charged com preview_token"]
    F -->|"201"| G["Toast; seção Não cobrado; selo ou status"]
    F -->|"409 preview_stale"| E
    F -->|"409 conflict"| H["Atualizar a conta"]
    G --> I["Estornar (dono): motivo >= 10"]
    I -->|"POST /offsets/{id}/reverse"| J["Conta aberta de novo; as duas linhas ficam"]
```

## 1. Where the action is

| Screen | Where | Visible when |
|---|---|---|
| Conta's page (`title.md`) | the menu "Mais ações", item **Não cobrar** (a payable: **Dívida perdoada pelo credor**), before the `Separator` that precedes "Remover". It is not a button next to "Dar baixa": "Dar baixa" stays the one primary action | owner; `open_amount` above 0; origin not `employee_payment` or `monthly_withholding`; `origin_status` not `reverted`; an inter-company origin opens the other dialog (`not-charged-pair.md`); a payable too (W-2 (a), decided) |
| Lists (`titles.md`), row menu "Ações da conta {descrição}" | the same item, same rules. It opens the same dialog on the row's conta; it reads `GET /titles/{id}` first when the row has no `version` | same |
| Launching a manual receivable (N4, `title-form.md`) | not in this spec; the tick "Não cobrar" at launch is N4 | N4 |

Item in the menu (visible text and accessible name; proposed, 2026-12-15):

| Where | Receivable | Payable |
|---|---|---|
| Conta's page (the page is the context) | "Não cobrar" | "Dívida perdoada pelo credor" |
| List row menu | "Não cobrar a conta {descrição}" | "Dívida perdoada pelo credor na conta {descrição}" |

Icon `CircleSlash`, `aria-hidden`.

## 2. The dialog (steps 1 and 2)

The pattern is in `patterns-not-charged.md` section 3; this is the screen's use. `Dialog` `sm:max-w-md`.

### Step 1: "Não cobrar esta conta"

```
+--------------------------------------------------------------+
| Não cobrar esta conta                                   [x]  |
| Manutenção L200 · Parceiro A · em aberto R$ 1.405,00         |
|                                                              |
| Valor que não será cobrado                                   |
| [ R$ 1.405,00 ]                              [ Tudo ]        |
| Em aberto: R$ 1.405,00.                                      |
|                                                              |
| Data                                                         |
| [ __/__/____ ] [cal]                         [ Hoje ]        |
|                                                              |
| Motivo                                                       |
| [                                                          ] |
| [                                                          ] |
| Obrigatório. Escreva com as suas palavras, pelo menos 10     |
| caracteres. Fica registrado com o seu nome.         0/200   |
|                                                              |
| Estornar a comissão também?     (only with a commission)     |
| (o) Não   ( ) Sim                                            |
| Escolha agora. Com Sim, a comissão do corretor sobre este    |
| valor é estornada.                                           |
|                                                              |
|                      [ Cancelar ] [ Conferir ]               |
+--------------------------------------------------------------+
```

Fields, rules and messages: `patterns-not-charged.md` section 3. Mapping:

| Label | API field | Notes |
|---|---|---|
| Valor que não será cobrado | `amount` (cents) | `MoneyInput`; default `open_amount`; helper "Em aberto: {R$}." from `open_amount` |
| Data | `settled_on` | `DateInput`, max today (Brasília) |
| Motivo | `reason` | trimmed on send |
| Estornar a comissão também? | `reverse_commission` (boolean; provisional name) | `RadioGroup`, "Não" preselected; drawn only when the conta has a commission (`has_commission`, provisional); sent as `false` otherwise |
| (hidden) | `version` | the conta's `version` read when the dialog opened |

A payable (decided): title "Dívida perdoada pelo credor", the amount label "Valor perdoado", the motivo label "Motivo", and under the description an `Alert` `info`: "A conta fica fechada neste valor, sem pagamento. A despesa, a categoria e o custo do plantio não mudam." (proposed).

"Conferir" (pending "Conferindo…") calls `POST /titles/{id}/not-charged/preview` with `{ amount, settled_on, reason, version }`.

### Step 2: "Confira antes de confirmar"

```
+--------------------------------------------------------------+
| Confira antes de confirmar                              [x]  |
| Manutenção L200 · Parceiro A · em aberto R$ 1.405,00         |
|                                                              |
|   Não cobrado                                                |
|   R$ 1.405,00                                                |
|                                                              |
| Conta              Manutenção L200 · Parceiro A · 02/11/2026 |
| Valor da conta     R$ 1.405,00                               |
| Em aberto agora    R$ 1.405,00                               |
| Fica em aberto     R$ 0,00                                   |
| Parcelas que fecham                                          |
|   Parcela 1 · vence 30/11/2026 · fecha R$ 1.405,00           |
| Data               14/12/2026                                |
| Motivo             Combinado com o dono: não será cobrado.   |
| Comissão do corretor (only with "Sim"):                      |
|   Comissão estornada: R$ 70,00 · Corretor X                  |
|   (!) A comissão de R$ 70,00 já foi paga a Corretor X. O     |
|       sistema propõe um débito de R$ 70,00 ao corretor, a    |
|       descontar das próximas comissões.  (only when paid)    |
|                                                              |
| Nenhuma conta do banco é mexida. Só um dono pode estornar,   |
| com um motivo.                                               |
|                                                              |
|                       [ Voltar ] [ Confirmar ]               |
+--------------------------------------------------------------+
```

- Source: `NotChargedPreview` (`title.description`, `partner_name`, `issued_on`, `title.amount`, `title.open_amount`, `amount`, `open_after`, `installments[]`, `settled_on`, `reason`). The figures are the API's, not recomputed.
- "Fica em aberto" at R$ 0,00 reads "R$ 0,00 (a conta fica fechada)" (proposed) so the consequence is a sentence, not only a figure; above 0 it reads "R$ {x}" alone.
- "Confirmar" (`destructive`; pending "Confirmando…") calls `POST /titles/{id}/not-charged` with the same body plus `preview_token`. On 201 the answer carries the conta with its `not_charged` lines: the page uses it and still reads the list again.
- A large amount is shown exactly like a small one: no threshold, no second question (D-13).
- With "Sim" the preview adds the commission block (`commission_reversal`, `broker_debit_proposal`; provisional names, figures from the API; texts in `patterns-not-charged.md` section 3). The broker debit is a **proposal** the preview shows, not something the person edits here; the answer of the register says whether it was created. Illustrative figures only.
- Errors: `patterns-not-charged.md` section 3 (409 `preview_stale` returns to the new preview in this same step).

## 3. The conta's page (`title.md`) changes

### A conta (the block of figures)

| Label | Content | API field |
|---|---|---|
| Total | as today | `amount` |
| Pago (receivable: Recebido) | `Money`, as the API sends it. **Not reduced** by the Não cobrado: `settled_amount` is money only (ADR 0042 amendment); no subtraction on the screen | `settled_amount` |
| Não cobrado (a payable: Perdoado pelo credor) | `Money`; the row exists only when `not_charged_amount` is above 0; the value is a link to `#nao-cobrado` | `not_charged_amount` |
| Em aberto | as today | `open_amount` |

The header badges follow `patterns-not-charged.md` section 5 (status, then the selo, then the mark Vencida when it applies).

### Parcelas

"Pago" and "Recebido" do not include the Não cobrado (`settled_amount` is money only). The footnote under the table and the split of the column into "Recebido" and "Não cobrado" per parcela come with N1c; until then this screen adds nothing to the parcelas table.

### Baixas

The "Baixas" table and its blocks **do not list** a Não cobrado: it is not a baixa (no account, no money). The rows to leave out are the offsets of purpose `not_charged` / `creditor_forgave` (Shared change 1). "Compensado na troca" stays for barter only.

### The section "Não cobrado" (`h2`, `id="nao-cobrado"`)

Right after "Baixas" and before "Documentos". Drawn only when the conta has at least one line (live or reversed). Everyone who can open the conta reads it.

```
Não cobrado
+--------------------------------------------------------------------------+
| Não cobrado: R$ 1.405,00 · Combinado com o dono: não será cobrado. ·      |
| Ana Souza, 14/12/2026                                     [ Estornar ]    |
+--------------------------------------------------------------------------+
| Não cobrado: R$ 133,00 · Item pago pela Cerealista, acordado. ·           |
| Ana Souza, 10/12/2026                                     [Estornado]     |
| Estornado por Carlos Lima em 11/12/2026: Foi lançado na conta errada.     |
+--------------------------------------------------------------------------+
Ver o histórico desta conta
```

- One `NotChargedLine` per entry of `not_charged[]` (`patterns-not-charged.md` section 4), newest first. Fields: `amount`, `reason`, `created_by_name`, `settled_on` (the date shown is the typed date; `created_at` is the audit's), `reversed.by_name`, `reversed.at`, `reversed.reason`.
- "Estornar" (`outline`, `sm`; owner only; live lines only) opens the estorno dialog (`patterns-not-charged.md` section 6, which holds its title, description, field, button and toast, receivable and payable; `POST /offsets/{offset_id}/reverse`). A payable's button reads "Estornar a dívida perdoada de {data}, {R$}" as its accessible name.
- A line whose `purpose` is `intercompany_not_charged` goes to the pair estorno (`not-charged-pair.md`).
- Phone: blocks as in section 4 of the pattern.

### "Remover" and "Editar" with a live Não cobrado

"Remover" is disabled with the second line "Estorne o Não cobrado antes." (approved; the existing "Estorne as baixas antes." stays when there is a baixa). The origin's own cancel screens show the API's refusal "Estorne o Não cobrado antes." (approved) in their `Alert` (AC-7). A Não cobrado line has no "Editar": it is never edited (AC-6); `PATCH /settlements/{id}` is not called.

### History

"Ver o histórico desta conta" shows two new actions (labels added to `audit/change-records.md`): `finance.title.not_charged` "Não cobrado", `finance.title.not_charged_reverse` "Estorno de Não cobrado". Each entry has the amount, the typed date, the reason (shown to everyone who can see the title, no restricted variant) and, for the estorno, the estorno's reason (`patterns-history.md` 6.27).

## 4. The list (`titles.md`) changes

| Part | Change |
|---|---|
| Situação column and the phone item | the badges of `patterns-not-charged.md` section 5: status "Não cobrado" (W-8 (a)) when only it closed the conta; the selo "Não cobrado: R$ {x}" beside Paga/Recebida, Parcial or Em aberto when part was waived. In the cell the selo's reason is never shown |
| Filter "Não cobrado" | a `Select` "Não cobrado: Todas" with the options "Todas" and "Só com Não cobrado" (`not_charged=true`), in "Mais filtros" (6.26; until the list migrates, the sixth control of its bar). URL `nao-cobrado=sim`. Chip "Só com Não cobrado" (`secondary` button named "Só com Não cobrado (remover filtro)") |
| The default Situação | choosing "Só com Não cobrado" sets "Situação: Todas" (a conta fully not charged has nothing open and would vanish from "Em aberto"), as a page opened with `origem_id` does; "Limpar filtros" restores the defaults |
| Column "Não cobrado" | only while the filter is on; `Money`, right, `not_charged_amount`; below 1280 px it is a line of the first column ("Não cobrado R$ …") |
| Totals line | unchanged: "Em aberto" and "Vencido" already leave waived amounts out (they are no longer open) |
| Row menu | the item "Não cobrar" (section 1) |
| Attention strip | unchanged (a Não cobrado is not overdue) |

States of the filter: empty with the filter on (and no search by others): `Empty` `CircleSlash`, title "Nenhuma conta com Não cobrado", text "Quando você deixar de cobrar uma conta, ela aparece aqui, com o valor." (proposed); the rest of the lists' states stay.

## 5. States

| State | What the user sees |
|---|---|
| Dialog ready, submitting, errors | `patterns-not-charged.md` section 3 |
| Page loading | as `title.md`; the "Não cobrado" section waits for the conta |
| Conta without any Não cobrado | no section, no row in "A conta", no selo |
| No permission (not the owner) | the menu item, the section's "Estornar" and the filter's helper are not drawn; the section and the selo are still read by everyone who can open the conta |
| Success of the registration | toast "Não cobrado registrado." (a payable: "Dívida perdoada pelo credor registrada."); the status or selo appears; focus on the section heading |
| Success of the estorno | toast "Não cobrado estornado. A conta voltou a ficar em aberto." (a payable: "Dívida perdoada estornada. A conta voltou a ficar em aberto."); the line gains "Estornado" and the open amount grows |
| Origin not offered | the item is absent; no explanation (the owner never asked for it) |

## 6. Responsive

- 360 px: dialog full width with 16 px margins, footer stacked with "Conferir"/"Confirmar" on top; the "Tudo" and "Hoje" links go under their fields at 44 px; the step-2 `dl` stacks (label over value) and the display figure stays one line (`R$ 1.405,00`, `text-2xl`; a value too large to show follows 7.12).
- The section's lines are blocks; "Estornar" is full width.
- The list's selo wraps under the status badge on a phone item.

## 7. Accessibility

- Focus: opening the dialog focuses "Valor"; step 2 focuses "Voltar"; closing returns to the menu button (or, when the row changed, to the section heading).
- The step is announced ("Passo 2 de 2"); the preview is inside the described region; errors use `role="alert"`; the 409 `preview_stale` `Alert` is `role="alert"` and moves focus to "Conferir de novo".
- Status, selo and "Estornado" are words with icons; the destructive red of the buttons is never the only signal.
- The section has a real heading; the lines are a list (`ul`), each with the full sentence as its text, so a screen reader hears "Não cobrado: R$ 1.405,00 · motivo · quem, data".
- Every row button names its target ("Estornar o Não cobrado de 14/12/2026, R$ 1.405,00").

## 8. Acceptance criteria covered

AC-1 (the line: conta page, history), AC-2 (owner only: not drawn; 403 text), AC-3 (one item; no bulk control anywhere), AC-4 (reason 10 to 200, typed date not in the future, amount not above the open), AC-5 (the preview step with the figure), AC-6 (never edited, estorno with reason, both lines kept), AC-7 (Remover disabled text; the refusal text), AC-8 (no account, no comprovante: nothing of the kind in the dialog or the Baixas table), AC-9 (the receivable closed, "Em aberto" falls: the status, the filter, the totals), AC-10 (payable variant, with W-2 (a)), AC-20 (any open receivable), AC-22 (not offered on a payroll or monthly-withholding conta), AC-29 (filter and totals), AC-34 (history lines and labels). Not here: AC-23 (N4), AC-28 and AC-30 to AC-33 (reports and positions, N6).

## 9. Contract gaps and shared changes (for the Architect, then the frontend integration)

1. **Settlements of a Não cobrado.** `GET /titles/{id}` `settlements[]` must say which rows are a Não cobrado (the offset's `purpose`), or leave them out, so the Baixas table never shows them or labels them "Compensado na troca".
2. **Per parcela.** `installments[]` needs `not_charged` (live sum per parcela) so "Pago" and "Recebido" are true; otherwise the footnote of section 3 is the fallback.
3. **`settled_amount`.** Resolved (ADR 0042 amendment): it is money only and excludes the Não cobrado; the screen does not subtract.
4. **List item** needs `version` and `not_charged_amount` (to open the dialog from a row without another read, and for the filter's column).
5. **`status` filter.** Which `status` value a conta of status `not_charged` falls under (`settled`?). The design does not depend on it: the filter "Só com Não cobrado" plus "Situação: Todas" always finds it.
6. **`not_charged[]`** must carry the pair's id and the purpose `intercompany_not_charged` (see `not-charged-pair.md`).
7. **Commission (Z-5).** The title or its preview needs `has_commission`; the request needs `reverse_commission`; the preview needs `commission_reversal` (amount, broker name) and `broker_debit_proposal` (amount, broker name, present only when the commission was paid). Names are provisional until the ADR amendment (`reverse_commission`) is final; the screen follows the final names.
8. **Assistant.** A preview prepared by the assistant needs a way to open the dialog at step 2 (a link with the preview's reference, or the owner re-running the preview); the Architect decides. The apply is never the assistant's.
9. **No `schema.ts` change by this spec**: the frontend integration task regenerates it from the final `openapi.json`.
