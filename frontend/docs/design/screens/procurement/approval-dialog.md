# Aprovar ou não aprovar a compra

**Route:** none (a dialog opened from the status block of the request's page, `purchase-request.md`, and from the list's row menu, `purchase-requests.md`) · **Layout:** App · **Users:** the approver: the owner, or a member with `purchase_approval:create` · **Permission to open:** owner or `purchase_approval:create`, a logged user (an integration key is refused with 403) · **Company kinds:** farm and grain merchant

Rules: `backend/crates/procurement/docs/choosing-and-buying.md` (Approval, Errors), `backend/crates/procurement/CLAUDE.md` (This module's permissions). Feature: `docs/product/features/purchase-requests-and-quotes.md`. Contract: `procurement_purchase_request_approve`, `procurement_purchase_request_reject`. Patterns: `design-system.md` 6.4, 8, 9.

## Purpose

Let the approver decide on the store the buyer chose, with everything he needs in front of him: the item, the quantity, the store, the total, what the cheapest store would have cost, and the buyer's reason. Approving takes one tap after the dialog opens; "Não aprovar" asks for a note to the buyer, which is optional but encouraged, because it is the only way the buyer learns what to do next.

It exists only while the request is Aguardando aprovação. Nothing requires the approver to be someone other than whoever chose the store (the owner can do both).

## Layout

One dialog, two buttons that open it in two modes (they are two buttons in the status block and two items in the list's row menu, so the person decides before the dialog opens, and the dialog's own title says what he is about to do).

"Aprovar", desktop:

```
+--------------------------------------------------------------+
| Aprovar a compra na Loja C?                                  |
| Pedido 012/2026: 10 Saco de Cimento CP-II 50 kg.             |
|                                                              |
| Loja C                                          R$ 445,00    |
| R$ 35,00 a mais que a Loja B, a de menor preço (R$ 410,00).  |
| Escolhida por Ana. Motivo: Entrega no mesmo dia              |
|                                                              |
| Observação (opcional)                                        |
| [                                                       ]    |
|                                                              |
| Depois de aprovado, o comprador pode marcar a compra nesta   |
| loja. O aviso aparece no sininho do sistema, para quem pode  |
| ver os pedidos e comprar.                                    |
|                                            [ Voltar ] [ Aprovar ] |
+--------------------------------------------------------------+
```

"Não aprovar": the title is "Não aprovar a compra na Loja C?", the field is "Observação (opcional)" with the helper "Diga ao comprador o que fazer. Exemplo: Compre na Loja B." (AC-10), the last sentence is "O pedido volta para o comprador, que pode escolher outra loja. O aviso aparece no sininho do sistema, para quem pode ver os pedidos e comprar.", and the confirm is "Não aprovar".

**The notice sentence.** After the decision the request shows in the bell of who has `purchase_request:read` and `quote:update` (`system/app-shell.md` 3.3, rows 8b and 8c; user, 2026-12-29, BAL-52), so the sentence says where the notice shows and who sees it, and names nobody: whoever chose may have left the company, or no longer buy. It is there only while the company requires approval: a request that was already waiting when the owner turned the approval off can still be decided, but the bell no longer reads it.

The summary: the store and its total (`choice.amount`, right-aligned); "Escolhida por {chosen_by_name}." when it is known; the buyer's reason when there is one. With **two quotes or more**: when the store is not the cheapest, the difference line with the name and total of the cheapest ("As de menor preço são a Loja A e a Loja B (R$ 410,00)." in a tie); when it is the cheapest, "É a loja de menor preço." (so a missing line never reads as an omission). With a **single quote** there is nothing to compare, and neither line is drawn. For a store typed without a quote (`choice.quote_id` is `null`, `choose-buy-dialog.md`) the summary is the store and the value, with the line "Compra sem cotação: não há outras lojas para comparar." and no reason. The values come from `choice` (`store_name`, `amount`, `lowest`, `reason`, `chosen_by_name`) and `lowest_total`; from the list's row they come from the same fields of the list item.

Phone: full width at the bottom, with rounded top corners, the footer stacked with the confirm on top. Focus goes to "Observação"; the confirm button is one tap away.

## Components

`Dialog` (`sm:max-w-md`), `Textarea`, `Money`, `Button`, `Spinner`, `Alert`.

## Fields

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Observação (opcional) | `Textarea`, 2 rows, no limit shown (10.000 at most) (trimmed) | no | empty | "Use no máximo 10.000 caracteres." | `note` |

## Actions

| Action | What it does | Call |
|---|---|---|
| Aprovar | closes; toast "Compra aprovada."; the page shows the request answered by the API (Aprovado, with the approver's name and date) and moves focus to the status block; from the list the row is refreshed | `POST /purchase-requests/{id}/approve` with `note` (when typed) and `version` (`procurement_purchase_request_approve`) |
| Não aprovar | closes; toast "Compra não aprovada."; the request is Não aprovado and shows "Não aprovado: Loja C, R$ 445,00", the note, and the approver (AC-10) | `POST /purchase-requests/{id}/reject` with `note` (when typed) and `version` (`procurement_purchase_request_reject`) |
| Voltar / Esc | closes; the note is lost without asking | none |

The approval keeps a copy of the choice's `quote_id`, `store_name`, and `amount` at the decision, so the page keeps showing what was decided even if the quote is fixed later.

## States and texts

| State | What the user sees |
|---|---|
| Submitting | "Aprovando…" or "Registrando…" (for "Não aprovar") with `Spinner`; the field disabled |
| 422 `purchase_request_not_awaiting_approval` (someone decided or undid the choice meanwhile) | `Alert` destructive inside the dialog with the API's message ("O pedido não está aguardando aprovação.") and "Atualizar", which reads the request again and closes the dialog |
| 409 `conflict` | the same `Alert` with "Atualizar" |
| 403 `forbidden` (no permission, or an integration key) | toast with the API's message; the permissions are refreshed (section 8) |
| 404 `not_found` | toast with the API's message; the page reads the request again |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the dialog stays |
| Success | the toasts above |

## Responsive

As under Layout; the footer stacks below 640 px (6.4).

## Accessibility

- The title says what the confirm will do ("Aprovar a compra na Loja C?"); the confirm button repeats the verb ("Aprovar", "Não aprovar"); there is no "Sim" or "OK".
- The summary is plain text read before the field; the difference to the cheapest store is a sentence, not a color.
- The two modes have different titles, so a person who opens one by mistake sees it before confirming.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-9 (a member with `purchase_approval:create` approves: Aprovado) | "Aprovar" |
| AC-10 (rejecting with the note "Compre na Loja B": Não aprovado, the note, the approver; choosing again goes back to Aguardando aprovação) | "Não aprovar"; the helper; the status block of `purchase-request.md` |
| AC-11 (approval turned off: the approver may still decide) | the dialog works whatever the setting is |
| AC-11b (the decision in the bell of who can buy) | the notice sentence |
| AC-17 (approving without the permission, or by an integration key: 403) | the buttons are not drawn without the permission; the 403 state |

## Open points

- The notice is a card of the bell (`system/app-shell.md` 3.3); nothing is sent by WhatsApp or e-mail (user, 2026-12-29, BAL-52).
- The note is optional (the user's answer: "ok"). The helper "Diga ao comprador o que fazer" is the only nudge.
