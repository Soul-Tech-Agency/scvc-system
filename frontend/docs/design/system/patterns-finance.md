# Patterns: parcelas, operations that follow the stock, and the attention strip (sections 6.14 to 6.16)

### 6.14 Parcelas (`InstallmentsField`)

How a conta is split into parcelas. Used by the conta typed by hand (`screens/finance/title-form.md`), the purchase of grain (`purchase-form.md`), and the purchase of supplies (`input-purchase-form.md`); local to `features/finance`.

```
Parcelas
Dividir em [ 3 ] parcelas, a cada [ 30 ] dias, a partir de [ 10/11/2026 ]   [ Dividir ]
+--------------------------------------------------------------------+
| Nº    Vencimento          Valor                                    |
| 1     [ 10/11/2026 ]      [ R$ 7.320,00 ]                          |
| 2     [ 10/12/2026 ]      [ R$ 7.320,00 ]                          |
| 3     [ 09/01/2027 ]      [ R$ 7.320,00 ]             [ Remover ]  |
+--------------------------------------------------------------------+
[ + Adicionar parcela ]
(v) Soma das parcelas: R$ 21.960,00 de R$ 21.960,00
```

- **It always has an expected total** given by the host (the typed "Valor total", or the value of the purchase). The sum of the parcelas must equal it; the API checks too (`installments_total_mismatch`).
- **Starts with one parcela**, with the host's default due date and the whole total. While nobody touched a row it is in automatic mode: it follows the total and the default date. A change in any row, or "Dividir", takes it out of automatic mode.
- **Dividir** (the generator) takes the number of parcelas (1 to 60, a limit of the screen), the interval in days (default 30), and the first due date, and replaces the rows with equal parcelas; the cents left over go to the first parcela. It asks nothing before replacing: the rows are quick to redo. Focus goes to the first row. The three fields are labelled "Dividir em" (suffix "parcelas"), "A cada" (suffix "dias"), and "A partir de" (a `DateInput`), side by side from 768 px and stacked below it, followed by the button "Dividir" (full width at 44 px on phones). The errors sit under their field: "Use de 1 a 60 parcelas." · "Informe o intervalo em dias." (a whole number of 1 or more) · the date messages of 7.5.
- **Rows:** "Nº" is text; "Vencimento" is a `DateInput`; "Valor" is a `MoneyInput`. When a due date loses focus the rows are put in due-date order and the numbers follow (the API numbers them the same way). "Remover" (a `ghost` `sm` button, "Remover a parcela 3") exists while there is more than one row. "Adicionar parcela" adds a row with what is still missing from the total (if above zero) and 30 days after the last due date.
- **The sum line** is text, not a color. While the host has no total yet (its "Valor total" is empty) it is only "Soma das parcelas: R$ 1.840,00", with no icon and no color. With a total it has the icon `CheckCircle2` and the words "Soma das parcelas: R$ 21.960,00 de R$ 21.960,00" when it matches; `AlertCircle` and "Faltam R$ 120,00 para fechar o valor." or "Passam R$ 50,00 do valor." when it does not (`text-destructive`). It updates politely, at most once per second. The form's submit button stays enabled; submitting with a wrong sum focuses the sum line and shows "A soma das parcelas deve ser igual a R$ 21.960,00."
- **Messages:** "Informe o vencimento da parcela {n}." · "Data inválida. Use dd/mm/aaaa." · "Informe o valor da parcela {n}." · "O valor da parcela deve ser maior que zero." Two parcelas on the same date are allowed. A past due date is allowed (a bill registered late).
- **Read-only** (the conta's page): a plain table, no inputs.
- **Phones:** each parcela is a block headed "Parcela {n}" with its two fields stacked and "Remover" at 44 px; the generator's fields stack; "Dividir" is full width. The items of a purchase of supplies (`input-purchase-form.md`) follow the same rule with the heading "Item {n}".
- **Accessibility:** a real table on desktop; every input has a hidden label that names the row ("Vencimento da parcela 2", "Valor da parcela 2"); the sum line is `role="status"`.

### 6.15 Operations that follow the stock

Purchases of grain, sales, withdrawals, and purchases of supplies are born from, or send, a movement of the stock, and each one makes a conta. Their pages share one anatomy, so the clerk reads each of them the same way, and so the person is never left asking "was this charged?".

```mermaid
flowchart LR
    T["Ticket ou movimento do estoque"] --> S["Venda ou retirada"]
    S --> R["Conta a receber"]
    C["Compra de grão"] -->|"move o grão"| M["Estoque"]
    C --> A["Conta a pagar"]
    I["Compra de insumos"] -->|"entradas"| M
    I --> A
    F["Frete"] --> A
    A --> B["Baixa"]
    R --> B
    B --> L["Lançamento na conta"]
```

Anatomy of the detail page (`screens/finance/purchase.md`, `sale.md`, `withdrawal.md`, `input-purchase.md`):

1. **Header:** breadcrumb to the list; title "{Operação} de {produto}" ("Compra de Soja"); the situation badge (6.9). The action the situation asks for is the one `default` button, and it lives in the status block (2), next to the words that explain it; the header repeats it only below 768 px (`md:hidden`), so a desktop page never has two primary buttons (Q102). The rest are in "Mais ações" (`MoreHorizontal`).
2. **The status block, always first:** an `Alert` whose title (`h2`) is the situation in words, with the hidden prefix "Situação: ". Variant by situation: Sem preço, Pendente, and Sem taxa are `warning` and list "O que falta:" with the button that fixes each; Precificada and Taxa definida are `success` and say the value and whose conta it made; Cancelada is neutral and says why when the response has the cause; Desfeita is `warning` and says what to do by hand.
3. **The record** (`dl`), then **Valores** (a table of items or of installments), then **No financeiro** (the conta, as a link with its situation) and **No estoque** (the movement and, when there is one, the ticket), each link shown only to a member who may read the target.
4. **Como corrigir:** plain text by case, with the action when there is one. The records are never edited after they are priced and never removed: a mistake is undone in the stock (`ReverseMovementDialog`, for a purchase, a sale made by a transfer, and a purchase of supplies; "Desfazer lançamento" on the ticket, for a sale or a withdrawal that came from a ticket). The text says which, so nobody has to guess.
5. **Waiting:** 6.13.

### 6.16 Attention strip

An `Alert` (`warning`, `role="status"`) between the page header and the filters, with the title "{Algo} que precisa de você" and one line per kind of case: the count in words and, at the end of the line, a button that sets the list's filters to those cases (and `periodo=todos` where the list has a period, so the whole history of that situation shows). Created for the tickets list (`screens/weighing/tickets.md`) and reused by the finance lists.

- The counts are of the whole company, whatever the filters say, read from `meta.total` of a call with `per_page=1` and no period.
- A line shows only when its count is above 0 and the list is not already filtered to that situation. With every count at 0 the strip is not drawn. The table waits for the counts before leaving its skeleton, so the page does not move under the finger.
- A failed count draws no strip; the list works.
- The strip never says a message was delivered, and never decides anything: it only says where to look.
