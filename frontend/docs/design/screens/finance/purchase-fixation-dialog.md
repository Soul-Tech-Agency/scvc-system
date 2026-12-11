# Registrar fixação de uma compra a fixar

**Route:** none: a `Dialog` opened from the purchase's page (`purchase.md`, status block and menu), the purchases list (`purchases.md`, row menu), a purchase contract a fixar (`contract.md`, "Fixações") and the ticket's panel (`weighing/ticket.md`) · **Layout:** App · **Users:** the grain buyer and the office clerk · **Permission:** owner or `purchase:update` · **Company kind:** grain merchant only · **Feature:** `docs/product/features/purchase-split.md` (#130: AC-3a, US-5), ADR 0041 PS4 · **Track:** Full (money)

Rules: `backend/crates/finance/docs/stock-and-pricing.md` (Registering a purchase, Titles), `contracts.md`, `withholdings.md`, `brokerage.md`. Patterns: `design-system.md` 6.4, 6.14, 7.1, 7.2, 7.4, 7.5, 9. The dialog reads like `fixation-dialog.md` (the sale side's fixação) but **prices one purchase**, never a contract's fixation: a purchase contract has no `Fixation` record (`fixation_not_allowed` stays), the fixação of a part is the pricing of that purchase.

## Purpose

A part of a delivery entered on a contract a fixar with **no price** ("A fixar") and no payable. The producer fixes when he chooses; the clerk registers that moment here. One action prices the whole part, works out the withholdings, makes the payable and values a percentage commission. The date may be later than the delivery and the dialog works on a **closed** contract (the grain is already delivered).

```mermaid
sequenceDiagram
    participant P as Pessoa
    participant D as Fixação
    participant C as Compra (parte a fixar)
    participant T as Conta a pagar
    P->>D: escolhe a data e a lousa
    D->>C: preço = lousa + adicional do contrato, na parte inteira
    C->>T: uma conta a pagar ao produtor, vencimento pela data da fixação
    C-->>P: compra Precificada
```

## Layout

```
+--------------------------------------------------------------+
| Registrar fixação                                       [x]  |
| Compra de Soja · Ana · 300,00 sc · ticket 48213              |
| Contrato de compra 004/2026 · a fixar                        |
|                                                              |
| Esta fixação vale para a parte inteira: 300,00 sc            |
| (18.000 kg).                                                 |
|                                                              |
| Data da fixação                                              |
| [ 12/03/2026 ] [cal]                                         |
| Lousa usada                                                  |
| [ R$ 125,00 · desde 08:00 (a última do dia)              v ] |
| Adicional do contrato: R$ 1,00 / sc                          |
|                                                              |
| Impostos retidos                                             |
| [x] Funrural 1,63%  (retido na nota)                         |
| Como pagar                                                   |
| (•) Uma conta, no vencimento   ( ) Parcelar                  |
|                                                              |
| Preço R$ 126,00 / sc · Valor R$ 37.800,00                    |
| Impostos retidos R$ 616,14 · A pagar a Ana R$ 37.183,86      |
| A conta a pagar vence em 12/03/2026.                         |
|                                                              |
|                       [ Cancelar ] [ Registrar fixação ]     |
+--------------------------------------------------------------+
```

`sm:max-w-lg`. Below 640 px it is full width with 16 px margins and a stacked footer, the confirm on top (6.4); with the keyboard open the dialog scrolls inside itself.

## Components

`Dialog`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `DateInput`, `BoardPriceSelect` (`purchase-form.md`, "The lousa used"), `WithholdingTaxesField` (`purchase-withholding-form.md`), `RadioGroup` and `InstallmentsField` (6.14), `LabeledValue`, `Alert`, `Button`, `Spinner`. The dialog takes the purchase from its own response (`id`, `quantity`, `purchased_on`, `producer_name`, `ticket_scale_code`, `contract_*`, `contract_premium`, `contract_payment_modality`, `contract_status`).

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Data da fixação | `DateInput` | yes | today | "Informe a data da fixação." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser no futuro." · "A fixação não pode ser antes da compra ({dd/mm/aaaa})." | `fixed_on` |
| Lousa usada | `BoardPriceSelect` for the product and `fixed_on` (the entries in effect that day; preselected: the one in effect at the end of the day, "a última do dia"; today: "em vigor agora"); the cases of `purchase-form.md` (several entries, one, none with "Lançar lousa" as a link to `/comercial/lousa?produto={id}`, loading) | yes | the entry in effect at the end of `fixed_on` | "Escolha a lousa." · from the API: `board_price_missing`, `board_price_not_in_effect` | `board_price_id` |
| Adicional do contrato | read-only text "Adicional do contrato: R$ 1,00 / sc" | — | the contract's `premium` | — | `contract_premium` (not sent) |
| Preço combinado | `MoneyInput`, addon "por saca". **Prefilled with the reference price** (lousa + adicional) and follows it while the clerk has not typed (changing the date or the lousa updates it). **Editable only with `price:negotiate`** (the owner has it); for anyone else it is read-only text "Preço por saca: R$ 126,00 (lousa mais adicional do contrato)" with the line "Para fixar por outro preço, peça a quem pode negociar preço." Under it, when the typed price differs from the reference: "R$ 4,00 acima da lousa" or "R$ 3,50 abaixo da lousa" (`text-muted-foreground`, never color alone), with the reference as "Lousa R$ 125,00 + adicional R$ 1,00 = R$ 126,00". A `link` button "Usar o preço da lousa" restores the reference | yes | the reference price | "Informe o preço por saca." · "Informe um valor maior que zero." | `price_per_sack` (cents); **sent only when it differs from the reference** (equal or untouched: not sent, so `purchase:update` is enough) |
| Observação do preço (opcional) | `Textarea`, 2 rows, counter "{n}/500"; shown **only when the price differs** from the reference (and the member may negotiate) | no | empty | "Use até 500 caracteres." | `price_note` |
| Impostos retidos | `WithholdingTaxesField`: the producer's setting preselected; shown only when the company has an active tax and with `withholding_tax:read` (without it: "Os impostos do produtor serão retidos como o cadastro dele manda. Você não tem permissão para ver quais são.") | no | the producer's setting (the taxes already chosen on the purchase are not kept: it had none computed) | "Os impostos retidos somam 100% ou mais do valor da compra." · `withholding_tax_inactive` | `withholding_tax_ids` |
| Como pagar | `RadioGroup` "Uma conta, no vencimento" / "Parcelar" | yes | "Uma conta, no vencimento" | — | `installments` present or absent |
| Parcelas | `InstallmentsField` (6.14), expected total = the **net** value | when "Parcelar" | one parcela | 6.14 · `installments_total_mismatch` ("O total das parcelas deve ser igual ao valor a pagar ao produtor (o valor da compra menos os impostos retidos).") | `installments[]` |

**The price may be agreed outside the lousa** (user, 2026-12-11; ADR 0041 rev 4/5, PS4, `price:negotiate` brought forward for this route only). The reference is the lousa entry plus the contract's adicional; "Preço combinado" starts there. A price different from the reference needs `price:negotiate` and may carry a note; the API stores the reference, the price used and `negotiated_difference` for audit. The lousa field stays (it is the reference and the entry saved with the purchase); Valor, taxes, parcelas and the summary use the typed price. The hidden polite status adds "Preço combinado R$ 130,00, R$ 4,00 acima da lousa." when it differs.

**The summary** (a `LabeledValue` and the due line) is worked out on the screen as the backend does (7.1 `valueOf`; the taxes as `purchase-form.md`): Preço = lousa + adicional; Valor = quantity × price ÷ 60.000 rounded half up; with taxes: "Impostos retidos" and "A pagar a {produtor}". A hidden polite status repeats it in one sentence at most once per second.

**The due line** (PS4: the date of a fixação priced purchase is `fixed_on`, for every modality): "A conta a pagar vence em {data da fixação}." (sobre rodas, `OnDelivery`) · "…vence em {fixed_on + dias}, {N} dias depois da fixação." (por fixação, a prazo with days) · "…vence em {data do contrato}." (a prazo with a fixed date; when it has passed: "…vence em {data da fixação}: a data do contrato já passou.") · with "Parcelar": "…em {n} parcelas, de {primeira} a {última}." The commission of the contract's broker: a percentage one is valued now ("A comissão do corretor é calculada sobre este valor.", no figure, shown only when the contract has a brokerage); a per-saca one was earned at the delivery and is unchanged.

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar fixação (submit; pending "Registrando…") | on 200 the dialog closes, toast "Fixação registrada.", and the purchase, its list row, the contract and the ticket's panel are read again; focus goes to the heading of the status block of the purchase (or to the row's menu button on a list) | `POST /purchases/{id}/fixation` with `{ fixed_on, board_price_id, price_per_sack?, price_note?, withholding_tax_ids?, installments? }` (`finance_purchase_fix`) |
| Cancelar, `X`, Esc | closes with no question (the values can be typed again) | none |

## States and texts

| State | What the user sees |
|---|---|
| Ready | as in the layout, focus in "Data da fixação" |
| Submitting | "Registrando…" with `Spinner`; fields and both buttons disabled; the dialog does not close until the API answers |
| 422 `purchase_not_awaiting_fixation` | `Alert` destructive "Esta compra não está esperando fixação." and the button "Atualizar" (reloads the purchase); confirm disabled |
| 422 `invalid` (date) | the API's message under the field in `field` |
| 422 `board_price_missing`, `board_price_not_in_effect` | under "Lousa usada", with "Lançar lousa" (link; `board_price:create`) or "Peça a quem lança a lousa." |
| 422 `installments_total_mismatch`, `withholding_tax_inactive` | under their fields |
| 404 `not_found` (purchase removed or another company's) | `Alert` destructive with the API's message and "Atualizar" |
| 409 `conflict` (the purchase changed meanwhile, e.g. reversed) | `Alert` destructive with the API's message and "Atualizar"; typed values stay |
| The purchase was reversed (`Cancelada`/`Desfeita`) | the dialog is not offered; if open, "Esta compra não está esperando fixação." as above |
| 403 `forbidden` **on a typed price** (the member lacks `price:negotiate`, e.g. it was removed while the dialog was open) | `Alert` destructive at the top: "Você não tem permissão para negociar o preço. Use o preço da lousa ou peça a quem pode." The price field goes back to the reference and read-only, the typed note is kept; permissions are refreshed (section 8) |
| 403 (other) | `Alert` destructive; permissions refreshed (section 8) |
| Network failure | "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Success | the dialog closes; toast "Fixação registrada." |

## Responsive

360 px: a full-width dialog; fields at 44 px; the lousa `Select` full width; the summary in `text-sm`; the footer stacked with the confirm on top.

## Accessibility

- `role="dialog"` with the title as its name and the first line ("Compra de Soja · Ana · 300,00 sc · ticket 48213") as its description; the sentence "Esta fixação vale para a parte inteira…" is read after it; the summary is `role="status"`; an error `Alert` after a submit has `role="alert"`.
- Focus starts in "Data da fixação" and returns to the control that opened the dialog, or to the status block heading when that control is gone.
- The primary button is "Registrar fixação", never "Salvar". Enter submits.

## Acceptance criteria covered

| AC (`purchase-split.md`) | Where |
|---|---|
| AC-3a (a part a fixar is priced only when the user registers its fixação, at the lousa in effect plus the contract's premium by default; the price a user types follows "Negociar preço") | the whole dialog; "Preço combinado" with `price:negotiate` |
| US-5 (a part waits for the producer's fixação) | the dialog is offered whenever the purchase is "A fixar", also on a closed contract |
| AC-12 (a fixação later is audited) | written by the API |

## Open points

- The typed price is built now (ADR 0041 rev 4/5). Which role presets get `price:negotiate` by default is #97's; until then the owner grants it per member. #97's other routes (spot purchase, harvest closing) keep their own screens.
- The fixação prices the **whole** part (ADR 0041 Q-1 (a), not answered): the dialog says so; no field for a partial quantity.
