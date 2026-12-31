# Remover um contrato digitado por engano, and bringing it back (#162)

**Routes:** `/comercial/contratos`, `/comercial/contratos/{id}`, the bell (no new route) · **Layout:** App · **Users:** `contract:read` sees the removed ones; the owner or `contract:delete` removes and brings back · **Company kinds:** farm and grain merchant

Rules: `docs/product/features/contract-by-mistake.md`; `backend/crates/finance/docs/contracts.md`. Patterns: `design-system.md` 6.5, 6.6, 6.9, 6.12. Built: slices 2 and 4.

## Removing

"Remover" (row menu and "Mais ações") is never disabled: a greyed item can't say how to get out. It opens one of two windows.

**A. Nothing known to be in the way** (`ConfirmDialog`, destructive, with `reason`): "Remover o contrato de venda 902/2026 com Empresa B?", "Ele sai da lista de contratos e dos totais. Os dados e as vias assinadas ficam guardados. Dá para trazer de volta em “Situação: Removidos”. As ligações com outros contratos e a troca saem e não voltam. Quem removeu e o motivo aparecem nos avisos."; with a broker, also "O corretor, as comissões e a conta a pagar dele também saem e não voltam." The field "Motivo" is required: empty (the screen) or under 10 characters (the API, `invalid` on `reason`), "Informe o motivo, com pelo menos 10 caracteres." `DELETE /contracts/{id}` with `{reason}`; toast "Contrato removido."

**B. Something is tied** ("Ainda não dá para remover", only "Fechar"): known from `delivered`, `fixed`, `shortfall`, `advance_balance` and `advances`, or because the API refused A with `contract_in_use`. "Desfaça nesta ordem e tente de novo:" and an `ol` with only the steps that apply (`contractRemovalSteps`):

| Step | When | Text | Way there |
|---|---|---|---|
| Baixas | any other step | "Estorne as baixas (pagamentos e recebimentos) das contas deste contrato e das cargas dele." (who can't: "Peça a quem pode estornar as baixas…") | none |
| Reabrir | closed with something tied, or with the charge of its difference | "Reabra o contrato, em “Mais ações”." (not the owner: "Peça ao dono para reabrir o contrato."); with the charge, "A cobrança da diferença fica como Estornada." | none |
| Cargas | `delivered` above zero | sale: "Tire as cargas do contrato: em cada venda, use “Dividir entre contratos” ou cancele a venda."; purchase: "Estorne as compras do contrato." Without `sale:update`: "Peça a quem pode dividir ou cancelar as vendas para tirar as cargas do contrato."; without `movement:create`: "Peça a quem pode estornar as compras do contrato." | "Ver as vendas (compras) deste contrato", with `sale:read` (`purchase:read`) |
| Fixações | sale contract with `fixed` above zero (a purchase's fixação is a purchase) | "Remova as fixações."; without `fixation:delete`, "Peça a quem pode remover as fixações." | on the page, "Ir para Fixações", with `fixation:read` |
| Adiantamento | one not reversed | "Estorne o adiantamento."; for one linked to an existing lançamento, "Desligue do contrato o lançamento ligado como adiantamento."; with both kinds, both. The list doesn't know which kind it is and says the first (who can't: "Peça a quem pode…") | on the page, "Ir para Adiantamentos" |

From the list, one link "Abrir o contrato" takes the place of the ways inside the page. After a refusal the API's message comes first, and at the end "Uma carga dividida e já desfeita ainda conta enquanto o pagamento da parte dela existir."; with nothing known, only the first step.

| Other refusal | Shown in A |
|---|---|
| `contract_has_commission_history` | API's message, "Este contrato não pode ser removido: a comissão é histórico do corretor.", and only "Fechar" |
| `title_has_settlements` (the broker's bill) | API's message, today's hint and "Ver a conta a pagar" (`contract.md`) |
| `period_closed` | API's message and, for the owner, "Reabra o mês em “Fechamento” e tente de novo.", for the others "Peça ao dono para reabrir o mês e tente de novo." |
| `conflict` | API's message; the reason stays typed |
| 404 (somebody removed it first) | the window closes; the list reads again, the page becomes the removed contract's |

**The bell:** "Contrato removido" says "Venda · 902/2026 · Empresa B, por Maria em 10/01/2027. Motivo: Digitado duas vezes." in up to 3 lines (`line-clamp-3`, whole in the accessible name; no reason, no "Motivo"), and leads to the contract's page.

## The list: "Situação: Removidos"

`situacao=removidos`, `status=removed`, after "Encerrados"; "Todos" doesn't bring them. No totals and no margin help. Columns: Contrato (link, number, kind, "{produto} · {safra}") · Removido em · Removido por ("Usuário removido" without a name) · Motivo (2 lines; "Sem motivo registrado"). Row menu: "Ver contrato" and, for who may, "Trazer de volta". On a phone: "Removido por Maria em 10/01/2027" and "Motivo: …". The rows of the view just left are never shown under the columns of the new one: the list loads instead. Empty: `Empty`, "Nenhum contrato removido", "Os contratos que você remover aparecem aqui, caso precise deles de novo.", "Voltar aos contratos" (back to Abertos); with other filters, "Nada encontrado".

## The page of a removed contract

`GET /contracts/{id}` answers a removed contract (`deleted_at`). In `fetchContract`, one place, it becomes a not found (`RemovedContractError`) for every screen that reads a contract to use it (pickers, purchase form, prices, filters, dialogs); only the contract's page shows it, and `/editar` goes to that page.

- Title and kind as always, badge **Removido** (`outline`, `Trash2`); "Mais ações" has only "Ver histórico" (`change_record:read`).
- `Alert` (`info`, `role="status"`): "Contrato removido por Maria em 10/01/2027." (no name: "Contrato removido em 10/01/2027."), "Motivo: …" (or "Sem motivo registrado."), and "Trazer de volta" (`outline`, full width on a phone), or "Para trazer de volta, peça ao dono."
- "O contrato", "Vias assinadas" (open, download, and, with `contract:update`, remove, as in `contract-signed-copies.md`; none is added; "Nenhuma via guardada."), and, in a sale, "Padrão de classificação". Nothing computed (delivered, fixed, margin), no links, advances or troca, and nothing to change.

## "Trazer de volta"

`ConfirmDialog` (default): "Trazer de volta o contrato de venda 902/2026 com Empresa B?", "Ele volta como estava, sem as ligações com outros contratos, sem a troca e sem o corretor. Cadastre de novo o que precisar. As vias assinadas voltam junto."; "Cancelar" and "Trazer de volta" ("Trazendo…"). `POST /contracts/{id}/restore` with the `version` read; toast "Contrato de volta."

| What can go wrong | Shown |
|---|---|
| `contract_number_in_use` | in the window: API's message and "Ver o outro contrato" (the list by that number, Situação Todos) |
| The partner, or another buyer, was removed (`partner_name`, or the `name` of one in `buyers`, is null) | the window opens refused, with only "Fechar": "O cadastro de um parceiro deste contrato foi removido, por isso o contrato não pode voltar. Cadastre o parceiro de novo, se precisar, e digite o contrato outra vez." |
| `contract_partner_removed` (the list sends no `buyers`, or it was removed after the page was read) | the API's message in the window, where only "Fechar" is left |
| `conflict`, 404 | the window closes, the API's message in a toast, and the contract is read again |

## Accessibility and phone

The windows are `alertdialog`s described by their text, steps included; the focus comes back to the menu that opened them, also from A to B; "Ir para…" puts it on the section's heading. After bringing back: the page's title (list and page). Links and buttons of the steps are on their own line, 44 px on a phone. "Removido" is a word with an icon.
