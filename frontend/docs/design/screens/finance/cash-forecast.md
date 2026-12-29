# Previsão do caixa

**Route:** `/financeiro/previsao` · **Layout:** App · **Users:** the owner and the manager before a purchase, the financial clerk · **Permission to open:** owner, or `title:read` and `account:read` · **Company kinds:** farm and grain merchant · Read only

Rules: `backend/crates/finance/docs/cash-forecast.md`. Contract: `GET /finance/cash-forecast` (`finance_cash_forecast`).

## Purpose

Before buying, the person sees what will come in and go out by date and **how much can be spent without running out of money**. A payment with a future date is only a forecast: it changes no balance. The texts below are proposed; the user has not read them yet.

## Layout, top to bottom

1. **Header:** "Previsão do caixa" and, with `title:create`, the button "Lançar conta futura" (the form of a new conta a pagar). An expense is foreseen by registering a normal bill with a future due date.
2. **Note** (`Alert` info): "**Previsão. O saldo de hoje não muda.** Conta o que já está lançado e ainda não foi pago nem recebido, pela data de vencimento. A fatura do cartão entra na data em que vence." and "Fica de fora o que ainda não tem valor ou data, como venda sem preço e contrato não entregue, e o que foi estornado ou removido."
3. **Selects:** "Até: 30 dias" (default), 60 dias, 90 dias, 6 meses, 1 ano; "Mostrar por: Dia" (default), Semana, Mês. In the address: `prazo`, `agrupar`.
4. **Amounts not shown** (`Alert` warning, only with `payroll_hidden`): "Há valores que você não tem permissão para ver. Eles não estão nesta previsão, então pode sobrar menos dinheiro do que ela mostra." It never says how much, nor of what.
5. **Three figures:** "Saldo de hoje" (never changed by the switches), "Menor saldo previsto" with its day ("Hoje" or "Em 20/10/2026"), "Saldo no fim da previsão" with the last day. Below: "O menor saldo previsto é o quanto dá para gastar neste prazo sem faltar dinheiro, se tudo for pago e recebido na data." or, below zero, "Pelo que está lançado, vai faltar dinheiro neste prazo."
6. **Atrasado** (only when there is any): one row for each side, with the amount, the link to the list filtered by "Vencidas" and a switch: "Contar o atrasado a pagar" starts on, "Contar o atrasado a receber" starts off. A switch adds its amount to every expected balance, on the client. In the address: `atrasado_a_pagar`, `atrasado_a_receber`.
7. **Por data:** `DataTable` with Data, A receber, A pagar, Saldo previsto; only dates with something due. On a phone each date is a card with the same four values.
8. **Ainda sem valor ou data** (only when there is any the member may read): the counts, never a value, each a link to its list: vendas sem preço, compras sem preço, contratos de venda a entregar, contratos de compra a receber.
9. **Conta de operação desfeita** (only when there is any): A receber and A pagar still open of operations canceled or undone. Never in the forecast.

## States

- **Loading:** `LoadingState`. **Changing a select:** the previous figures stay, dimmed, with `aria-busy`.
- **Error:** the API's message with "Tentar de novo". **Without permission:** `ForbiddenState`, and the menu has no entry.
- **Nothing due:** "Nada a vencer neste prazo"; the figures stay.
- Negative balances use `Money` (minus sign and `text-destructive`), so the sign never depends on color.

## Not here

Customer credits not decided join item 8 with FIN-S2. No chart, export or print until someone asks.
