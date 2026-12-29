# Pagar com o cartão de crédito de outra companhia (slice C5)

**Route:** none of its own; it changes screens that exist · **Layout:** App · **Users:** the clerk and the owner of B (the expense's company), the owner of A (the card's company) · **Company kinds:** farm and grain merchant · **Nothing here is offered while `CREDIT_CARDS_OFFERED` is off** (`cards.md`).

Extends `intercompany-payment.md`; what is not said here stays as there. Rules: `docs/product/features/credit-and-debit-cards.md` AC-34 to AC-36b (AC-36b is a proposal **[P]**, waiting for the owner) and ADR 0053 D10. Example: B = Cerealista Exemplo, A = Fazenda Modelo, card "Cartão Exemplo".

## Who sees and does what

| | B (expense) | A (card) |
|---|---|---|
| Knows of the card | its name and that it is a credit card. **Never** digits, days, limit, bills, dates or total | everything |
| Pays | owner, or `settlement:create` + `shared_account:use` | not here |
| Reverses the payment | owner, or `settlement:delete` + `shared_account:use`, with a common owner | owner only |
| Registrar reembolso | offer live: owner, or `settlement:create` + `shared_account:use`; offer gone: owner only; always with a common owner | owner only, at any time |
| Estornar reembolso | the same, with `settlement:delete` | owner only |

An action the person cannot do is not drawn.

## 1. Paying (the Dar baixa dialog, `settlement-dialog.md`)

The picker is `intercompany-payment.md` section 1. An offered card (`credit_card: true`) shows two lines: "Cartão Exemplo" / "Fazenda Modelo · Cartão de crédito". No balance, no limit, no digits. Never preselected.

With it chosen:

```
Pagar com
[ Cartão Exemplo · Fazenda Modelo                    v ]
Parcelas no cartão  [ 1 ]
(i) Cartão de outra companhia
    A compra entra no cartão Cartão Exemplo da Fazenda Modelo.
    Esta companhia fica devendo R$ 1.200,00 à Fazenda Modelo,
    com vencimento na data da baixa.
    A Fazenda Modelo vê a descrição desta conta: «Peças do secador».
Valor pago [ R$ 1.200,00 ]     Data da baixa [ 20/01/2027 ]
> Juros, multa ou desconto (opcional)
Compra no Cartão Exemplo da Fazenda Modelo: R$ 1.200,00, em 3 parcelas
                                [ Cancelar ] [ Dar baixa ]
```

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Parcelas no cartão | integer `Input`, `inputMode="numeric"`, directly under the picker | yes | 1 | "Informe de 1 a 99 parcelas." | `installments`, sent only when `credit_card` is true |

- **No preview of bills**: `GET /cards/{id}/purchase-bills` is not called; no "Entra na fatura…", "já foi paga" or limit warning.
- Changing to an account that is not a credit card removes the field and drops its value.
- The notice amount is `valor + juros e multa − desconto`. It is static, tied to the picker by `aria-describedby`.
- Submit: `POST /intercompany-payments` with an `Idempotency-Key`, pending "Dando baixa…". A lost answer follows `settlement-dialog.md`, "Sending again".
- After a lost answer the offered card stays chosen, also when the offer ended, so the same body and key go again.
- "Registrar outro" with an account or card that left the list sends nothing: the choice is empty and the picker asks for another one.
- Toast: "Baixa registrada. A conta a pagar à Fazenda Modelo foi criada."

**B afterwards.** Baixas table, Conta: "Paga com a conta Cartão Exemplo da Fazenda Modelo" (plain text). The debt is a conta a pagar to A, one parcela, as today.

## 2. The purchase on A's bill (`card-bills.md`)

Each installment is a line of its bill (`intercompany { payment_id, company_name, refund_id }`):

| Line | Descrição | Second line |
|---|---|---|
| `kind: purchase` | "Pagamento da {B}: {description}" | "1 de 3" and, with `title:read`, the link "Ver a conta a receber" |
| `kind: credit` (a refund) | `description` as it comes ("Reembolso da {B}: …"), no prefix; negative value with "−" | |

Without `payroll:read` A reads what the API sends ("Pagamento de pessoal"; the refund "Reembolso da {B}"). `title_id` is null: no link to a conta of B.

Menu "Ações de {descrição}", for an owner of A, except "Mover" (see below):

| Line | Items |
|---|---|
| purchase | "Mover", "Registrar reembolso" (always; the dialog reads what is left), "Estornar pagamento" (`text-destructive`) |
| refund (`refund_id` not null) | "Mover", "Estornar reembolso" |
| undone, or a credit with `refund_id` null | no menu |

Never offer the company's own "Lançar reembolso" or "Estornar" (`DELETE /card-entries/{id}`) on these lines. "Mover" (owner or `settlement:update`, `card-bills.md`) is offered on both kinds as on any other purchase or refund: it only changes which of A's bills holds the line. B sees nothing of it, B's closed month doesn't matter, and A's closed bill or a bill with a payment refuses it. Never match a refund by date and amount.

## 3. Registrar reembolso

One `Dialog`, the same for both sides (extend the card's refund dialog with a route and no category).

**Where it starts.** B: the row of the card baixa in the paid conta's "Baixas" table gains "Registrar reembolso" (`outline` `sm`; with "Estornar" the two go into the row's `DropdownMenu` "Ações da baixa de {data}", on the phone beside the date, at the top right of the card). A: the purchase line on the bill.

```
Registrar reembolso
Compra «Peças do secador», paga com Cartão Exemplo (B) / para a {B} (A)
Pode reembolsar até R$ 1.200,00.
Valor do reembolso [          ]      Data do reembolso [ 10/02/2027 ]
(i) O reembolso diminui o que se deve entre as duas companhias.
    O que passar disso, a {A} fica devendo à {B}.
                              [ Cancelar ] [ Registrar reembolso ]
```

| Label | Type | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Valor do reembolso | `MoneyInput` | yes | empty | "Informe o valor." · "O reembolso passa do que ainda pode ser reembolsado." (also 422 `card_refund_over_purchase`, API's message) | `amount` |
| Data do reembolso | `DateInput` | yes | today | "Informe a data do reembolso." · "A data não pode ser anterior ao pagamento." · "A data não pode ser depois de hoje." (also 422 `invalid` on `refunded_on`) | `refunded_on` |

- "Pode reembolsar até" is `net` minus the sum of `refunds[].amount` (`GET /intercompany-payments/{id}`). While it loads: `Skeleton` and the submit disabled. Error: "Não foi possível carregar o pagamento." with "Tentar de novo". Nothing left: in B the menu item is `aria-disabled` with "Esta compra já foi toda reembolsada."; on A's bill, which doesn't read each payment, the dialog says it and has no submit.
- When A withdrew its offer, B's screen can't know it: a member who isn't an owner still sees the actions, and the server refuses with `account_not_offered`.
- After a lost answer the limit stays as it was when the dialog opened, so the same body and key go again. When the server then says that the first refund was saved, the limit is read again.
- The dialog never previews how the value splits and never shows a bill or a date of A to B.
- Submit: `POST /intercompany-payments/{id}/refunds` with a required `Idempotency-Key`, kept until there is an answer. 201 or 200 are success. Pending "Registrando…".
- Toast: "Reembolso registrado." When `owed_amount` in the answer is above zero, add, with it as {resto}: B "A {A} passa a dever {resto} a esta companhia."; A "Esta companhia passa a dever {resto} à {B}."
- Focus returns to the row or line's action; if it is gone, to the section heading.

## 4. What a refund leaves on the screens

**Paid conta (B)**, under "Baixas", the block "Reembolsos" (a `ul`), one item per live refund:

"10/02/2027 · R$ 100,00 · R$ 30,00 abatidos da dívida · R$ 70,00 a receber da Fazenda Modelo" `[Estornar reembolso]`

Parts that are zero are left out. The last part links "Ver a conta a receber" (with `title:read`). The paid conta stays Paga. Loading: one `Skeleton` line. Error: "Não foi possível carregar os reembolsos." with "Tentar de novo". No refund: the block is not drawn.

**A baixa made by a refund** (`offset_purpose: "intercompany_refund"`), on either debt title: Conta "Abatida por um reembolso"; no "Estornar", no "Corrigir", no "Comprovante" line; second line "Para desfazer, estorne o reembolso."

**What the debt did not cover** (A owes B):

| | B | A |
|---|---|---|
| Title | conta a receber from A | conta a pagar to B |
| Due | the refund's date | the refund's date |
| Origin filter and label | "Reembolso entre companhias" (`intercompany_refund_receivable`) | "Reembolso entre companhias" (`intercompany_refund_payable`) |
| List, second line | "Fazenda Modelo · {categoria}" with `Building2` | "Cerealista Exemplo · {categoria}" |
| Title page | "Receber de" the company, "Outra companhia" | "Pagar a" the company, "Outra companhia" |
| Dar baixa | own accounts | own accounts of A only, never an offered one |

Title page "Origem": "Reembolso de {data}", without the payment's description, read with `intercompany_payment_id` (not `origin_id`, which is the refund's). "Remover" is not offered; neither is "marcar para reembolso de sócio" on the payable, nor "Não cobrado" on either.

The two origins are in the filters only while `CREDIT_CARDS_OFFERED` is on.

Files to change for the two origins: `ORIGINS` (`titles-page.tsx`), `NOT_MARKABLE_ORIGINS`, `allowOffered` (`settlement-dialog.tsx`), `EXCLUDED_ORIGINS` (`not-charged.ts`), and `TITLE_ORIGINS`, `TITLE_ORIGIN_LABELS`, `isIntercompanyOrigin` (`lib/labels.ts`).

## 5. Extrato of A (`transactions.md`)

| `direction` | Descrição | Origin line | Row action (owner of A) |
|---|---|---|---|
| `out` | "Pagamento da {B}: {description}" | "Pago para a {B} · cria uma conta a receber" + "Ver a conta a receber" | "Estornar pagamento" |
| `in`, `refund_id` set | `description` alone | "Reembolso de uma compra da {B}" | "Estornar reembolso" |
| `in`, `refund_id` null (undone) | `description` alone | the same | none |

"Remover" and "Corrigir" stay unavailable with the hints of `intercompany-payment.md`; on a refund the hint says "Vem de um reembolso da {B}: use Estornar reembolso.". B's extrato gets no line: no account of B moves.

## 6. Undoing

`ConfirmDialog` `simple`, destructive confirm, focus on "Cancelar", pending "Estornando…". Reversing the payment asks for "Motivo do estorno" (`settlement-dialog.md`); reversing a refund does not, because the API takes no reason there.

| Action | Title | Body | Call |
|---|---|---|---|
| B estorna o pagamento | "Estornar a baixa de {data}?" | "A compra sai do cartão {cartão} da {A} e a baixa é desfeita. O acerto entre as companhias é removido. A parcela volta a ficar em aberto." | `DELETE /intercompany-payments/{id}` |
| A estorna o pagamento | "Estornar o pagamento da {B}?" | "A compra sai das faturas de {cartão} e continua nelas como estornada, fora do total. A conta a receber é removida. Na {B}, a baixa é desfeita e a conta volta a ficar em aberto." | the same |
| Estornar reembolso (B) | "Estornar o reembolso de {data}?" | "{valor} voltam a contar como despesa e o que ele abateu volta a ser devido. O que ele criou a receber da {A} é removido." | `DELETE /intercompany-refunds/{id}` |
| Estornar reembolso (A) | the same | "O crédito sai da fatura e continua nela como estornado. O que ele abateu volta a ser devido. A conta a pagar à {B} que ele criou é removida." | the same |

On B's side, "Estornar" the baixa waits for the payment to be read, because the text depends on it: "Carregando o pagamento…" with the confirm disabled; on failure, "Não foi possível carregar o pagamento." with "Tentar de novo"; on a 404, it closes, says "Essa baixa não existe mais." and reads the conta again. A payment already reversed is still read (`reversed: true`), and its reversal answers 404, with the same ending.

The sentence about the account created is left out when `owed_amount` is zero (when the dialog has that data). Toasts: "Baixa estornada.", "Pagamento estornado.", "Reembolso estornado." A 404: close, "Isso já foi estornado.", reload.

## 7. Refusals

Show the API's message. B never gets a reason, month or bill of A. "Dialog" below means an `Alert` `destructive` at the top of the open dialog; what was typed stays.

| Code | Where it shows | What else |
|---|---|---|
| `card_unavailable_in_other_company` (B) | dialog. "Este cartão não pode ser usado agora." / "Este pagamento não pode ser estornado agora." / "Este reembolso não pode ser lançado agora." / "Este reembolso não pode ser estornado agora.", each ending "Fale com um dono da {A}." | nothing added by the screen |
| `period_closed` | dialog; in refunding, under the date | A also gets it for its own card |
| `card_bill_has_payment`, `card_removed` (A) | dialog | A: link "Ver a fatura" when on the bill's page it is already there |
| `account_not_offered` (B) | paying: under "Pagar com", list read again. Reversing or refunding: dialog, plus "Um dono da {A} ainda pode fazer isto pela {A}." | |
| `card_purchase_has_refund` | the reversal's dialog; only "Fechar" | the refunds are listed where the person is |
| `card_refund_over_purchase` | under "Valor do reembolso" | the limit is read again |
| `intercompany_refund_card_only` | dialog | the action is not offered for a payment that was not made with a credit card |
| `intercompany_title_has_settlements` | dialog, with "Ver o acerto" (payment) or "Ver a conta a receber"/"a pagar" (refund: origin filter with `origem_id` = refund id) | |
| `intercompany_payment_side_purged` | dialog; only "Fechar" | |
| `settlement_of_intercompany_refund` | dialog of a baixa's estorno (stale screen) | reload |
| `transaction_from_intercompany_payment` | toast (not offered) | reload |
| `installment_marked_for_reimbursement` | dialog | |
| `invalid` (`amount`, `installments`, `refunded_on`) | under the field | |
| 403 | dialog; permissions read again, actions redrawn | |
| 404 | close, toast, reload | |
| 409, `idempotency_key_reused`, `idempotency_record_removed` | as `settlement-dialog.md` | |

`reverse-intercompany-dialog.tsx` gains `card_unavailable_in_other_company`, `card_purchase_has_refund`, `card_bill_has_payment`, `card_removed`.

## 8. Other screens

- **Contas entre companhias** (`shared-accounts.md`): A's credit cards can be offered, marked "Cartão de crédito". Debit cards are not offered apart.
- **Talhão's expenses** (`farming/planting.md`): a refund is a negative line labelled "Reembolso", not "Lançamento de saída".
- **Export:** no screen change.

## 9. States

| State | Behavior |
|---|---|
| Offered accounts loading or failing | as `intercompany-payment.md` section 1: own accounts stay usable |
| No offered card | the picker looks as today; nothing advertises the feature |
| Bill or extrato loading, empty, error | their own states, unchanged |
| Payment data loading or failing (refunds, limit) | section 3 and 4 |
| Offer withdrawn | B's baixa and refunds still show; actions follow "Who sees and does what" |
| Other company purged | names stay as text; no action |

## Phone (360 px)

Dialogs full width, one field per line, 44 px targets, footer stacked. "Parcelas no cartão" opens the numeric keyboard. Table rows become the list rows of each page, with the actions in one menu. The "Reembolsos" item wraps into one line per part, the button under them. Company and card names wrap (`wrap-anywhere`), never cut in a dialog.

## Keyboard and screen reader

- Dar baixa: Tab order picker, "Parcelas no cartão", value, date, the collapsible, buttons. Enter submits.
- Refund: focus starts on "Valor do reembolso"; "Pode reembolsar até" and the notice are its `aria-describedby`; Esc cancels.
- Menus are named by their line ("Ações de {descrição}", "Ações da baixa de {data}"); "Estornar reembolso" in the list is named "Estornar o reembolso de {data}".
- A negative value is read with "menos"; "Estornada" and the direction are words, never color or strike alone. `Building2` is `aria-hidden`, beside the name.

## Components

`Dialog`, `ConfirmDialog`, `Alert`, `Input`, `MoneyInput`, `DateInput`, `AccountSelect`, `DropdownMenu`, `Button`, `Skeleton`, sonner. No new component.

## What the server gives

`GET /intercompany-payments/{id}` says `credit_card` (true or false, nothing else of the card), also after the offer is gone: draw "Registrar reembolso" only when it is true. Each refund, in the answer of its register and in `refunds[]`, has `amount`, `reduced_amount` and `owed_amount`.
