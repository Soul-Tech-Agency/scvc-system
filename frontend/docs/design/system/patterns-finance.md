# Patterns: parcelas, operations that follow the stock, the attention strip, quality items, harvest figures, and the stop sign (sections 6.14 to 6.16, 6.21, 6.24, and 6.25)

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

An `Alert` (`warning`, `role="status"`) between the page header and the filters, with the title "{Algo} que precisa de você" and one line per kind of case: the count in words and, at the end of the line, a button that sets the list's filters to those cases (and `periodo=todos` where the list has a period, so the whole history of that situation shows). Used by the finance lists. The tickets list, where it was born, has it in the bell since 2026-12-27 (3.3).

- The counts are of the whole company, whatever the filters say, read from `meta.total` of a call with `per_page=1` and no period.
- A line shows only when its count is above 0 and the list is not already filtered to that situation. With every count at 0 the strip is not drawn. The table waits for the counts before leaving its skeleton, so the page does not move under the finger.
- A failed count draws no strip; the list works.
- The strip never says a message was delivered, and never decides anything: it only says where to look.
- Also used by the list of purchase requests (`screens/procurement/purchase-requests.md`), where each line is drawn only for the member who can act on it (approve, buy, launch the expense).
- Also used by the list of integration keys (`screens/auth/integration-keys.md`), only for the owner: one line per key that shows salaries, with the button that opens it, and a last line that says why.

### 6.21 Quality items (`QualityItemsField` and `QualityItemsList`)

The classification standard of a grain is a list of items in order, each with a limit. It is typed on the sale contract (`screens/finance/contract-form.md`). Local to `features/finance`. `QualityItemsList` is its read-only form, used by the page of a contract and the read-only modes.

**How a limit is written** (the read-only form, and the summary of the list):

| Kind | Reads | Example |
|---|---|---|
| Máximo | "{item}: até {valor} {unidade}", the value with 2 decimals (7.3) and the unit "%", "°C", or "unidades" | "Umidade: até 14,00 %" · "Temperatura: até 40,00 °C" |
| Sim ou não | "{item}: permitido" or "{item}: não permitido" | "Insetos vivos: não permitido" |
| Texto | "{item}: {texto}" | "Tipo de produto: Declarado Intacta" |

There are no minimums: a limit is a maximum, a yes or no, or a text, as the module has it. An item with no limit is not possible.

**The editor.** A group named by its legend ("Padrão de classificação" on the contract), a list of rows, and the button "Adicionar item" (`outline`, `Plus`).

```
Itens do padrão
 1  Item                      Tipo de limite      Limite
    [ Umidade            ]    [ Máximo   v ]      [ 14,00 ] [ % v ]        [^] [v] [lixeira]
 2  Item                      Tipo de limite      Permitido
    [ Insetos vivos      ]    [ Sim ou não v ]    [ Não v ]                [^] [v] [lixeira]
 3  Item                      Tipo de limite      Texto
    [ Tipo de produto    ]    [ Texto    v ]      [ Declarado Intacta ]    [^] [v] [lixeira]
[ + Adicionar item ]  [ Adicionar do laudo ]
```

| Part | Behavior |
|---|---|
| "Item" | `Input`, text, max 200 characters, `autocomplete="off"` |
| "Tipo de limite" | `Select`: Máximo (`maximum`), Sim ou não (`yes_no`), Texto (`text`); a new row is **Máximo** in **%**. Changing the kind keeps the name and clears the limit, with a polite status "Limite limpo: o tipo mudou." |
| Máximo | "Limite": a decimal field (decimal comma, up to 2 places, no minus sign, `inputMode="decimal"`) with a unit `Select` ("%", "°C", "unidades", `percent`, `celsius`, `units`); the value is sent as a decimal string with a dot |
| Sim ou não | "Permitido": `Select` "Sim" or "Não", no default |
| Texto | "Texto": `Input`, no limit shown (10.000 at most) |
| Order buttons | `Subir` and `Descer` (`ghost` icons `ChevronUp` and `ChevronDown`, named "Subir o item 2" and "Descer o item 2"; the first cannot go up and the last cannot go down, and then they are disabled); the order is the order saved and shown. A polite status says "Item 2 movido para a posição 1 de 3." There is no drag-only way |
| Remove | `Trash2` `ghost` button named "Remover o item 2", no confirmation (a row is quick to type again); focus goes to the next row, or to "Adicionar item" when it was the last |
| "Adicionar item" | adds a blank row at the end and moves focus to its "Item" (free text: any name is allowed); at 50 rows it is disabled and the text beside it says "No máximo 50 itens." |
| "Adicionar do laudo" | `outline` button beside "Adicionar item": opens the list of the usual items of a laudo (below) and adds the ones the person ticks, in one go. Disabled at 50 rows, with the same text |
| Empty | a line of `text-muted-foreground`: "Nenhum item." (the screens add their own sentence) |

**Adicionar do laudo (the suggestions, Q116 decided).** Typing the same ten or fifteen names for every grain is the slowest part of setting a standard, so the editor offers the items the user's laudo lists. The list is the app's (a constant in `features/finance`), not the API's; it **only suggests**, and free text stays one tap away in "Adicionar item", because other grains have other items. A `Popover` on a desktop and a bottom `Sheet` on a phone (6.12, title "Adicionar do laudo", hidden description "Marque os itens do laudo que o padrão exige.", search "Buscar item do laudo") holds a `Command` list with a `Checkbox` per suggestion; the footer has "Cancelar" and "Adicionar {n} itens" ("Adicionar 1 item"; disabled while none is ticked). A suggestion the list already has is shown disabled with "Já está no padrão". On "Adicionar", the ticked items are appended in the order of the list below, focus goes to the "Limite" of the first new row, and a polite status says "{n} itens adicionados."

| Suggestion | It adds an item that starts as |
|---|---|
| Umidade · Esverdeados · Total de avariados · Matérias estranhas e impurezas · Ardidos e queimados · Mofados · Queimados · Germinados/imaturos/chochos · Partidos/quebrados/amassados · Fermentados · Insetos vivos | Máximo, in "%" (the new row's default: the person changes the kind or the unit when the grain needs another) |
| Temperatura | Máximo, in "°C" |
| Sementes tóxicas (quantidade) | Máximo, in "unidades" |
| Insetos (sim/não) · Sementes tóxicas/restritivas (sim/não) | Sim ou não |
| Declarado Intacta (soja) | Texto: an item named "Tipo de produto" with the text "Declarado Intacta", as the laudo of soy and the feature's example have it |

A suggestion fills only the name, and the kind, the unit, or the text where the table says so; **never a limit**: the value is always typed (the screens never suggest a number). The names are written as in the table, in sentence case.

Messages (the API's rules, nothing stricter): "Informe o nome do item." · "Use no máximo 200 caracteres." (the name) · "Use no máximo 10.000 caracteres." (the text) · "Este item já está no padrão." (the same name twice, ignoring case and spaces: shown on the second row) · "Informe o limite." · "Use até 2 casas decimais." · "O percentual não pode passar de 100." · "Escolha se é permitido ou não." · "Informe o texto." · "No máximo 50 itens." The screen of a standard adds "Adicione pelo menos um item."

**Phones (< 768 px):** each row is a block headed "Item {n}", its fields stacked at 44 px, and its three buttons in a row below at 44 px; "Adicionar item" is full width. **Accessibility:** a `fieldset` with the legend; every input of a row has a hidden label that names the row ("Nome do item 2", "Tipo de limite do item 2", "Limite do item 2", "Unidade do item 2", "Permitido no item 2", "Texto do item 2"); the order statuses are polite; the errors are tied to their fields.

**On a sale contract** the field also takes the standard of the product, to start from and to go back to; its rules (when it starts from the standard, what is sent, what a permission changes) are in `screens/finance/contract-form.md`.

### 6.24 Harvest figures (`HarvestProductFigures`, `OwnersBalances`)

One product's figures of a harvest, in three groups and in this order: **the result**, **the coverage**, and (optional) **the owners**. Used by the closing form (`harvest-closing-form.md`, mode `preview`) and the closing page (`harvest-closing.md`, `kept`): the same words and layout in both places, so the owner learns to read it once. Local to `features/finance`. In `kept` the links to lists are absent (they would show today's data next to a past picture).

- **The result** is a table: rows Comprado and Vendido with Quantidade (sacas first, kilos under, 7.2) and Preço médio ("R$ 115,50 / sc"), then Ganho por saca and Resultado bruto (the largest figure of the block). A purchase or sale without a price counts in its quantity and is named under it with an icon (`AlertCircle`, `text-warning`): "{x} sc sem preço, fora da média", with a link to the list filtered to that situation in `preview`. Under the result: "Calculado sobre {x} sc: o grão que a companhia comprou e vendeu." (the smaller of the two priced quantities).
- **A missing figure says its cause, never "—":** "sem compras com preço", "sem vendas com preço" (for the average, the gain, and the result), "sem preço de compra e de venda" for both; "Valor muito grande" (7.12) for a result that does not fit. A loss is written with the minus sign in `text-destructive` and the badge **Prejuízo** (6.9).
- **The coverage** is a table with A entregar em contratos de venda, Estoque da companhia na safra, and A receber em contratos de compra, then a status line: the badge (6.9), the sentence ("Faltam 500,00 sc para cobrir as vendas", "500,00 sc sem destino", "Coberto"), and, only when grain is missing, the sum written as text ("2.000,00 − (1.000,00 + 500,00) = 500,00 sc"), never recomputed.
- **The owners** (`OwnersBalances`) is a table grouped by Da casa (the company and the sócios) and Terceiros, with one row per owner (name, quantity), the totals of each group, and Total no silo. "Estoque da companhia" is the company's own; "Parceiro removido" when the name is gone. Under it: "Da casa: a companhia e os sócios." and, for an owner of the company, the link "Mudar os sócios" (`/financeiro/configuracoes#socios`; absent in `kept`, where the group is the sócios' of the closing's day). Without `stock_balance:read` the group is replaced by the line "Quem tem grão no silo aparece para quem pode ver os saldos do estoque."
- **A note on rounding** closes the page that shows it: "Os preços são brutos: antes do Funrural e sem frete, secagem nem comissões. O resultado usa as médias exatas, por isso pode diferir em centavos da conta feita com as médias mostradas."
- **Accessibility:** real tables with hidden captions and `th scope`; row-group headers for Da casa and Terceiros; every quantity with its unit and every price with "R$" and "/ sc"; the coverage state is a badge with an icon and a word.

### 6.25 The stop sign and the risk (`screens/finance/receiving-capacity.md`)

Two blocks for a state the person must not miss, drawn from a live figure. The page that drew them was removed (user, 2026-12-24); the pattern (a solid alarm) stays here because it may be used again.

| Block | Component | When | Text |
|---|---|---|---|
| **The stop sign** | `Alert` with `bg-destructive text-destructive-foreground border-destructive` (a solid fill, the strong color with its foreground, 2.1), icon `OctagonX` 24 px, `role="alert"`, title as `h2` in `text-2xl` and 700 (`text-xl` below 640 px) | the live figure is below its limit | "SEM CAIXA — NÃO RECEBA", then a sentence with the shortfall |
| **The risk** | `Alert` `warning`, icon `TriangleAlert`, `role="status"`, title as `h2` in `text-lg` and 600 | the terms make the company pay before it receives | "RISCO — você paga antes de receber", then a sentence with the folga |

- **At most one stop sign per page**; the risk goes under it when both show. They are page content, not toasts, and cannot be dismissed: they go away when their cause does.
- **Written in capitals as the owners asked** (the exception of 2.2 and 11, Q149): typed in capitals, not made capital by CSS. These two strings are the only ones in the system.
- **Contrast:** `destructive-foreground` on `destructive` is about 6:1 (light) and 7:1 (dark), 2.1.
- **A live figure** shows the time of its last read ("Atualizado às 14:32"), reads again by itself every 60 seconds while the tab is visible and on window focus, and when a read fails keeps the old figures with their time under an `Alert` `warning` "Não foi possível atualizar", never half-hidden. A change of state is announced once, politely ("Atenção: agora a capacidade está abaixo de zero. SEM CAIXA — NÃO RECEBA." / "A capacidade voltou a ser positiva."); the time itself is not a live region.
- **A page of blocks:** a page that will grow in figures is a stack of independent `section`s, each with an `h2`, its own empty and `null` text, and no dependence on its neighbors; a new figure is a new block (`receiving-capacity.md`, "The blocks").

## Long descriptions in a line

A description goes up to 10,000 characters (`docs/product/features/texts-without-limit.md`). In lists, dialogs, page titles, breadcrumbs, options, and accessible names it goes through `shortText` (`features/finance/lib/text-limits.ts`): 200 characters, then "…". The record's page and the form show it whole. A record without a page (an entry, a card charge) shows it whole in its line to who can't open its edit form; accessible names stay cut.
