# Encontro de contas on the title screen

Register and undo on the title (ADR 0048 E4a), and the list of all of them ("The list" below). The row menu of the titles list and the agreement attachment are not built.

## Button

"Encontro de contas" in the title header, only when the title answer has `can_encontro` (an owner, or `settlement:create` with `title:read`, on an open title that can be offset). Without it, nothing shows.

## Dialog

1. Fill: the account of the other kind to offset with (only the ones the server offers; a row an owner must record is disabled for others, with why), the installment when this title has more than one, the amount (suggested: the smaller open one), the date of the agreement, the reason.
2. "Conferir": both accounts with what is open now and what stays open, the date and the reason. "Registrar encontro" or "Voltar".

No account can be offered: "Nenhuma conta para o encontro".

**A bill someone else paid.** The parcela is owed to that person: the title of the dialog names them, and the accounts offered are theirs. When the parcelas of the conta are owed to different people, choosing another one asks for its accounts again and clears the account and the amount, not the date and the reason; a person with none shows the reason in the place of the list. Who isn't an owner sees the row disabled with "Outra pessoa pagou esta conta e tem o valor a receber da companhia. Este encontro de contas precisa ser feito por um dono da companhia.".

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

While an encontro is live, removing the account is disabled with "Estorne o encontro de contas antes." (for who isn't an owner: "Peça a um dono para estornar o encontro de contas antes."), and its settlement line has no "Estornar".

## The list

`/financeiro/encontros-de-contas`, "Encontros de contas" in the menu Financeiro, for who has `settlement:read` and `title:read`. `GET /offsets?purpose=encontro`: date and partner, the two accounts (links) with the reason, the amount, who recorded it and who entered the account to pay, and "Em vigor" or "Estornado" with who, when and why. Filters: the period of the agreement's date (every period by default), "Parceiro", "Quem registrou", "Quem lançou a conta" (both from `GET /offsets/encontro-authors`), "A conta a pagar veio de" and "Situação". "Baixar CSV" (`GET /offsets/export.csv`, the same filters) says above 10,000 lines that it brings only the first ones. Registering and undoing are done on the title.

## Lists, lost answers and amounts

- Candidates come one page of accounts at a time; "Carregar mais contas" adds the next page, and the only line is preselected only when there is no further page.
- "Conferir" fixes what will be sent. After a lost answer "Registrar encontro" resends the same body with the same key and "Voltar" gives place to "Fechar"; a new key only comes from "Registrar outro".
- What an encontro settled reads "Pago por encontro de contas" / "Recebido por encontro de contas", apart from "Pago" / "Recebido"; an account or installment settled only by it reads "Compensada".
- The documents picker offers no encontro row for a receipt.
