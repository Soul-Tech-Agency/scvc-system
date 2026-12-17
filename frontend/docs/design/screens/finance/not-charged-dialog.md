# Não cobrar uma conta (#140, N1 and N1-FE)

**Route:** none of its own. It adds a dialog and a section to screens that exist: the conta's page (`title.md`, `/financeiro/contas-a-receber/{id}` and `/financeiro/contas-a-pagar/{id}`) and the lists (`titles.md`) · **Layout:** App · **Users:** the **owner** only (the office clerk and every other member never see the action) · **Permission:** the company's owner; no permission grants it, and an integration key or the assistant cannot do it · **Company kinds:** farm and grain merchant · **Status:** the texts were approved by the user on 2026-12-17 (second round), except the one marked (proposed) in section 2 (the payable's step-1 title). Checked on 2026-12-16 against the N1c backend (`agent/n1b2`: `title.rs`, `settlement.rs`, `not_charged.rs`); the field names in this spec are the real ones, except where a name is still marked provisional (the commission, N1d)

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
| Conta's page (`title.md`) | the menu "Mais ações", item **Não cobrar** (a payable: **Registrar dívida perdoada pelo credor**), before the `Separator` that precedes "Remover". It is not a button next to "Dar baixa": "Dar baixa" stays the one primary action | the owner and `can_not_charge` is `true` (`GET /titles/{id}` answers it: owner, open conta, an allowed origin, no live broker's commission). The server also decides `open_amount` above 0, origin not `employee_payment` or `monthly_withholding` (nor a payroll conta), `origin_status` not `reverted`; an inter-company origin opens the other dialog (`not-charged-pair.md`); a payable too (W-2 (a), decided) |
| Lists (`titles.md`), row menu "Ações da conta {descrição}" | the same item. The list items carry no `can_not_charge`, so the owner sees the item when the row is open (`open_amount` above 0) and its origin is not one of the excluded ones; the item opens the dialog, which first reads `GET /titles/{id}` (fresh `version` and `can_not_charge`). When `can_not_charge` comes `false` the dialog shows only an `Alert` `warning` with the API's reason (a live commission: 422 `not_charged_commission_pending`; text if the API sends none, version (A), approved 2026-12-17: "Esta conta tem comissão de corretor e, por enquanto, não pode deixar de ser cobrada.") and "Fechar" | same |
| Launching a manual receivable (N4, `title-form.md`) | not in this spec; the tick "Não cobrar" at launch is N4 | N4 |

Item in the menu (visible text and accessible name; approved by the user, 2026-12-17):

| Where | Receivable | Payable |
|---|---|---|
| Conta's page (the page is the context) | "Não cobrar" | "Registrar dívida perdoada pelo credor" |
| List row menu | "Não cobrar a conta {descrição}" | "Registrar dívida perdoada pelo credor na conta {descrição}" |

Icon `CircleSlash`, `aria-hidden`.

## 2. The dialog (steps 1 and 2)

The pattern is in `patterns-not-charged.md` section 3; this is the screen's use. `Dialog` `sm:max-w-md`.

### Step 1: "Não cobrar esta conta" (approved, 2026-12-17)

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
| Estornar a comissão também? | `reverse_commission` (boolean; provisional name) | **Not drawn and not sent until slice N1d.** The N1c backend has no such field in the request (`deny_unknown_fields`), its preview always answers `commission.present: false`, and a conta with a live commission is refused. When N1d lands: `RadioGroup`, "Não" preselected, drawn only when the preview says the conta has a commission |
| (hidden) | `version` | the conta's `version` read when the dialog opened |

A payable (decided): title "Registrar dívida perdoada pelo credor" (PROPOSED, 2026-12-17: the old title "Dívida perdoada pelo credor" is a noun and no longer matches the action's name in the menu; step 2 keeps "Confira antes de confirmar"), the amount label "Valor perdoado", the motivo label "Motivo", and under the description an `Alert` `info`: "A conta fica fechada neste valor, sem pagamento. A despesa, a categoria e o custo do plantio não mudam." (approved, 2026-12-17).

"Conferir" (pending "Conferindo…") calls `POST /titles/{id}/not-charged/preview` with `{ amount, settled_on, reason, version }`.

### Step 2: "Confira antes de confirmar" (approved, 2026-12-17)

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
| Nenhum saldo bancário muda. Só um dono pode estornar, com    |
| um motivo.                                                   |
|                                                              |
|                       [ Voltar ] [ Confirmar ]               |
+--------------------------------------------------------------+
```

- Source: `NotChargedPreview` (`title.description`, `partner_name`, `issued_on`, `title.amount`, `title.open_amount`, `amount`, `open_after`, `installments[]`, `settled_on`, `reason`). The figures are the API's, not recomputed.
- "Fica em aberto" at R$ 0,00 reads "R$ 0,00 (a conta fica fechada)" (approved, 2026-12-17) so the consequence is a sentence, not only a figure; above 0 it reads "R$ {x}" alone.
- "Confirmar" (`destructive`; pending "Confirmando…") calls `POST /titles/{id}/not-charged` with the same body plus `preview_token`. On 201 the answer carries the conta with its `not_charged` lines: the page uses it and still reads the list again.
- A large amount is shown exactly like a small one: no threshold, no second question (D-13).
- **Slice N1d, not N1c:** the commission question in the wireframes above and the block below are drawn only when N1d exists; until then the preview's `commission` is `{ present: false, ... }` and nothing of it is shown (the step-2 line "A comissão não muda.", approved 2026-12-17, is not drawn either). The fixed line of step 2 is "Nenhum saldo bancário muda. Só um dono pode estornar, com um motivo." ("Nenhum saldo bancário muda." replaces "Nenhuma conta do banco é mexida.", user, 2026-12-17).
- With "Sim" the preview adds the commission block (`commission_reversal`, `broker_debit_proposal`; provisional names, figures from the API; texts in `patterns-not-charged.md` section 3). The broker debit is a **proposal** the preview shows, not something the person edits here; the answer of the register says whether it was created. Illustrative figures only.
- Errors: `patterns-not-charged.md` section 3 (409 `preview_stale` returns to the new preview in this same step).

## 3. The conta's page (`title.md`) changes

### A conta (the block of figures)

| Label | Content | API field |
|---|---|---|
| Total | as today | `amount` |
| Pago (receivable: Recebido) | `Money`, as the API sends it. **Never reduced** by the Não cobrado (user, 2026-12-16): `settled_amount` is money only; no subtraction on the screen | `settled_amount` |
| Não cobrado (a payable: Perdoado pelo credor) | `Money`; the row exists only when `not_charged_amount` is above 0; the value is a link to `#nao-cobrado`. It sits between "Pago" and "Em aberto" | `not_charged_amount` |
| Em aberto | as today | `open_amount` |

The four figures add up: Total = Pago + Não cobrado + Em aberto (the API's own identity: `settled` is money plus the Não cobrado, `open` is what is left). The screen shows them and does not check or compute them. The header badges follow `patterns-not-charged.md` section 5 (status, then the selo, then the mark Vencida when it applies).

### Parcelas

The table splits what closed each parcela. The column "Pago" (receivable: "Recebido") shows the **money** only and a new column "Não cobrado" (payable: "Perdoado") sits right after it. Per parcela, Valor = Pago + Não cobrado + Em aberto.

| Column | Content | Alignment | API field |
|---|---|---|---|
| Recebido/Pago (the column's text, in that order, both kinds; user 2026-12-16) | `Money`, money only | right | `installments[].settled_money` (never `settled`, which is money plus Não cobrado) |
| Não cobrado (Perdoado) | `Money`; "R$ 0,00" when none | right | `installments[].not_charged` |
| Em aberto | as today | right | `installments[].open` |

- **The column "Não cobrado" is drawn only when the conta's `not_charged_amount` is above 0.** A conta without it keeps the table it has today (same columns, no new empty column).
- **Situação of a parcela** (`status` is `open`, `partial` or `settled`; the API has no `not_charged` status per parcela): a parcela with `status` `settled` whose `settled_money` is 0 and `not_charged` is above 0 shows the badge "Não cobrado" (payable: "Perdoado pelo credor"), as the conta's status does (`patterns-not-charged.md` section 5); with money and Não cobrado together it shows "Paga" ("Recebida"). The screen only reads two fields to choose the word; it decides nothing (words approved, 2026-12-17).
- **Footnote under the table**, drawn only when the "Não cobrado" column is: exactly "Recebido/Pago é só dinheiro. Não cobrado e Perdoado pelo credor não são pagamento." (approved by the user, 2026-12-16; the same text for both kinds). The old footnote idea "Pago inclui o Não cobrado" is **not true and is not written**.
- Phone: each parcela block gains the pair "Não cobrado" between "Pago" and "Em aberto", under the same rule.
- "Dar baixa" on a parcela is unchanged; its default amount is `open`.

### Baixas

The "Baixas" table and its blocks **do not list** a Não cobrado: it is not a baixa (no account, no money). `settlements[]` still carries those rows, each with `not_charged: true` (and `offset_purpose` `not_charged`, `creditor_forgave` or `intercompany_not_charged`); the screen **filters out every row with `not_charged: true`** and draws the rest. "Compensado na troca" stays for `offset_purpose` `barter` only. With only Não cobrado rows, the section reads "Nenhuma baixa nesta conta." as for a conta with none. "Remover" counts them (see below), "Dar baixa" does not.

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

- One `NotChargedLine` per entry of `not_charged[]` (`patterns-not-charged.md` section 4). The API sends them **oldest first**; the screen shows them newest first by reading the array backwards (no new sort). Fields: `offset_id`, `purpose`, `amount`, `reason`, `created_by_name`, `settled_on` (the date shown is the typed date; `created_at` is the audit's), `reversed` (`null` when live) with `reversed.by_name`, `reversed.at`, `reversed.reason`.
- **A name that came `null`** (`created_by_name` or `reversed.by_name`: the member is no longer found) never leaves a hole: the name is replaced by the mark "(não é mais membro)" (approved, 2026-12-17; P-100 style; rule in `patterns-not-charged.md` section 4). Live: "Não cobrado: R$ 1.405,00 · Combinado com o dono. · (não é mais membro), 14/12/2026". Reversed, second line: "Estornado por (não é mais membro) em 15/12/2026: Foi lançado na conta errada." The same text is the accessible name's part, so the button "Estornar o Não cobrado de 14/12/2026, R$ 1.405,00" does not change.
- `reversed.at` is a date and time (`DateTime`); the line shows its date only. `reversed.reason` can be `null`: the line then ends after the date ("Estornado por Carlos Lima em 15/12/2026.").
- **Which lines** the screen leaves to other specs: a `purpose` of `intercompany_not_charged` (the pair; `intercompany_settlement_id` is always `null` until `not-charged-pair.md` is built, so such a line has no estorno button yet).
- "Estornar" (`outline`, `sm`; owner only; live lines only) opens the estorno dialog (`patterns-not-charged.md` section 6, which holds its title, description, field, button and toast, receivable and payable; `POST /offsets/{offset_id}/reverse`). A payable's button reads "Estornar a dívida perdoada de {data}, {R$}" as its accessible name.
- A line whose `purpose` is `intercompany_not_charged` goes to the pair estorno (`not-charged-pair.md`). A payable's line (`creditor_forgave`) reads "Perdoado pelo credor: …".
- Phone: blocks as in section 4 of the pattern.

### "Remover" and "Editar" with a live Não cobrado

"Remover" is disabled with the second line "Estorne o Não cobrado antes." (approved; the existing "Estorne as baixas antes." stays when there is a baixa). The origin's own cancel screens show the API's refusal "Estorne o Não cobrado antes." (approved) in their `Alert` (AC-7). A Não cobrado line has no "Editar": it is never edited (AC-6); `PATCH /settlements/{id}` is not called.

### History

"Ver o histórico desta conta" shows two new actions (labels added to `audit/change-records.md`): `finance.title.not_charged` "Não cobrado", `finance.title.not_charged_reverse` "Estorno de Não cobrado". Each entry has the amount, the typed date, the reason (shown to everyone who can see the title, no restricted variant) and, for the estorno, the estorno's reason (`patterns-history.md` 6.27).

## 4. The list (`titles.md`) changes

Checked against the list items (`GET /titles`, the same `TitleData` as the get, without `not_charged[]` and `can_not_charge`): each item carries `status` (`open`, `partial`, `settled` or `not_charged`), `not_charged_amount`, `settled_amount` (money only), `open_amount` and `version`. The list query takes `not_charged=true` and `status`.

| Part | Change |
|---|---|
| Situação column and the phone item | the badges of `patterns-not-charged.md` section 5, from the item's own fields: `status` `not_charged` shows the status "Não cobrado" (payable: "Perdoado pelo credor"; `secondary`, `CircleSlash`) in place of Paga/Recebida; `not_charged_amount` above 0 with any other `status` shows the selo "Não cobrado: R$ {x}" beside Paga/Recebida, Parcial or Em aberto. The mark Vencida follows. In the cell the selo's reason is never shown (the list has no reason) |
| Filter "Não cobrado" | a `Select` "Não cobrado: Todas" with the options "Todas" and "Só com Não cobrado" (`not_charged=true`: the conta has a **live** Não cobrado; one that was estornado does not count), in "Mais filtros" (6.26; until the list migrates, the sixth control of its bar). URL `nao-cobrado=sim`. Chip "Só com Não cobrado" (`secondary` button named "Só com Não cobrado (remover filtro)"). **A payable list** says it in the creditor's words (approved, 2026-12-17): the control "Perdoado pelo credor: Todas", the option "Só com Perdoado pelo credor", the chip the same; the URL stays `nao-cobrado=sim` |
| The default Situação | choosing "Só com Não cobrado" sets "Situação: Todas" (no `status` sent): a conta fully not charged has `status` `not_charged`, which is **neither "Em aberto" nor "Pagas"/"Recebidas"** (`settled` never holds it), so without this it would vanish from both. "Limpar filtros" restores the defaults (Em aberto, no Não cobrado). The user can still pick another Situação afterwards; the combination is honest (for example "Em aberto" plus the filter shows contas partly waived and still open) |
| Column "Não cobrado" (payable: "Perdoado") | only while the filter is on; `Money`, right, `tabular-nums`, `not_charged_amount`; below 1280 px it is a line of the first column ("Não cobrado R$ …", under the "{parceiro} · {categoria}" line) |
| "Pagas" and "Recebidas" | unchanged, and honest: they list `status` `settled` only. A conta closed only by Não cobrado is **not** in them; it is found with the filter or with "Situação: Todas". A conta closed by money plus Não cobrado is in them, with its selo |
| Totals line | unchanged: "Em aberto" and "Vencido" are what is left to settle, and `meta.totals` already leaves waived amounts out (they are no longer open) |
| Row menu | the item "Não cobrar" (section 1) |
| Attention strip | unchanged (a Não cobrado is not overdue) |
| Search box | none for now (user, T-4); the API's `q` is not used |

**Empty with the filter on.** When "Só com Não cobrado" is the **only** change from the defaults (route kind aside; "Situação: Todas" being the one it sets itself) and the answer has no item: `Empty` `CircleSlash`, title "Nenhuma conta com Não cobrado", text "Quando você deixar de cobrar uma conta, ela aparece aqui, com o valor." (approved, 2026-12-17); a payable list: title "Nenhuma conta com Perdoado pelo credor", text "Quando o credor perdoar uma conta, ela aparece aqui, com o valor." (approved, 2026-12-17). With any other filter also changed (parceiro, categoria, origem, vencimento, talhão, another Situação), the generic "Nada encontrado" with "Limpar filtros" stays, because the filter alone might have results. No create button (the action is on a conta, not here). The rest of the lists' states stay.

## 5. States

| State | What the user sees |
|---|---|
| Dialog ready, submitting, errors | `patterns-not-charged.md` section 3 |
| Page loading | as `title.md`; the "Não cobrado" section waits for the conta |
| Conta without any Não cobrado | no section, no row in "A conta", no selo, no column "Não cobrado" in "Parcelas", no footnote |
| A name `null` in a line | "(não é mais membro)" in its place (approved, T-1); never blank, never "—" alone |
| Only reversed lines | the section is drawn (the history stays), the selo and the row in "A conta" are not (`not_charged_amount` is 0) |
| No permission (not the owner) | the menu item, the section's "Estornar" and the filter's helper are not drawn; the section and the selo are still read by everyone who can open the conta |
| Success of the registration | toast "Não cobrado registrado." (a payable: "Dívida perdoada pelo credor registrada."; both approved, 2026-12-17); the status or selo appears; focus on the section heading |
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

1. **Settlements of a Não cobrado.** Resolved in N1c: `settlements[].not_charged` (boolean) and `offset_purpose`; the screen filters on them.
2. **Per parcela.** Resolved in N1c: `installments[].settled_money` and `.not_charged`.
3. **`settled_amount`.** Resolved (ADR 0042 amendment): it is money only and excludes the Não cobrado; the screen does not subtract.
4. **List item.** Resolved in N1c: it carries `version` and `not_charged_amount`. Still absent from the list: `can_not_charge` (only in the get), so the row item is drawn by the screen's rules and the dialog reads the get first.
5. **`status` filter.** Resolved in N1c: `not_charged` is its own `status` value, never inside `settled`; `not_charged=true` is a separate filter. Consequence written in section 4: "Pagas" and "Recebidas" do not hold a conta closed only by Não cobrado.
6. **`not_charged[]`** carries `purpose` and `intercompany_settlement_id`, but the id is always `null` until the pair (N2) is built.
6a. **Names `null`.** `created_by_name` and `reversed.by_name` come `null` when the member is no longer found; the screen writes "(não é mais membro)" (section 3 and `patterns-not-charged.md` section 4).
6b. **`not_charged[]` is oldest first;** the screen reads it backwards.
7. **Commission (Z-5), slice N1d.** Not in N1c: the request has no `reverse_commission`, the preview's `commission.present` is always `false`, and a conta with a live commission is refused (`not_charged_commission_pending`, and `can_not_charge` is `false`).
7a. **(older text, kept for N1d)** The title or its preview needs `has_commission`; the request needs `reverse_commission`; the preview needs `commission_reversal` (amount, broker name) and `broker_debit_proposal` (amount, broker name, present only when the commission was paid). Names are provisional until the ADR amendment (`reverse_commission`) is final; the screen follows the final names.
8. **Assistant.** A preview prepared by the assistant needs a way to open the dialog at step 2 (a link with the preview's reference, or the owner re-running the preview); the Architect decides. The apply is never the assistant's.
9. **No `schema.ts` change by this spec**: the frontend integration task regenerates it from the final `openapi.json`.
