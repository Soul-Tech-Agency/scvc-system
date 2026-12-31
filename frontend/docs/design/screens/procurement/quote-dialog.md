# Cotação: adicionar, corrigir e remover

**Route:** none (a dialog opened from the request's page, `purchase-request.md`, and from the list's row menu, `purchase-requests.md`) · **Layout:** App · **Users:** the buyer (office clerk), the owner · **Permission to open:** owner or `quote:create` (add), `quote:update` (correct), `quote:delete` (remove); the store suggestions need `quote:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/procurement/docs/requests-and-quotes.md` (Quote, Quote usecases, Routes, Errors). Feature: `docs/product/features/purchase-requests-and-quotes.md`. Contract: `procurement_quote_register`, `procurement_quote_update`, `procurement_quote_remove`. Patterns: `design-system.md` 6.4, 6.5, 7.1, 8, 9.

## Purpose

Register what one store charges for the request: the product's price per unit, the labor's price per unit, and the total that follows. The buyer calls three or four stores in a row, so the dialog is built to be repeated: three fields, the keyboard, and a button that saves and opens a clean one.

A quote is never required: a small purchase is marked bought with the store and the value typed, and the request needs no quote (`choose-buy-dialog.md`); this dialog is for when the buyer does compare stores. With a single quote nothing is marked "Menor preço" (there is nothing to compare it with); from the second quote on, the cheapest is.

A quote is fixed or removed only while no store is chosen (Em cotação and Não aprovado; `requests-and-quotes.md`, Quote usecases). Registering is also allowed in Aguardando, where the first quote moves the request to Em cotação.

## Layout

`Dialog` (`sm:max-w-lg`, it holds a form), title "Adicionar cotação" (or "Corrigir cotação"), description "Pedido 012/2026: 10 sacos de Cimento CP-II 50 kg."

```
+--------------------------------------------------------------+
| Adicionar cotação                                            |
| Pedido 012/2026: 10 sacos de Cimento CP-II 50 kg.            |
|                                                              |
| Loja                                                         |
| [ Casa do Construtor                                    ]    |
|   Casa do Construtor            (suggestions as you type)    |
| Preço por unidade                                            |
| [ R$ 38,00 ] por saco                                        |
| Mão de obra                                                  |
| [ R$ 5,00  ] por saco                                        |
| Pode ficar em R$ 0,00 o que a loja não cobra. Informe pelo   |
| menos um dos dois.                                           |
|                                                              |
| Total da loja: R$ 430,00                                     |
| 10 sacos × (R$ 38,00 + R$ 5,00)                              |
|                                                              |
|     [ Voltar ]  [ Salvar e adicionar outra ]  [ Salvar cotação ] |
+--------------------------------------------------------------+
```

Phone: full width at the bottom, with rounded top corners, every field full width at 44 px, the footer stacked with the confirm on top ("Salvar cotação", then "Salvar e adicionar outra" as `secondary`, then "Voltar"). The suggestions of "Loja" open as a list under the field, not as a sheet, so the on-screen keyboard stays up while the person types.

Correct: the same dialog with the title "Corrigir cotação", the fields filled, and only "Voltar" and "Salvar". There is no "Salvar e adicionar outra".

Remove: a `simple` `ConfirmDialog` titled "Remover a cotação ({loja})?", text "Ela sai do pedido e o total das outras lojas continua o mesmo. O histórico guarda o que foi removido. Esta ação não pode ser desfeita.", buttons "Voltar" and "Remover" (`destructive`; pending "Removendo…"). Removing the last quote adds to the text: "Este é o último: o pedido volta para Aguardando." (AC-13). Success: toast "Cotação removida."

## Components

`Dialog`, `Field`, `NameInput` (suggestions of stores), `MoneyInput` (with the right addon "por {unidade}"), `Alert`, `Button`, `Spinner`, `ConfirmDialog` (`simple`).

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Loja | `NameInput`, max 200 characters; suggestions from `GET /purchase-requests/store-names?search=` (the distinct names of the company's earlier quotes that contain the term, without case or accents, at most 20), so "constru" offers "Casa do Construtor" (AC-16); picking one fills the exact spelling, and a new name is just typed. Placeholder "Ex.: Casa do Construtor" | yes | empty; autofocus | "Informe a loja." | `store_name` |
| Preço por unidade | `MoneyInput` (7.1) with the addon "por {unidade em minúsculas}" ("por saco", "por galão", "por m²"); an empty field counts as R$ 0,00 | one of the two | empty | "Informe o preço por unidade." (both empty or R$ 0,00; shown under this field) · "O preço não pode ser negativo." (the field cannot be typed negative; it is the API's message, for a pasted value) | `product_unit_price` (cents per unit) |
| Mão de obra | `MoneyInput` with the same addon; an empty field counts as R$ 0,00 | one of the two | empty | the same message, shown under "Preço por unidade" once, not twice | `service_unit_price` (cents per unit) |

- **A price left blank when correcting:** when the saved price was above zero and its field is empty, the field shows under it, with the warning icon and tied by `aria-describedby`, "Este campo ficou em branco e será salvo como R$ 0,00."; "Salvar" goes on working. The same for "Preço por unidade" and "Mão de obra". A typed R$ 0,00, a price saved as zero, and a new quote show nothing; with both prices empty or R$ 0,00 neither field shows it, because "Salvar" is refused with the message above.
- **Two stores with the same name are allowed** (a second quote of the same store a day later, a different price): the dialog does not warn.
- **No limit of stores** (AC-7): a fourth or tenth quote is accepted; the dialog never counts.
- **Total of the store** (display only, before the API answers): `quantidade × (produto + mão de obra)`, computed with the quantity as a decimal string and the prices in cents by integer math, rounded half up to the cent (AC-6: 2,5 × R$ 33,33 = R$ 83,33). The line "10 sacos × (R$ 38,00 + R$ 5,00)" shows how it was reached. It appears as soon as one price has a value, updates politely at most once per second, and is tied to the price fields by `aria-describedby`. The API's total is the one saved and shown on the page.
- **The unit** in the addon and in the line is the request's; it cannot be changed here.
- **The hint "Pode ficar em R$ 0,00 o que a loja não cobra."** is a `FieldDescription` under "Mão de obra"; it is the only place the dialog explains the two prices.

## Actions

| Action | What it does | Call |
|---|---|---|
| Salvar cotação (submit; Enter) | registers; closes the dialog; toast "Cotação registrada."; the page shows the request answered by the API (the status may have moved from Aguardando to Em cotação) and the table with the new "Menor preço" | `POST /purchase-requests/{id}/quotes` with `store_name`, `product_unit_price`, `service_unit_price`, and the request's `version` (`procurement_quote_register`) |
| Salvar e adicionar outra | registers, keeps the dialog open, clears the three fields, and puts the focus on "Loja"; a polite status says "Cotação da Casa do Construtor registrada. Formulário limpo." and, when there are two quotes or more and the cheapest store changed, "Menor preço: Loja B." The page behind the dialog already shows the new quote | the same call |
| Salvar (correct) | sends only the fields that changed, with `version`; toast "Cotação corrigida."; nothing changed writes nothing and closes | `PATCH /purchase-requests/{id}/quotes/{quote_id}` (`procurement_quote_update`) |
| Remover | the confirmation above | `DELETE /purchase-requests/{id}/quotes/{quote_id}` (`procurement_quote_remove`) |
| Voltar / Esc | closes; what was typed is lost without asking (three fields, quick to type again) | none |

Every call answers the whole request.

## States and texts

| State | What the user sees |
|---|---|
| Opening | the fields empty (or filled to correct), focus on "Loja" |
| Loading the suggestions | a short `Skeleton` option in the list; on error the list says "Não foi possível carregar as sugestões." and typing still works |
| Without `quote:read` | no suggestions (the API would answer 403); the field works as plain text |
| Submitting | "Salvando…" with `Spinner`; the fields disabled; "Voltar" disabled |
| 422 `invalid` | the API's message under the field in `field` (`store_name`, `product_unit_price`, `service_unit_price`) |
| 422 `purchase_request_choice_made`, `purchase_request_bought`, `purchase_request_canceled` (the request changed while the dialog was open) | `Alert` destructive inside the dialog with the API's message and the button "Atualizar", which reads the request again and closes the dialog |
| 409 `conflict` | the same `Alert` with "Atualizar", which reads the request again and keeps the dialog open with what was typed; the fields not touched take the new values, and an `Alert` (info) "O pedido mudou. O que você digitou continua aqui." lists what changed. The dialog always sends the version of the request it shows. In "Remover a cotação…" the message leaves only "Fechar", and the page shows the request read again |
| 404 `not_found` (the request or the quote is gone) | toast with the API's message; the dialog closes and the page reads the request again (not found: the state of 6.7) |
| 403 `forbidden` | toast with the API's message; the member's permissions are refreshed (section 8) |
| Lost answer on a new quote (no response, a timeout, a 5xx) | `Alert` destructive at the top of the dialog, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the dialog, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the button "Registrar outro"; the request is read again; what was typed stays |
| Network failure (correct, remove) | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the dialog stays with what was typed |
| Success | the toasts above |

## Sending again

The same rules as in `../finance/title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/purchase-requests/{id}/quotes` and the request. The first quote of a task registers a request, so its key is of `/purchase-requests` and the task.
- **The version goes with the key:** while a key is pending, the quote goes with the request's version of its first try, also when the dialog was opened again over a newer request. A `conflict` then means the quote was not saved: the key is renewed, "Atualizar" reads the request again, and the next save goes with the version of now.
- When the earlier quote was saved, the dialog takes the request as it is now, so "Registrar outro" sends the new `version`.
- "Registrar outro" after "Salvar e adicionar outra" keeps the dialog open for another.

## Responsive

As under Layout. The footer stacks below 640 px (6.4).

## Accessibility

- The dialog has a title and a description; focus goes to "Loja" and returns to the button that opened it (the focus rule of the page says where it goes after a save).
- "Loja" is a combobox (`aria-autocomplete="list"`), the suggestions are a listbox with arrow keys and Enter to choose; Enter on a typed name that matches no suggestion submits the form. The count is announced politely ("3 sugestões").
- The addon "por saco" is part of each price field's accessible name ("Preço por unidade, por saco").
- The total line is plain text, not a color or an icon; the messages under the prices are tied to their fields.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-5 (the first quote: Em cotação; R$ 38,00 + R$ 5,00 per saco = R$ 430,00) | the register call and the total line |
| AC-6 (the rounding of the total) | the total line |
| AC-7 (the messages; no limit of stores) | Fields; "No limit of stores" |
| AC-12 (a quote cannot change once a store is chosen or bought) | the 422 states |
| AC-13 (removing the last quote: Aguardando again) | the confirmation's extra sentence |
| AC-16 (the stores are suggested from earlier quotes) | "Loja" |

## Open points

- The unit price for a pure service ("Solda do eixo", unit Serviço) is the labor field: the product price is left empty. The hint under "Mão de obra" covers it; the labels stay the same for all requests so the clerk learns one dialog.
