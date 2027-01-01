# Baixar o acerto nas duas companhias (SOC-22)

**Route:** none of its own. A dialog and an estorno on the conta's page (`title.md`) for a conta of origin `intercompany_payable` or `intercompany_receivable`, and a read-only list on `/financeiro/contas/entre-companhias` (`shared-accounts.md`) · **Layout:** App · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/intercompany-payments.md`, "Paying the balance on both sides at once". Every text here is proposed and waits for the user's approval.

## 1. The action

An `outline` button **"Baixar nas duas companhias"** after "Dar baixa", in the conta's header, only when `can_settle_both_sides` is `true` in `GET /titles/{id}` (`settlement:create` and `account:read` in **both** companies, something open). "Dar baixa" stays as it was and settles one side only.

**While the API says what happens to one side alone** (`one_side_settlement` in `GET /titles/{id}`; absent while the server's switch is off, and then nothing here shows):

| Value | On the conta's page | In the dialog "Dar baixa", opened from the page or from the list |
|---|---|---|
| `refused` | "Baixar nas duas companhias" is the main button and comes first; "Dar baixa" becomes `outline` | `info`: "Esta conta também existe na outra companhia. Use “Baixar nas duas companhias” para as duas ficarem iguais. “Dar baixa” serve só com juros, multa, desconto ou cartão de crédito, ou quando a data é anterior à abertura das contas de uma das duas.", with the button "Baixar nas duas companhias" (it asks before throwing away what was typed) |
| `alone`, also when the other company has no account that can pay (none, or only credit cards) | as today | "Esta baixa vale só nesta companhia. O lado da outra não muda." |

The API doesn't know the date yet when it answers `refused`: with a date before every account of one company was opened, it accepts "Dar baixa" on this side. So "Dar baixa" is never hidden, and the notice names the case.

The refusal `settlement_one_side_only` shows the API's message in the dialog, what was filled in stays, and the conta is read again.

## 2. The dialog

`GET /intercompany-settlements/both-sides?title_id=` fills it; skeletons while loading, `ErrorAlert` with "Tentar de novo" on failure.

- Title "Baixar nas duas companhias", description: the conta's. Notice (`Alert` `info`): "O valor sai da conta desta companhia e entra na conta da {companhia}. O acerto baixa nas duas pelo mesmo valor, sem juros nem desconto." (a receber: the money comes the other way).
- "Valor" (starts with what is open in the oldest open parcela; note "Em aberto: {R$}."), "Data" (starts today, never after it).
- A pagar: "Sai da conta (desta companhia)" and "Entra na conta ({companhia})". A receber: "Entra na conta (desta companhia)" and "Sai da conta ({companhia})". No credit card in either; the other company's accounts show only their names, never a balance.
- "Cancelar", "Baixar nas duas" (pending "Registrando…"). Success: toast "Baixa registrada nas duas companhias.", focus on "Parcelas".
- The companies already differ (`differs`): no form, the notice "O valor em aberto deste acerto é diferente nas duas companhias, então ele não pode ser baixado nas duas de uma vez. Nada foi lançado."
- Errors: 422 on a field goes to the field; a closed month, no permission in the other company, a conta changed meanwhile: the API's message in the dialog, what was filled in stays.

## 3. The baixa and its estorno

The baixa has `both_sides`. Under the account's name: "Baixada também na {companhia}". It has no "Corrigir": it is undone whole and paid again.

"Estornar" (`settlement:delete` here; the API also asks for it in the other company) opens a `ConfirmDialog`: title "Estornar a baixa de {data} nas duas companhias?", text "O lançamento de {R$} sai da conta desta companhia e da conta da {companhia}, e o acerto volta a ficar em aberto nas duas. Os comprovantes anexados continuam guardados.", "Motivo do estorno" (required), "Estornar nas duas". Success: "Baixa estornada nas duas companhias."; already undone: "Essa baixa já foi estornada.".

After the other company's data is erased, `both_sides` is absent and the ordinary estorno undoes the side that is left.

## 4. "Acertos com valores diferentes"

A section after the links on "Contas entre companhias", drawn only when there is one: `GET /intercompany-settlements/differing`. Help: "O valor em aberto destes acertos não é o mesmo nas duas companhias. Esta lista só mostra: nada é ajustado sozinho." Each item: "Em aberto aqui", "Em aberto na {companhia}" and the link "Ver a conta". No action.

## Open points

- When `refused` is turned on (the owner's yes to the cases, with these two among them: the other company has no account that can pay, and a date before every account of one company was opened).
- How to put right a pair that already differs.
- Whether the estorno should require a new proof that the money went back. Today it keeps the proofs already attached.
