# Encontro de contas on the title screen

Register and undo only (ADR 0048 E4a). The list of all encontros, its filters, the CSV, the row menu of the titles list and the agreement attachment are not built.

## Button

"Encontro de contas" in the title header, only when the title answer has `can_encontro` (an owner, or `settlement:create` with `title:read`, on an open title that can be offset). Without it, nothing shows.

## Dialog

1. Fill: the account of the other kind to offset with (only the ones the server offers; a row an owner must record is disabled for others, with why), the installment when this title has more than one, the amount (suggested: the smaller open one), the date of the agreement, the reason.
2. "Conferir": both accounts with what is open now and what stays open, the date and the reason. "Registrar encontro" or "Voltar".

No account can be offered: "Nenhuma conta para o encontro".

| Answer | Shown |
| --- | --- |
| `invalid`, `settlement_exceeds_installment` | on the field |
| `period_closed` | on the date, with how to go on |
| `conflict` | alert with "Atualizar" |
| lost answer | alert; "Registrar encontro" again sends the same `Idempotency-Key` |
| already saved, other refusals | alert with "Fechar" |

## "Encontros de contas" section

Every encontro of the title, live and reversed: date, amount, installment, the other account (link), reason; a reversed one has "Estornado", who, when and why. "Estornar" only for an owner, on a live one.

## Reversal dialog

Reason of 10 to 200 characters. Says both accounts open again. A purged partner: says the typed reason won't be kept. A closed month refuses.

While an encontro is live, removing the account is disabled with "Estorne o encontro de contas antes.", and its settlement line has no "Estornar".
