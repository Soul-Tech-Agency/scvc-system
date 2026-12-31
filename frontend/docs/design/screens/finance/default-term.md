# Piece of screen: the default term of a purchase or sale without a contract (FIN-02)

**Where:** the purchase form, the two price dialogs (purchase "Definir preço", sale "Definir comprador e preço"), "Dividir entre contratos", a "Venda" of the stock's "Registrar movimento" (the date only), and "Configurações do financeiro", section "Prazos de pagamento" · **Users:** purchasing and sales clerks; only an owner of a companhia changes the terms · **Rules:** Default term in `backend/crates/finance/docs/stock-and-pricing.md` · **Status:** built.

The screen never works a due date out (it can't count holidays): it shows what `GET /finance/default-due?on={date}` answers.

## Rule on screen

| Case | "Vencimento" starts as |
|---|---|
| Sale without a contract | the buyer's term, from the day of the sale |
| Purchase without a contract | the producer's term, from the day of the purchase |
| Price given on another day (both dialogs, and the part without contract of a split) | the term from the later of the two days: the screen asks with `on` = today |
| "Venda" to a producer in the stock's "Registrar movimento" | no field, only the line: the buyer's term from the day of the sale, also for a backdated one |
| Term empty or 0 (`null`) | the day of the operation |
| A typed price for a sale already split ("Definir comprador e preço") | the date of the conta it replaces, as the server keeps it: the part without contract's, else the only date among the contracts'; with different dates, or none, the term from today |
| With a contract, parcelas, fixação, retirada, frete | unchanged; no field, no mention of the setting |

Bills that exist never change.

## The field

```
| Como pagar                                                        |
| (•) Uma conta, no vencimento   ( ) Parcelar                       |
| Vencimento                                                        |
| [ 17/03/2026 ]                                                    |
| A conta a pagar vence em 17/03/2026: 5 dias úteis depois da       |
| compra, o prazo padrão da companhia.                              |
| Mudar o prazo padrão                                              |
```

- `DateInput` "Vencimento" (`components/due-date-field.tsx`; the reading and the sentences are in `components/shared/due-date.ts`, because the stock's form uses them too), only without a contract, with a price and for a single conta: under "Como pagar" in the purchase form, under the price in the dialogs.
- Errors: "Informe uma data." · "Data inválida. Use dd/mm/aaaa." · "O vencimento não pode ser antes da data da compra." (da venda) · from the API: `invalid` on `due_on`.
- While nobody typed, it follows the day of the operation. Once typed, it stays, also through "Parcelar" and back.
- **The date shown goes with the price, always** (`due_on`), typed or not, so what is saved is what the person saw. While the default is loading or could not be read and nothing was typed, nothing is sent and the server works out the same date.
- "Parcelar": the first parcela starts on the default date.
- After a lost answer the date sent stays in the field as typed, and the resend carries the same body even if the term changed meanwhile.
- In the purchase form, "Resumo" and its spoken summary carry the same date.

**The due line** (`aria-describedby` of the field; "A conta a receber" and "da venda" for a sale; "de hoje" for a price given on another day):

| Situation | Text |
|---|---|
| default | "A conta a pagar vence em {data}: {n} dias úteis depois da compra, o prazo padrão da companhia." (1: "1 dia útil") |
| typed, another date | "A conta a pagar vence em {data}. O padrão seria {padrão}." with the button "Usar o padrão" (`link`), which restores it and focuses the field |
| no term | "A conta a pagar vence em {data da compra}." |
| the date of the conta replaced | "A conta a receber vence em {data}, como já estava."; typed, another date: "A conta a receber vence em {data}. Antes, vencia em {data de antes}." with the button "Voltar para {data de antes}" |
| the date has passed | adds the warning "Essa data já passou: a conta nasce vencida. Confira." (words and icon); it doesn't stop the save |

Under the line, for an owner of a companhia while the default is in use: "Mudar o prazo padrão" (no term: "Definir um prazo padrão"), to `/financeiro/configuracoes#prazos` in another tab, because a link that leaves a form loses what was typed. Nobody else sees it, and a farm has no such settings.

## The other places

- **A sale that already had its price and gains its buyer:** the date is only shown; `due_on` goes only with a price.
- **"Dividir entre contratos", the part without contract:** the due date of the conta that part already has; without one, the date of the contract that leaves the sale whole; otherwise the default (`sale-split.md`). No date when that conta has nothing left to fall due (received, compensada, não cobrada).
- **A "Venda" of the stock's "Registrar movimento"** (`../inventory/movement-form.md`): under "Preço por saca", the line of the default or of no term, and the warning of a date that has passed. The movement carries no due date, so there is nothing to type: it is changed on the conta, after. Nothing shows where the price isn't typed, because the sale may stay without one, nor when the date can't be read.
- **"Desfazer a divisão desta venda?"** (a typed price over a split): "…com o preço digitado para o ticket todo, vencendo em {data}."

## The settings section

```
| Prazos de pagamento                                                |
| Contam de segunda a sexta, sem os feriados nacionais (...)         |
| Prazo do comprador [ 5 ] dias úteis                                |
| Depois da venda sem contrato, em quantos dias úteis vence a conta  |
| a receber. Em branco, vence no dia da venda.                       |
| Prazo do produtor  [ 5 ] dias úteis                                |
| Depois da compra sem contrato, em quantos dias úteis vence a conta |
| a pagar. Em branco, vence no dia da compra.                        |
| Prazo da cobrança de isenção [   ]                                 |
| Os prazos do comprador e do produtor valem para as próximas        |
| compras e vendas sem contrato, e dá para mudar a data em cada      |
| uma. Se o preço vier dias depois, o prazo conta do dia do preço.   |
| Contas que já existem não mudam. Contratos e retiradas não usam    |
| estes prazos. O assistente também os usa para dizer quanto grão    |
| a companhia ainda pode receber.                                    |
```

## States

| State | What the user sees |
|---|---|
| Default on its way | the field empty and usable, "Calculando o vencimento…"; saving doesn't wait |
| Could not be read | the field empty and usable, "Não foi possível ver o prazo padrão. Sem uma data aqui, o vencimento é calculado ao salvar." and the button "Tentar de novo"; on the split page, "Não foi possível ver o vencimento: ele é calculado ao salvar." |
| Forbidden | cannot happen: any member reads the route |

## Phone and accessibility

At 360 px the field is full width with 44 px, the line wraps, and the link and the buttons are on their own line with 44 px. The line describes the field; the link and the buttons stay out of the description. A changed date is announced by the form's polite status.

## Choices

- Never disabled: a slow or failed reading must not stop anybody from saving.
- The link opens another tab and is only for an owner of a companhia.
- The origin of the date is shown while registering, not stored on the conta.
- Retiradas keep the day of the retirada (FIN-03).
