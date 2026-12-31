# Dívidas de grão: when quirera is owed ("Doação" and "Cobrar")

**Route:** `/estoque/dividas-de-grao`, tabs "Em aberto" and "Histórico" · **Layout:** App · **Users:** the owner acts; who has `stock_balance:read` reads · **Company:** as every grain debt

Feature: `docs/product/features/residue-debt-money.md` (#160; user, SOC-09). Rules: `backend/crates/inventory/docs/stock-balances.md` (Grain debts).

Only what changes on a residue debt (`is_residue`). Grain and the other products keep their texts, and there is no new screen or component.

## Built: "Doação"

"Doação" is "Não cobrar" under another name: same dialog (`GrainDebtWaiveDialog`), same request (`POST /grain-debts/waive`).

| Where | Text |
|---|---|
| Row menu, title and confirm of the dialog | "Registrar doação" |
| Explanation, after the line of the debt | "A quirera sai do estoque da companhia como doação: não há venda nem conta a receber. Dá para estornar pelo Histórico." |
| Quantity, in kg, with the sacas beside | "Quantidade doada", and under it "No máximo 1.200 kg (20,00 sc)." |
| Missing reason | "Escreva o motivo da doação (pelo menos 10 caracteres)." |
| Toast | "Doação de 1.200 kg de quirera a João registrada. A dívida foi encerrada."; of a part, "… Ficam 600 kg em aberto." |
| Note "Cobrada em grão" of the row, and its tooltip | "Por enquanto a quirera é cobrada só em grão.", for the owner only, while `actions.charge` is `false` |
| Badge in the history | "Doação" (`outline`, `Gift`) |
| History, for screen readers | "Doação: 1.200 kg · {motivo} · Maria, 10/01/2027" |
| Undo: title, and name of the button that reads "Estornar" | "Estornar a doação" |
| Toast of the undo | "Doação estornada. A quirera voltou ao estoque da companhia." |
| Filter "Ação", option and chip, for every product | "Não cobrado ou doação" (`waived`) |

**The history follows `is_residue` in its entries**, read at the moment of the request. Nothing is rewritten: every old "Não cobrado" of quirera reads "Doação", with its quantity, reason, person and date, and one already undone reads "Doação" and "Estornado".

## Built, closed by the server: "Cobrar"

The screen has no switch of its own: it follows `actions.charge`, which the server keeps `false` for residue while `RESIDUE_DEBT_CHARGE_ACTIVE` is off. When it is `true`, the row shows the existing "Cobrar" in place of the note. `GrainDebtChargeDialog`, in two steps as for grain, with these differences:

| Field | Residue | API |
|---|---|---|
| "Quantidade a cobrar" (required, all) | in **kg**; under it "600 kg (10,00 sc). No máximo 1.200 kg (20,00 sc)." and "Cobrar tudo"; more than the debt, "A quantidade passa da dívida em aberto: 1.200 kg." | `quantity` |
| "Preço por saca" (required, empty) | under it, tied to the field, "A lousa não tem preço de quirera. Digite o preço."; no board read, no "Usar a lousa", no below-board alert | `price_per_sack` |
| "Vencimento" (required, today, up to 1 year) | as today | `due_on` |

- Summary: "Será vendido do estoque da companhia para João: 1.200 kg (20,00 sc) × R$ 30,00 por saca = R$ 600,00 a receber, vencendo em 10/02/2027. A dívida de João fica quitada."; of a part, "João continua devendo 600 kg."
- Second step, history ("Cobrada", "R$ 30,00 / sc", "conta a receber") and "Por enquanto esta cobrança não pode ser estornada. Confira quantidade e preço." as today. Toast of the undo: "Cobrança estornada. A quirera voltou ao estoque da companhia."
- What the server refuses in the quantity (`grain_debt_exceeded`, and `insufficient_stock` with some quirera or with none) takes the owner back to the first step: its sentence beside "Quantidade a cobrar", the focus there, and everything typed kept. Under the two of stock, the links "Ver o saldo da companhia" and "Registrar movimento". The `Alert` with "compre o grão" is only for grain.
- Nothing is said of the company's stock before the answer: "ficaria em −…" is only for grain, which may go below zero.

## States

| State | What the user sees |
|---|---|
| Loading, empty lists, list errors, `ForbiddenState` | as today |
| Not the owner | no "Cobrar", no "Registrar doação", no "Estornar", no note |
| 422 `insufficient_stock`, `period_closed`, `grain_debt_*`; 403 | the API's message in an `Alert` inside the dialog, and in "Cobrar" the ones of the quantity beside it (above); what was typed stays; nothing was written |
| Any other failure | a toast; the dialog stays open with what was typed |

## Phone and accessibility

360 px: today's cards and dialogs. "Doação", "Não cobrado" and "Cobrada" differ by text and icon, not by colour. Focus, Escape and the return to the button are the ones of `ConfirmDialog`.

## Choices

- "Por enquanto … só em grão": "nunca" stopped being true (SOC-09), and the note names no date.
- The pages of a movement keep "Dívida de grão não cobrada" and "este “Não cobrado”": a movement doesn't say that it is of residue.
- No "o estoque da companhia ficou em …" after a donation while the server refuses to leave the company's quirera below zero (Q1 of the feature).
