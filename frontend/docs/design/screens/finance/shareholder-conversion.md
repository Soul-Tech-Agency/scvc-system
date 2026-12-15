# Cobrar a dívida de grão do sócio em R$

**Route:** none of its own. A dialog opened from the grain line of the sócio's Position (`shareholder-position.md`, `/financeiro/posicao-de-socios/{partner_id}`) and from the statement header (`shareholder-statement.md`); the estorno from the statement row · **Layout:** App · **Users:** the **owner** only (the clerk and every other member never see the action) · **Permission:** the company's owner; no permission grants it; an integration key or the assistant cannot register it · **Company kinds:** `grain_merchant` only · **Status:** proposed. **The register is switched off in production until P-1 (accountant) and the owner's go; the preview (simulation) works from the first release.**

Rules: SA ("Grain debt converted into R$"); AC-15 to AC-19, AC-30, AC-31, AC-33; ADR 0047 D6 (D6.1 one mechanism, D6.2 routes and token, D6.3 production gates, D6.4 events, D6.6 residues). Contract: `inventory_grain_debt_shareholder_charge_preview` (`POST /grain-debts/shareholder-charge/preview`), `inventory_grain_debt_shareholder_charge` (`POST /grain-debts/shareholder-charge`), `inventory_grain_debt_shareholder_charge_reverse` (`POST /grain-debts/shareholder-charges/{action_id}/reverse`). Patterns: `patterns-not-charged.md` (two steps, “Preencher” then “Conferir”, `preview_token`), `patterns-dialogs.md` (6.4), `inputs-numbers-dates.md`, `period-close-dialogs.md`. Texts: all proposto unless *existente*.

## Purpose

The sócio owes the Cerealista corn in sacas (his negative balance in the stock). The owner turns **the whole open quantity of one product and safra** into R$ at a price per saca: the corn goes from the company's own stock to the sócio, a sale to him is created and settled against his account, and a **debit** of sacas × price enters his statement. It is never partial (a later debt is a new conversion) and never edited: undoing is “Estornar a cobrança”.

The same dialog is the **simulation** the user asked for (H-5): before the register is released, the owner runs the preview with the real debt to see whether the Cerealista's own stock covers it. A preview writes nothing.

```mermaid
flowchart TD
    A["Posição ou extrato: Cobrar em R$ (dono)"] --> B["Etapa 1: preço, data"]
    B -->|"Conferir"| C["POST .../shareholder-charge/preview"]
    C -->|"422"| B
    C -->|"200"| D["Etapa 2: prévia (sacas, valor, estoque, saldo)"]
    D -->|"Voltar"| B
    D -->|"Confirmar (liberado)"| E["POST .../shareholder-charge com preview_token"]
    D -->|"Confirmar (ainda não liberado)"| X["422 shareholder_conversion_unavailable: continua simulação"]
    E -->|"201"| F["Toast; dívida some da Posição; débito no extrato"]
    E -->|"409 preview_stale / grain_debt_changed"| D
    F --> G["Estornar a cobrança (dono): motivo >= 10"]
    G -->|"POST .../charges/{action_id}/reverse"| H["Dívida volta; linha Estorno no extrato"]
    B -.->|"Não cobrar esta dívida"| N["Dialog do Não cobrar (#127, grain-debt-actions.md)"]
```

## 1. Where the action is

| Screen | Where | Visible when |
|---|---|---|
| Position, a grain line (`shareholder-position.md`, “Grão devido”) | at the end of the line, after “Alterar preço”: **“Cobrar em R$”** (`outline`, `sm`; accessible name “Cobrar em R$ o Milho safrinha 2026 de {nome}”) and, beside it, the link-button **“Não cobrar”** | owner; the line is **grain** (not a residue) with an open quantity above 0; the sócio is a **current** sócio |
| Statement header (`shareholder-statement.md`) | the same buttons on each “Grão devido” line | same |
| A residue (quirera) line | no “Cobrar em R$”. Text: “Devida em grão, nunca em R$.” (AC-33); only “Não cobrar” (the waiver of #127, from the company's own residue stock, when it exists) | owner |
| A former sócio | buttons disabled, second line “Só um sócio cadastrado nas configurações tem conta corrente.” *(existente)* | owner |
| Anyone else | not drawn, no explanation | — |

**“Não cobrar” of AC-31** is the waiver of that grain debt (ADR 0046 D3.4, a loss of the company), **not a new mechanism**. Its dialog belongs to #127 (`grain-debt-actions.md` of the inventory module, another branch, not read by this spec): this screen only opens it for the same debt. In step 1 of this dialog the footer has the link-button **“Não cobrar esta dívida”** that closes this dialog and opens that one. If that spec is not merged when this is built, the link is not drawn and AC-31 waits (question 2).

## 2. The dialog: two steps in one

A `Dialog` (fields), `sm:max-w-md` (`sm:max-w-lg` in step 2), the “two steps in one dialog” rule of 6.4: step 2 needs the server's preview of step 1. The preview is the API's, never computed by the screen, because it carries the `preview_token` that makes “Confirmar” write exactly what was shown.

### Step 1: “Cobrar a dívida de grão em R$”

```
+--------------------------------------------------------------+
| Cobrar a dívida de grão em R$                           [x]  |
| Marco Antônio Martins Ramos · Milho safrinha 2026            |
| Dívida: 3.006,35 sc (180.381,0 kg). Cobra tudo, nunca parte. |
|                                                              |
| Preço por saca *                                             |
| R$ [ 60,00 ] por saca                                        |
| Preço de referência de 11/12/2026, definido por Luan.        |
|                                                              |
| Data da cobrança *                                           |
| [ 20/01/2026 ] [cal]                              [ Hoje ]   |
|                                                              |
| [ Não cobrar esta dívida ]       [ Cancelar ] [ Conferir ]   |
+--------------------------------------------------------------+
```

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| (context) | product, safra, sócio and the debt in sacas (`Quantity`, 2 decimals) and kilos, read-only; the quantity is **never typed**: it is always the whole open quantity | — | `quantity_grams` of the line | — | `owner_id`, `product_id`, `harvest_id` (null: “sem safra”), `expected_open_quantity` (grams, from the line the screen read) |
| Preço por saca | `MoneyInput` with the addon “por saca” (7.1); capped as every money input | yes | the sócio's **reference price** for the product when there is one (AC-15); **empty otherwise**: no price ever comes from code | “Informe um valor.” · “Informe um valor maior que zero.” · “Informe um valor de até R$ 100.000.000.000,00.” | `price_per_sack` (cents) |
| Data da cobrança | `DateInput` + “Hoje”; max today (Brasília); the month must be open | yes | today | “Informe a data.” · “A data não pode ser depois de hoje.” | `occurred_on` |

- Helper under the price when prefilled: “Preço de referência de {dd/MM/yyyy}, definido por {nome}. Pode mudar aqui: só vale para esta cobrança.” (the stored reference price does not change here). Without one: “Digite o preço. Não há preço de referência para este produto.”
- “Conferir” (pending “Conferindo…”) calls `POST /grain-debts/shareholder-charge/preview` with `{ owner_id, product_id, harvest_id, price_per_sack, occurred_on, expected_open_quantity }`. Initial focus: “Preço por saca”.

### Step 2: “Confira antes de confirmar”

```
+--------------------------------------------------------------+
| Confira antes de confirmar                              [x]  |
| Marco Antônio Martins Ramos · Milho safrinha 2026            |
|                                                              |
|   Débito na conta corrente                                   |
|   R$ 180.381,00                                              |
|                                                              |
| Dívida de grão       3.006,35 sc                             |
| Preço por saca       R$ 60,00                                |
| Valor                R$ 180.381,00                           |
| Data                 20/01/2026                              |
| Estoque próprio de Milho safrinha 2026                       |
|   hoje 4.120,00 sc  ->  depois 1.113,65 sc                   |
| Conta corrente de Marco                                      |
|   hoje: A favor da empresa R$ 10.000,00                      |
|   depois: A favor da empresa R$ 190.381,00                   |
|                                                              |
| (i) A cobrança tira o milho do estoque da Cerealista e passa |
|     para o sócio, como uma venda a ele. A dívida de grão     |
|     fecha. Só o dono pode estornar, com um motivo.           |
|                                                              |
| Prévia válida até 14:32.                                     |
|                                                              |
|                       [ Voltar ] [ Confirmar ]               |
+--------------------------------------------------------------+
```

Figures are illustrative; the real ones are the API's (`ShareholderChargePreview`: `open_quantity`, `price_per_sack`, `value`, `own_balance_before/after`, `own_stock_sufficient`, `ledger_balance_before/after`, `expires_at`). The screen computes nothing: `value` is the API's `round_half_up(quantity × price / 60.000)` (AC-17).

- The display figure (`text-2xl`, tabular, with “R$” and the words “Débito na conta corrente” beside it) is the one number the eye must find. The balance lines are in words (“A favor da empresa”, “A favor de {nome}”, “Zerado”), never signed, never red.
- Step 2 is announced by a visually hidden polite text, “Etapa 2 de 2”; focus goes to **“Voltar”** (the safe control). “Confirmar” is never the focus on arrival. `Enter` there goes back.
- “Prévia válida até {HH:mm}” from `expires_at` (15 minutes); the token lives only in memory, never in the URL, a draft or a log. After it expires, “Confirmar” answers 409 `preview_stale` (below).
- **Open items (D4.5):** when the sócio has items “A lançar”, a muted line under the balances: “Este sócio tem {n} item a lançar. Eles não entram no saldo mostrado.” (the preview flags `pending_items: n`; singular “1 item”).
- **Own stock short** (`own_stock_sufficient` false): an `Alert` `warning` above the figures, title “O estoque próprio não cobre esta cobrança”, text “A Cerealista tem {x} sc de {produto} {safra} e a dívida é de {y} sc. A cobrança não poderá ser confirmada.” and **“Confirmar” is disabled**. This is exactly what the simulation (H-5) is for: if it happens with the real debt, the rule goes back to the user; **the screen never offers a workaround** (no partial quantity, no override).
- **Not yet released** (the app setting is off, P-1): when the preview says so (`conversion_enabled: false`, gap 1) or when “Confirmar” answers 422 `shareholder_conversion_unavailable`, the step stays as a **simulation**: an `Alert` `info`, title “Simulação”, text “A cobrança da dívida de sócio em R$ ainda não está liberada. Esta prévia não lançou nada.” (API text: “A cobrança da dívida de sócio em R$ ainda não está liberada.”); “Confirmar” is replaced by “Fechar”. Nothing is posted and nothing changes on the Position.
- “Confirmar” (`destructive`; pending “Confirmando…”; fields, buttons, Esc and X blocked) calls `POST /grain-debts/shareholder-charge` with the same body plus `preview_token`. **201:** the dialog closes; toast “Dívida de grão cobrada em R$.” (no figures, no names); the Position, the statement, the stock balances and the sale are read again; focus goes to the statement's new line, or to the page heading.

### Errors (the dialog stays open and keeps what was typed)

| Answer | Where | Text |
|---|---|---|
| 422 `invalid` on `price_per_sack`, `occurred_on` | under the field, step 1 (a preview error in step 2 sends the person back to step 1 with the message) | the API's message |
| 422 `period_closed` | under “Data da cobrança”, with the link “Ver o fechamento de {mm/aaaa}” | “O mês {mm/aaaa} está fechado. Lance com uma data de um mês aberto.” (API) |
| 409 `grain_debt_changed` | `Alert` warning, button “Conferir de novo” (reads the debt and returns to step 1 with the new quantity) | “A dívida de grão mudou desde a prévia. Confira e confirme de novo.” *(existente, AC-16)* |
| 409 `preview_stale` | `Alert` warning, button “Gerar a prévia de novo” (asks the preview again and shows step 2 anew; nothing was written) | “Os valores mudaram desde a prévia. Gere a prévia de novo.” (API) |
| 422 `insufficient_stock` | `Alert` destructive; “Confirmar” disabled | the API's message (the case of the warning above) |
| 422 `residue_debt_grain_only` | `Alert` | “A quirera é cobrada em grão, nunca em dinheiro.” (API) |
| 422 `grain_debt_charge_not_grain` | `Alert` | the API's message |
| 422 `not_a_shareholder` | `Alert`; the sócios are read again | “Só um sócio cadastrado nas configurações tem conta corrente.” *(existente)* |
| 422 `shareholder_conversion_unavailable` | the “Simulação” `Alert` above | “A cobrança da dívida de sócio em R$ ainda não está liberada.” |
| 403 | `Alert`; permissions refreshed; the buttons disappear | “Só o dono da companhia pode cobrar a dívida de grão em R$.” |
| 404 | closes; toast “Esta dívida não existe mais.”; the Position is read again | — |
| Network | `Alert` | “Sem conexão com o servidor. Confira a internet e tente de novo.” |

## 3. Estornar a cobrança

A cobrança appears in the statement as the entry “Dívida de grão cobrada” (débito). Its row menu does **not** use the ledger's “Estornar” (the API refuses it: “Estorne pela operação de origem: a cobrança da dívida de grão.”). For the owner the row shows the item **“Estornar a cobrança”** (`Undo2`); for anyone else the item is disabled with that text. It opens a `Dialog`, `sm:max-w-md`:

```
+--------------------------------------------------------------+
| Estornar a cobrança da dívida de grão?                  [x]  |
| Milho safrinha 2026 · 3.006,35 sc · R$ 180.381,00            |
|                                                              |
| O milho volta para o estoque da Cerealista e a dívida de     |
| grão volta a ficar aberta, em sacas. O débito fica no extrato|
| como Estornado e a conta a receber da venda fica Estornado.  |
|                                                              |
| Motivo do estorno *                                          |
| [                                                          ] |
| Obrigatório, pelo menos 10 caracteres.              0/200    |
|                                                              |
|                  [ Cancelar ] [ Estornar ]                   |
+--------------------------------------------------------------+
```

- Field: **Motivo do estorno** (`Textarea` as the other estornos: 10 to 200, one paragraph, trimmed, counter; “Escreva o motivo do estorno (pelo menos 10 caracteres).” *(existente)* · “Use no máximo 200 caracteres.”; API `reason`). Confirm “Estornar” (`destructive`; pending “Estornando…”): `POST /grain-debts/shareholder-charges/{action_id}/reverse` `{ reason }`. **200:** closes; toast “Cobrança estornada.”; the statement, the Position and the stock are read again; focus to the original row's menu button.
- The generic movement estorno of the stock refuses this movement (`movement_not_reversible`, “use a rota da dívida de grão”): the stock screen shows its disabled item with the text “Estorne pela cobrança da dívida de grão, na conta corrente do sócio.” (a change for the inventory owner).
- A closed month: the API keeps the offset and the receivable as they were, posts the estorno in the first open month, and the sale shows in the worklist of the inventory; the dialog's success toast is the same, and the statement line carries the API's text “mês fechado: lançado em {dd/MM/yyyy}”.

| Answer | Where | Text |
|---|---|---|
| 422 `grain_debt_charge_has_settlements` | `Alert` destructive | the API's message; suggested text “Esta cobrança já teve outro pagamento. Estorne os pagamentos antes.” |
| 422 `movement_not_reversible` (already reversed) | `Alert`; the page is read again | “Esta cobrança já foi estornada.” |
| 403 | `Alert` | “Só o dono da companhia pode estornar a cobrança.” |
| 404 | closes; toast “Esta cobrança não existe mais.” | — |
| 422 `invalid` (reason) | under the field | the API's message |
| Network | `Alert` | “Sem conexão com o servidor. Confira a internet e tente de novo.” |

## 4. States

| State | What the user sees |
|---|---|
| The Position line before the release | “Cobrar em R$” is drawn for the owner and opens the dialog; step 2 is the “Simulação”; nothing changes after it |
| After the release | step 2 has “Confirmar”; on success the grain line leaves the Position (the debt is closed) and the statement gains the débito |
| Quirera | no button for R$ (text above) |
| Preview loading | “Conferindo…” on the button; the figures from step 1 stay |
| No permission | the buttons are not drawn |
| A farm | not available |

## 5. Responsive and accessibility

- 360 px: full-width dialog with 16 px margins; footer stacked with “Conferir”/“Confirmar” on top and “Não cobrar esta dívida” as a full-width `outline` under them; step 2's `dl` stacks (label over value), the display figure stays on one line (`R$ 180.381,00`, `text-2xl`; a value too large follows 7.12).
- `role="dialog"` named by the title, described by the context line; step 2's `dl` is inside the described region; alerts are `role="alert"` (the “Simulação” `Alert` is `role="status"`); focus on arrival: step 1 “Preço por saca”, step 2 “Voltar”; on return to step 1 the changed field. The destructive colour of “Confirmar” and “Estornar” always comes with the word; the stock and balance lines are words and numbers, never colour.

## Acceptance criteria covered

AC-15 (preview with the confirmed sacas, one product and safra, the whole balance, price prefilled with the reference, value, resulting balance, “Não cobrar” offered; nothing is written until confirmed), AC-16 (one confirmation; 409 with the AC text when the debt changed), AC-17 (the API's rounded value is shown, never the illustration), AC-18 (estorno with a reason; a new price is a new conversion; never edited), AC-19 (the simulation before P-1; if the stock is short, the rule goes back to the user and nothing is posted), AC-31 (“Não cobrar” of the debt, with its own dialog), AC-33 (quirera never in R$), AC-30 (the waiver is #127's dialog), AC-9 (audited by the API).

## Contract gaps and questions

1. **`conversion_enabled`** on `ShareholderChargePreview` (boolean, from the app setting) so step 2 shows “Simulação” and disables “Confirmar” **before** the click, instead of relying on the 422. The fallback is the 422 above.
2. **#127's “Não cobrar” dialog** is not in the inputs of this spec. **Q-UX-7 (usuário/Maestro):** is `grain-debt-actions.md` going to carry the waiver of a sócio's debt with the whole open quantity? **Recomendado:** sim; esta tela só abre aquele diálogo.
3. **`grain_debt_action_id`** in the statement entry's `origin` (see `shareholder-statement.md`, gap 3) for “Estornar a cobrança”.
4. **Q-UX-8 (usuário): texto do botão.** Recomendado “Cobrar em R$” (as the spec's AC-15). Alternativa: “Converter em R$”.
5. **Q-UX-9 (usuário): o aviso quando o estoque próprio não cobre.** Recomendado: o aviso acima, sem alternativa na tela, porque a regra volta ao usuário (H-5). Alternativa: permitir confirmar com aviso (muda a regra: só o usuário decide).
