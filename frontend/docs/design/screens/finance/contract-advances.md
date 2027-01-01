# Adiantamentos em um contrato (N9)

**Routes:** no new route. A block and dialogs on `/comercial/contratos/{id}`, a mark on the contracts list, additions to the conta's page, its baixa dialog, the purchase and sale pages, the lançamentos list, the sócio's position and the cash forecast · **Layout:** App · **Users:** office clerk (registers, links, deducts), owner (same, and decides) · **Company kinds:** grain merchant (purchase and sale contracts), farm (sale contracts only)

Feature: `docs/product/features/contract-advances.md` (its 2026-12-30 decisions are final). Patterns: `patterns-dialogs.md` (6.4, 6.5), `patterns-states.md`, `patterns-finance.md` (6.16), `patterns-pickers.md` (6.12), `patterns-period-close.md`, `inputs-numbers-dates.md`. Screens extended: `screens/finance/contract.md`, `contracts.md`, `title.md`, `settlement-dialog.md`, `purchase.md`, `sale.md`, `transactions.md`, `shareholder-position.md`, `cash-forecast.md`.

**Base copy and staleness.** Checked against the `r-compra` copy of the design docs and `features/finance`. Newer working copies (`socio-safra/w`) already have the "Comprovante da devolução", the "Deixar como crédito do cliente" choice and the customer credit notice on the conta, which `r-compra` lacks. The close dialog in both copies still says "O contrato fecha sem cobrar essa diferença", although `title.md` already names the origin `contract_shortfall`. The sócio's position may also have changed (SOC-12 moved it to `/parceiros/{partner_id}/posicao`; "Pago em nome do sócio" was removed from the conta). `frontend-dev` checks `main` before building.

The API names are the ones built. The Architect's names win; the screen shows the API's error message as it comes.

**Built: slices 3 and 4** (sections 1, 2, 3, 4, 9 and 10, and the contract's removal); **the first part of slice 6** (sections 5 and 6, except the ticket's undo); **slice 7** (section 11); **slice 8** (sections 7 and 8); **slice 9** (sections 5 and 6 on the fixations' bills); **and slice 10** (section 12). The wireframes show the buttons of every slice; only those of a built slice are drawn.

**Switch:** "Registrar adiantamento", "Ligar lançamento que já existe" and everything of "Abater adiantamento" (the dialog, its buttons, the notice, the warning in "Dar baixa"), "Registrar devolução" and the strip of section 9 are offered only while `CONTRACT_ADVANCES_OFFERED` (`src/features/finance/lib/contract-advances.ts`) is `true`. It goes on in the same release as the server's `CONTRACT_ADVANCE_ACTIVE`. While it is off, the block shows only on a contract that already has an advance, with its "Estornar" or "Desligar do contrato", and the "Estornar" of a return, which the server accepts either way; a deduction that exists keeps its row and its "Desfazer abatimento".

## Slices

| Slice | Screen part (section) |
|---|---|
| 1, 2 | none (API). The design assumes slice 2 returns the block's data |
| 3 | 1 block, 2 "Registrar adiantamento", 3 "Estornar", 9 list mark, 10 lançamentos hint, contract removal |
| 4 | 4 "Ligar lançamento que já existe", "Desligar do contrato" |
| 5, 6 | 5 deduct dialog, 6 bill page and baixa dialog, loads' columns, undo, refusals |
| 7 | 11 sócio's position |
| 8 | 7 "Registrar devolução" and its undo, 8 closing |
| 9 | 5 and 6 on sale fixations' bills |
| 10 | 12 cash forecast |

Do not draw a button before its slice is live.

```mermaid
flowchart TD
    A["Contrato: Registrar adiantamento / Ligar lançamento"] --> B["Saldo a abater"]
    C["Carga ganha conta, com a pessoa na tela"] --> D["Dialog Abater adiantamento"]
    C2["Preço pela lousa, tarefa, assistente ou chave"] --> E["Só o botão no contrato e na conta"]
    E --> D
    B --> D
    D -->|"Abater"| F["Conta menor; saldo menor; banco não muda"]
    D -->|"Agora não"| E
    F -->|"Desfazer abatimento"| B
    B -->|"Registrar devolução"| G["Dinheiro volta; saldo menor"]
    B -->|"Estornar / Desligar do contrato"| H["Fica no histórico como Estornado"]
```

## 1. The block "Adiantamentos" on the contract (slice 3)

**Purpose:** say at a glance what was advanced, used, returned and is left.

**Position:** `h2` section. When the contract has any advance (live or reversed), it comes right after the notices, before "O contrato". With none, after "Andamento".

**Visible:** only with `contract:read` and `title:read` (otherwise not drawn at all, no line, no figure; AC-12). While the switch is off, only on a contract that has an advance.

```
Adiantamentos                [ Registrar adiantamento ] [ Ligar lançamento que já existe ]

  Pago adiantado     Abatido           Devolvido        Saldo a abater
  R$ 50.000,00       R$ 42.000,00      R$ 3.000,00      R$ 5.000,00
                                        [ Abater adiantamento ] [ Registrar devolução ]

  [ ] Mostrar estornados

  05/02/2027 · R$ 30.000,00 · Banco Exemplo          Saldo R$ 0,00
  Registrado por Ana Exemplo · "Sinal da safra"                          [ Estornar ]
     08/02/2027  Abatido R$ 30.000,00  Carga de 05/02/2027  Ver a conta  [ Desfazer ]

  10/02/2027 · R$ 20.000,00 · Banco Exemplo          Saldo R$ 5.000,00
  [Lançamento já existente] · Registrado por Ana Exemplo      [ Desligar do contrato ]
     12/02/2027  Abatido R$ 12.000,00  Carga de 11/02/2027  Ver a conta  [ Desfazer ]
     20/02/2027  Devolvido R$ 3.000,00  Banco Exemplo                    [ Estornar ]
```

- First figure: "Pago adiantado" (purchase) or "Recebido adiantado" (sale). "Devolvido" is drawn only when above zero.
- "Saldo a abater" is the largest figure. All are `Money`, `tabular-nums`, computed by the API.
- Closed contract with a balance: the fourth label is "Saldo do produtor" or "Saldo do comprador", with a second line "O produtor precisa devolver este valor." or "A devolver ao comprador." (question 2).
- Advances are listed oldest first (the order they are used). Each is a `li` with its movements as a nested list, not a nested table.
- "Registrado por {nome}", then the note in quotes. Someone who left the company is "(não é mais membro)", also in a reversed row.

**Components:** `section`, `dl`/`LabeledValue`, `Money`, `Badge`, `Button`, `Checkbox` ("Mostrar estornados"), `Alert`, `Skeleton`, `Dialog`, `ConfirmDialog`. Local to `features/finance`: `ContractAdvancesSection`.

| Shown | API field (`advances` in `GET /contracts/{id}`, absent without `title:read`) |
|---|---|
| Figures | `advanced`, `deducted`, `returned`, `balance` |
| Advance line | `items[].paid_on`, `.amount`, `.account_name` (only with `account:read`; otherwise omitted), `.balance`, `.created_by_name`, `.notes`, `.linked` |
| Deduction | `items[].moves[]` of `kind` `deduction`: `.id`, `.moved_on`, `.amount`, `.title_id` ("Ver a conta"); `.load_on` ("Carga de {data}"), `.offset_id` ("Desfazer") |
| Devolução | `items[].moves[]` of `kind` `return`: `.id`, `.moved_on`, `.amount`, `.account_name` |
| Reversed (any of the three) | `.reversal.at`, `.reversal.by_name`, `.reversal.reason` |

A reversed row, shown only with "Mostrar estornados", keeps its values struck through **and** carries the `Badge` "Estornado" with "por {nome} em {data}. Motivo: {motivo}". It has no buttons and counts in no figure.

| Button | Shown when |
|---|---|
| Registrar adiantamento | open contract, `settlement:create`, `account:read` |
| Ligar lançamento que já existe | open contract, `settlement:create`, `transaction:read` (slice 4) |
| Abater adiantamento | balance above 0 and `open_titles` not empty; beside the other buttons of the header, `settlement:create` (also on a closed contract) |
| Desfazer (a deduction) | `settlement:delete`; a live one, also with the switch off. Its dialog names the whole deduction, which may come from several advances |
| Registrar devolução | balance above 0, `settlement:create`, `account:read` (open or closed; slice 8) |
| Estornar / Desligar do contrato | `settlement:delete`; open or closed contract. A linked advance has only "Desligar do contrato" |

| State | What the person sees |
|---|---|
| Loading | the page's own skeleton: the block comes in the contract's answer |
| Empty | "Nenhum adiantamento neste contrato." and "Registrar adiantamento" (no button on a closed contract) |
| Error | the contract is on screen and reading it again failed: `Alert` destructive "Não foi possível carregar os adiantamentos." with "Tentar de novo" in place of the figures and rows; the rest of the page works |
| Only reversed ones | the empty line and the checkbox, no figure |
| Reading again, after an action or by itself | old figures at `opacity-60`, `aria-busy` |

**Also on the contract page** (header menu and notices): with a live advance, "Remover" in "Mais ações" says to undo it first, with "Ir para Adiantamentos" (AC-34; `contract-by-mistake.md`).

## 2. Dialog "Registrar adiantamento" (slice 3)

`Dialog` `sm:max-w-lg`, built like the baixa dialog.

```
+----------------------------------------------------------+
| Registrar adiantamento                              [x]  |
| Contrato de compra 012/2027 · Produtor Exemplo           |
| Valor                          Data                      |
| [ R$ 0,00          ]           [ 05/02/2027 ] [cal]      |
| Pago com a conta                                         |
| [ Banco Exemplo                                      v ] |
| Observação (opcional)                                    |
| [                                                      ] |
| Sai da conta Banco Exemplo: R$ 20.000,00                 |
|                    [ Cancelar ] [ Registrar adiantamento ]|
+----------------------------------------------------------+
```

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Valor | `MoneyInput` | yes | empty | "Informe o valor." · "Informe um valor maior que zero." | `amount` |
| Data | `DateInput` | yes | today | "Informe a data." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser depois de hoje." · the API's "A data não pode ser antes da abertura da conta (dd/mm/aaaa)." | `paid_on` |
| Pago com a conta (sale: Recebido na conta) | `AccountSelect`, own bank and cash only (no card, no other company) | yes | the only account, else empty | "Escolha a conta." | `account_id` |
| Observação (opcional) | `Textarea`, no limit shown (10.000 at most); a line break becomes a space, because the API refuses it | no | empty | "Use no máximo 10.000 caracteres." | `notes` |

- Effect line (`role="status"`): "Sai da conta {conta}: R$ …" or "Entra na conta {conta}: R$ …".
- Contract a fixar with sacas still without a price: under "Valor", "Contrato sem preço definido: confira o valor."
- Submit: `POST /contracts/{id}/advances` with `Idempotency-Key`; "Sending again" as in `settlement-dialog.md` (AC-7). Pending "Registrando…", dialog locked.
- **Above the contract (warning, never a refusal; AC-5):** the API answers `advance_above_contract`. A second confirmation (the existing `useOverContractConfirm`): title "Adiantamento acima do contrato", text "Este adiantamento passa em R$ 10.000,00 o que falta do contrato. Confirme para registrar assim.", buttons "Cancelar" and "Registrar assim". Confirming sends the same values with `confirm_above_contract: true`; cancelling returns to the form with everything typed.
- Success: toast "Adiantamento registrado."; block, list and balances reload; focus on the heading "Adiantamentos".

| Error | Where |
|---|---|
| 422 `invalid` | under the field |
| 422 `period_closed` | under "Data", API's message (the month of the account or of the company) |
| 422 `card_has_bills` | under the account |
| 422 `contract_closed`, or 404 of the contract | the form gives way to an `Alert` with the API's message and "Fechar"; the contract reloads |
| 409 `conflict` | `Alert` with "Atualizar"; typed values stay |
| 403, 422 `contract_advance_unavailable` | `Alert`; on a 403 the permissions are refreshed |
| 404 of the account (the contract, read again, is still there) | field cleared, "Esta conta não está disponível para esta companhia."; no other account is chosen by itself |
| No answer | the "Não recebemos a resposta do servidor…" `Alert` of the baixa dialog |
| Without `account:read` | the button is not drawn |

## 3. Estornar um adiantamento (slice 3)

`ConfirmDialog` `simple`, destructive, required `reason` "Motivo do estorno", with "Obrigatório, pelo menos 10 caracteres." under it ("Escreva o motivo do estorno (pelo menos 10 caracteres)." when empty), focus on "Cancelar".

- Title "Estornar o adiantamento de R$ 20.000,00?"; text "O lançamento de 05/02/2027 sai da conta Banco Exemplo. O adiantamento fica no histórico como Estornado." Buttons "Cancelar", "Estornar adiantamento"; pending "Estornando…".
- With a live deduction or devolução: the button is `aria-disabled` with the line under it "Desfaça os abatimentos e as devoluções deste adiantamento antes." The API's 422 shows the same in the dialog if it happens meanwhile.
- `period_closed`: the API's message in the dialog. 404 or already reversed: toast "Esse adiantamento já foi estornado.", reload. 409: `Alert` with "Atualizar".
- `POST /contract-advances/{id}/reverse` `{ reason }`. Success: toast "Adiantamento estornado."; focus on the heading "Adiantamentos".
- No comprovante is asked: the spec leaves documents out.

## 4. Ligar um lançamento que já existe (slice 4)

`Dialog` `sm:max-w-lg`. One entry at a time, whole amount.

```
+----------------------------------------------------------+
| Ligar lançamento que já existe                      [x]  |
| Contrato de compra 012/2027 · Produtor Exemplo           |
| O dinheiro já saiu da conta. Ligar não mexe no banco.    |
| Buscar [ descrição ou valor                            ] |
| ( ) 10/01/2027  Adiantamento safra     R$ 20.000,00      |
|     Banco Exemplo · Compra de grão                       |
| ( ) 04/01/2027  Pix Produtor           R$  5.000,00      |
|     Banco Exemplo · Compra de grão                       |
| Confira se o lançamento é deste produtor: ele não tem    |
| o nome do parceiro.                                      |
|                        [ Cancelar ] [ Ligar ao contrato ]|
+----------------------------------------------------------+
```

| Label | Type | Required | Default | Message | API field |
|---|---|---|---|---|---|
| Buscar por descrição ou valor | `SearchInput` | no | empty | — | `search` |
| Lançamento | `RadioGroup`, 20 per page, newest first, "Carregar mais" | yes | none | "Escolha o lançamento." | `transaction_id` |

- List: `GET /contracts/{id}/advances/linkable-transactions`: only hand-typed, not removed, not linked, going out (sale: coming in). The screen filters nothing itself.
- Each option: "10/01/2027 · R$ 20.000,00 · Adiantamento safra", with the account (only with `account:read`) and the category under it. The list scrolls by itself, so the chosen one is repeated above the buttons: "Lançamento escolhido: 10/01/2027, R$ 20.000,00". It stays there when the list, read again, no longer brings the chosen one. The count for screen readers is "20 de 45 lançamentos carregados". When "Carregar mais" fails, the focus goes to "Tentar de novo". A new search clears the choice; without a list "Ligar ao contrato" is disabled.
- Submit: `POST /contracts/{id}/advances/link` `{ transaction_id }` with `Idempotency-Key`. Above the contract: the same confirmation as in section 2, with "Ligar assim". Success: toast "Lançamento ligado ao contrato."
- Sale text: "O dinheiro já entrou na conta…" and "…é deste comprador".
- A closed month is accepted (AC-56); nothing about it is said.

| State | Text |
|---|---|
| Loading | 4 skeleton rows |
| Empty | "Nenhum lançamento para ligar. Só aparecem os digitados à mão, que ainda não estão ligados a um contrato." |
| Empty search | "Nenhum lançamento encontrado." |
| Error | "Não foi possível carregar os lançamentos." with "Tentar de novo" |
| `transaction_not_linkable`, `conflict`, or 404 of the entry | API's message in the form's `Alert`, list reloads, choice cleared |
| `contract_closed`, or 404 of the contract | as in section 2: the message and "Fechar" |
| 403, `contract_advance_unavailable`, no answer | as in section 2; the choice stays |

**Desligar do contrato** (only for a linked advance, replaces "Estornar"): `ConfirmDialog` with required reason "Motivo". Title "Desligar o lançamento de R$ 20.000,00 deste contrato?", text "O lançamento de 10/01/2027 continua na conta Banco Exemplo e pode ser ligado de novo. O banco não muda." (the account only with `account:read`). Confirm "Desligar do contrato"; pending "Desligando…"; success "Lançamento desligado do contrato." Same refusal as section 3 with a live deduction or devolução. `POST /contract-advances/{id}/reverse`.

## 5. Abater adiantamento (slices 6 and 9)

One `Dialog`, used everywhere (`deduct-advance-dialog.tsx`). It reads `GET /titles/{id}` each time it opens: `contract_advance` is the proposal (`balance`, `available`, `tax_withheld`, and `items`, the oldest first) and `open_amount` what is missing.

**Opens by itself**, once, only for the person who just created the bill on screen: after "Registrar compra" (on the purchase page, when the bill appears), after "Definir preço" or "Definir comprador e preço", and after "Registrar fixação" (slice 9). It needs `settlement:create`, `contract:read`, `title:read`. The purchases and sales lists ask too, after their "Definir preço"; the contracts list, after "Registrar fixação"; "Dividir entre contratos" asks on the sale's page. A purchase whose bill the stock still has to allow waits for it on the page (`lib/advance-offers.ts`). A price from the lousa, a job, the assistant or a key opens nothing: the buttons wait (AC-20). A load split across contracts asks once per bill with balance, one after the other, the contract in the description. Closing it leaves everything right.

**Opens by button** "Abater adiantamento": contract block, bill page, purchase and sale pages ("No financeiro"), and the warning in "Dar baixa".

```
+----------------------------------------------------------+
| Abater adiantamento                                 [x]  |
| Compra de Soja em 10/02/2027 · contrato 012/2027         |
| Saldo do adiantamento        R$ 20.000,00                |
| Falta pagar nesta conta      R$ 48.000,00                |
| Valor a abater                                           |
| [ R$ 20.000,00 ]                                         |
| Abater R$ 20.000,00 do adiantamento? Ficam R$ 28.000,00  |
| a pagar.                                                 |
|                             [ Agora não ] [ Abater ]     |
+----------------------------------------------------------+
```

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Conta (only from the contract block, with more than one open bill) | `Select` "Carga de {data} · vence {data} · falta {valor}" | yes | earliest due (`open_titles[0]`), so it is never empty | none | `title_id` |
| Valor a abater | `MoneyInput`, value selected on focus | yes | the API's proposal (the most that fits) | "Informe um valor maior que zero." · "O valor passa do saldo do adiantamento." · "O valor passa do que falta nesta conta." | `amount` |

- The question line is `role="status"` and follows the typed amount. Sale: "a receber". When nothing is left: "Abater R$ 39.000,00 do adiantamento? A conta fica quitada." With balance left over, a second line "Sobram R$ 21.000,00 de adiantamento."
- Purchase with withheld tax: under "Falta pagar", "Já sem o imposto retido. O imposto não muda."
- The person never picks which advance: oldest first (AC-17). With more than one used, a line "Sai do adiantamento de 05/02/2027 (R$ 20.000,00) e de 10/02/2027 (R$ 10.000,00)." (worked out from `items` for the typed amount).
- No date field: it is today.
- No bank account and no comprovante.
- Opened by a button, the initial focus is on "Valor a abater" and Enter submits "Abater". Opened by itself, it is on the dialog's title, for each bill, so Enter deducts nothing until the person goes to the form. "Agora não", Esc and X store nothing.
- `POST /titles/{id}/advance-deductions` `{ amount, version }` with `Idempotency-Key`. After a lost answer the same dialog sends the same amount, version and key, so nothing is deducted twice; opened again, it reads the bill again and the usual "Registrar outro" question answers an earlier send. Pending "Abatendo…". Success: toast "Abatido do adiantamento."

| State | What the person sees |
|---|---|
| Loading the proposal | skeleton; "Abater" disabled |
| Nothing fits anymore | "Não há o que abater: o saldo ou a conta mudou." and "Fechar" |
| Error loading | "Não foi possível carregar o adiantamento." with "Tentar de novo" (opened by itself: the dialog stays with this, never blocks the page after closing) |
| 409 `conflict` (two people, AC-24) | `Alert`: "O saldo ou a conta mudou: outra pessoa mexeu agora. Nada foi abatido. Atualize e confira." with "Atualizar", which reads a new proposal |
| Bill reversed or to be paid back to someone else (AC-25) | the button is not drawn; if it happens meanwhile, the API's message |
| Contract of another bill (AC-22) | API's message |

## 6. The bill, the loads and the baixa dialog (slices 6 and 9)

**Conta page (`title.md`)**

- "A conta": row "Abatido do adiantamento: R$ 20.000,00" (`advance_amount`, only above 0), between "Pago" and "Em aberto"; "Pago" leaves it out. "Ver o contrato" beside it only while the bill still has something to deduct: the answer names the contract only then.
- Header: `outline` "Abater adiantamento" after "Dar baixa" (which stays primary).
- With a balance and the bill open, an `Alert` info (same place and form as the customer credit notice): "Este contrato tem R$ 20.000,00 de adiantamento para abater."
- "Baixas": one row per deduction and installment (one deduction over several installments is one offset, and one that takes from two advances is two), shaped like the barter's compensation: in "Conta", "Abatido do adiantamento" (no date: one deduction can come from several advances); no "Corrigir", no "Comprovante" line; action "Desfazer abatimento", named with the date and the whole value it undoes, not the row's. Listas and reports use the label "Abatido do adiantamento".
- "Não cobrar" and encontro de contas offer at most the open amount (API; AC-42). An advance never appears in the encontro dialog.

**Desfazer abatimento** (also "Desfazer" in the contract block): `ConfirmDialog`, required reason "Motivo" (the offset reversal's rule and message). Title "Desfazer o abatimento de R$ 20.000,00?", text "A conta volta a ficar em aberto nesse valor e o saldo do adiantamento volta. O banco não muda." When one of the bill's loads was undone and it has others, it also asks "De qual carga é este valor?" (`payment-load.tsx`, sent as `load_sale_id`). The value is the whole offset's. Over several installments, also "Ele está em 2 parcelas desta conta e é desfeito inteiro."; when the bill has other deductions, from another advance or another day, also "Só este abatimento é desfeito. Esta conta tem mais R$ 7.000,00 abatidos de adiantamento, que continuam. Para desfazer tudo, desfaça cada um." Confirm "Desfazer abatimento"; `POST /offsets/{id}/reverse` with `title_id` and the bill's `version`, read at that moment. Already undone (404): "Esse abatimento já foi desfeito.". Success "Abatimento desfeito." Deduction dated in a closed month: the API's `period_closed` message and the line "Só o dono pode reabrir o mês." (AC-37).

**"Dar baixa" (`settlement-dialog.md`)**: with a balance that fits this bill, an `Alert` warning under the title: "Este contrato tem R$ 20.000,00 de adiantamento para abater." and the `outline` button "Abater adiantamento", which closes this dialog and opens section 5; with something already typed, chosen or attached, it first asks "Descartar as alterações?". It never blocks "Dar baixa" (AC-21) and does not take the first focus. The dialog reads the bill for it only for a load's or a fixation's bill (`purchase`, `sale`, `sale_allocation`, `fixation`) and only with the switch on.

**Loads on the contract (AC-11).** On a contract with a live advance, "Entregas" (purchase contract a fixar: "Fixações") shows, with `title:read`, "Valor da conta", "Abatido", "Pago" (sale: "Recebido", both without the deducted part) and "Em aberto"; "Valor" of the load stays. Each load is then a block with these as pairs at every width: the page is 768 px wide at most, and ten columns don't fit. Any other contract keeps its table. A load with no bill shows "Sem conta ainda". A row with something to deduct has "Abater adiantamento" (name "Abater adiantamento da carga de 10/02/2027"; with other loads of that day in the list, followed by ", 1 de 2"). On a sale contract a fixar the bills belong to fixations: the same pairs go on "Fixações", not on the loads ("Conta a receber" already gives the bill's value; the button is "Abater adiantamento da fixação de 10/02/2027"), and the block and the bill's select say "Fixação de 10/02/2027" where a load's bill says "Carga de". API: `receivable_settled_amount`, `receivable_open_amount`, `receivable_advance_amount`, `receivable_advance_available`; `fixation` in `open_titles` and in the movements. API: `title_id`, `title_amount`, `title_advance_amount`, `title_settled_amount`, `title_open_amount`, `title_advance_available` of the purchase, the sale, or this contract's allocation of a divided sale.

**Refusals on other screens (AC-31, AC-32):** undoing a load, changing its price or buyer, or moving it to another contract answers "Desfaça o abatimento do adiantamento antes." Show it in that dialog's `Alert`, with "Ver a conta". Nothing is typed again.

**Undoing a load (AC-29):** the existing undo confirmation (`ReverseMovementDialog`, on the purchase, the sale, their lists and the stock movement) shows "R$ 20.000,00 voltam para o adiantamento do contrato." in an info `Alert`, instead of the warning about a baixa, when deductions are all that settled its bills (a divided sale adds up its parts; `lib/records/returned-advance.ts`). The purchase's and the sale's pages don't ask to undo a baixa then, and a purchase's taxes ask to undo the deduction. "Desfazer lançamento" on the ticket says the same from its links (`screens/weighing/ticket.md`). No comprovante, because no money came back. With money paid, the warning tells only the money, and today's `title_has_settlements` refusal and the existing baixa estorno (with its comprovante) come first.

## 7. Registrar devolução (slice 8)

`Dialog`, the same shape as section 2.

```
Registrar devolução
Contrato de compra 012/2027 · Produtor Exemplo
Saldo: R$ 8.000,00
Valor devolvido [ R$ 8.000,00 ]     Data [ 20/03/2027 ]
Recebido na conta [ Banco Exemplo v ]
Entra na conta Banco Exemplo: R$ 8.000,00. Ficam R$ 0,00 de saldo.
                                [ Cancelar ] [ Registrar devolução ]
```

| Label | Required | Default | Validation message | API field |
|---|---|---|---|---|
| Valor devolvido | yes | what is left of the oldest advance with a balance | "Informe um valor maior que zero." · "O valor passa do saldo do adiantamento." · above the oldest one's balance: "Cada devolução é de um adiantamento, começando pelo mais antigo, que tem R$ 5.000,00 de saldo. Registre esse valor e depois o resto em outra devolução." | `amount` |
| Data | yes | today | as in section 2 · before that advance: "O adiantamento é de 05/02/2027, e a devolução não pode ser antes dele. Confira a data." | `returned_on` |
| Recebido na conta (sale: Pago com a conta) | yes | the only account | "Escolha a conta." | `account_id` |

`POST /contracts/{id}/advance-returns` with `Idempotency-Key`. Success "Devolução registrada." Errors as in section 2; 409: "O saldo mudou agora. Atualize e confira." with "Atualizar", which reads the balance again and keeps what was typed. One return is of one advance, the oldest with a balance (the API's rule); when more than one has a balance, under "Saldo": "Cada devolução é de um adiantamento, começando pelo mais antigo: o de 05/02/2027, com R$ 5.000,00 de saldo." Asks for no comprovante. The button needs a balance, `settlement:create` and `account:read`, on an open or closed contract, and the switch on.

**Estornar devolução:** "Estornar" on the return's line in the block (name "Estornar a devolução de 20/02/2027 de R$ 3.000,00"; `settlement:delete`; also with the switch off). `ConfirmDialog` with "Motivo do estorno"; title "Estornar a devolução de R$ 3.000,00?", text "O lançamento de 20/02/2027 sai da conta Banco Exemplo e o saldo do adiantamento volta." Success "Devolução estornada."; already undone: "Essa devolução já foi estornada." Closed month: API's message. `POST /contract-advance-returns/{id}/reverse`.

## 8. Encerrar e reabrir (slice 8)

`CloseContractDialog` adds, above its closing text and in the same style as "Faltaram … sc": "Sobram R$ 8.000,00 de adiantamento." and "O saldo fica no contrato até ser devolvido. Não vira conta nem passa para outro contrato." When the short-close charge exists, both lines show and neither is subtracted from the other (AC-46); the charge's own text stays, with "Adiantamentos já pagos não são descontados aqui." It never blocks closing. The balance is read with the contract (`staleTime` 0, as today); if that read fails, the dialog's confirm stays disabled with "Não foi possível conferir o adiantamento." and "Tentar de novo" (only with `title:read`, and with the switch on or a balance already known).

A closed contract keeps the block, "Abater adiantamento" on its existing bills and "Registrar devolução"; no "Registrar adiantamento" or "Ligar". Reopening changes nothing in the block (AC-47).

## 9. Contracts list (slice 3)

Under the partner and number, one line with tabular money, only with `contract:read` and `title:read` and `advance_balance` above 0:

- open: "Adiantamento a abater: R$ 20.000,00"
- closed: "Saldo do produtor: R$ 8.000,00" (sale: "Saldo do comprador: …")

Same line in the phone item. No new column. Above the list, the attention strip (6.16) "Contratos encerrados com saldo de adiantamento: N", under the title "Contratos que precisam de você", with the button "Ver contratos", which clears the other filters and leaves `situacao=closed&adiantamento=com-saldo` (`advance_balance=true`). The count is the `meta.total` of `GET /contracts?status=closed&advance_balance=true&per_page=1`. Only with `title:read` and the switch on; otherwise nothing is asked and the URL's `adiantamento` is ignored. While filtered, the strip leaves, a chip "Adiantamento: Com saldo" shows, and "Totais dos contratos" is hidden, because the totals don't take this filter; in its place, "Os totais não aparecem com o filtro “Adiantamento”, porque somariam também os contratos sem saldo." After "Ver contratos" the focus goes to the page's title, because the button is gone.

"Remover" in the row's menu says to undo the advance first while `advance_balance` is above 0 (`contract-by-mistake.md`). An advance deducted to the last cent is not told by the list: there the API's `contract_in_use` leads to the same window.

## 10. Lançamentos (slice 3)

For an entry of a live advance (`contract_advance: { contract_id, linked }`), "Estornar" is disabled with the reason visible, as the intercompany hints do; in "Editar lançamento" the category is text with the same reason under it, and the description is still corrected. Both have the link "Ver o contrato" (`contract:read`):

- registered here: "Este lançamento é de um adiantamento. Estorne o adiantamento no contrato."
- linked: "Este lançamento é de um adiantamento. Desligue o lançamento do contrato antes."

The API sends `contract_advance` in `GET /transactions` and `GET /transactions/{id}` only with `contract:read` and `title:read`. Without it, and on a stale screen, "Estornar" and the category are offered and the API's `422` `transaction_of_contract_advance` shows its message: in the confirmation of "Estornar", and under "Categoria".

Broker (AC-42): adding one to a contract with a live advance shows the API's refusal in the form. No new text.

## 11. Posição do sócio (slice 7, grain merchant)

A fourth sub-block in "O sócio deve à Cerealista", after "Grão devido", drawn only when the total is above zero (AC-58).

```
Adiantamentos a abater                                   R$ 20.000,00
| Compra 012/2027 (aberto)                       R$ 20.000,00 |
Pago antes do grão. Sai daqui quando é abatido em uma carga ou devolvido.
```

- The total is part of "O sócio deve" and of the net; the equation line does not change.
- Built (slice 7), and not behind the switch: without the line the rows would not add up to the total.
- Rows link to the contract with `contract:read`; otherwise "Contrato de compra", plain text. A closed one says "(encerrado)".
- API: `shareholder_owes.advances: { total, items[{ contract_id, contract_number, status, balance }], truncated }`, with the page's 500-line rule.
- CSV gets one row per contract in the block "Adiantamentos a abater"; print keeps the block. The rows are one list at every width. Loading, error and permission are the page's; there is no price and no action here.

## 12. Previsão do caixa (slice 10)

The API lowers each contract's open bills, earliest first. The screen adds one line under the three figures, only when above zero: "Adiantamentos a abater: R$ 20.000,00 a menos a pagar · R$ 60.000,00 a menos a receber." (only the sides that apply). "Por data" already comes lowered. API: `advances: { payable, receivable }`, absent at zero or without `contract:read`; it counts the overdue bills too, and the screen takes nothing off again.

## Permissions

| Action | Needs (owner has all) |
|---|---|
| See any figure | `contract:read` and `title:read` |
| Account name | `account:read` |
| Register, devolução | `settlement:create`, `account:read` |
| Link | `settlement:create`, `transaction:read` |
| Deduct | `settlement:create` |
| Estornar, desligar, desfazer | `settlement:delete` |

A button without its permission is not drawn. A 403 on a write: "Você não tem permissão para esta ação.", permissions refreshed. A farm sees all of it on sale contracts only.

## Responsive (360 px)

- Block: the figures are one `dl` column, "Saldo a abater" first. The buttons are full width, 44 px.
- Each advance is a block: date and value as heading, then pairs, then its movements indented with a left border; row actions full width.
- Dialogs: full width at the bottom, footer stacked with the confirm on top; the focused field stays above the keyboard; money fields open the numeric keyboard.
- Long observations and reasons wrap; nothing scrolls sideways.

## Accessibility

- "Adiantamentos" is an `h2` section; advances are a `ul`, movements a nested `ul` named "Movimentos do adiantamento de {data}".
- Every row button names its object: "Estornar o adiantamento de 05/02/2027 de R$ 30.000,00", "Desfazer o abatimento de 08/02/2027 de R$ 30.000,00", "Estornar a devolução de 20/02/2027".
- "Estornado", "Lançamento já existente" and "Encerrado" are words, never only color or strike-through.
- A disabled action has its reason as visible text tied by `aria-describedby`, and stays focusable.
- Dialogs: keyboard only from start to end; focus returns to the opener, or to the section heading when the opener is gone. A dialog that opens by itself takes focus, is named by its title, and returns focus to the page's `h1`.
- Status lines are polite; error alerts in dialogs are `role="alert"`; field errors use `aria-describedby` and `aria-invalid`.

## Acceptance criteria covered

| AC | Section |
|---|---|
| 1 to 3, 9, 12 | 1, 2 |
| 4 to 8 | 2 |
| 10 | 9 |
| 11 | 6 |
| 13 to 17, 19, 20, 24 to 26 | 5 |
| 18, 22, 23 | 5 |
| 21, 27, 29, 31, 32, 37, 41 to 43 | 6 |
| 28, 30 | 3, 6 |
| 33, 34, 42 | 10, 1 |
| 35, 36, 56 | 2, 4, 5, 7 |
| 44 to 47 | 7, 8, 9 |
| 49 | 12 |
| 53 to 55 | 4 |
| 57 to 59 | 11 |

No screen: 38 to 40, 48, 50 to 52 (rules of the API; AC-39 changes a figure the existing broker warning already reads).

## Changes to existing design docs when built

Done in slice 3: `contract.md` (block, "Remover"), `contracts.md`, `transactions.md`, `transaction-edit.md`, `system/screen-index.md`. In the later ones: `contract.md` (loads' columns), `title.md`, `settlement-dialog.md`, `purchase.md`, `sale.md`, `shareholder-position.md`, `cash-forecast.md`. No new pattern.

## Decided (2026-12-30)

1. Closed contracts with a balance: the attention strip with a filter on the contracts list (section 9).
2. The balance line of a closed contract says who returns it: "O produtor precisa devolver este valor." / "A devolver ao comprador."
3. The "crédito do cliente" and the advance on a contract are kept apart, each with its own name.
