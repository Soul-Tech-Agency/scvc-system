# "O que mostrar": the measure picker and the formula builder

**Not a route.** The central block of `card-editor.md` (`FormulaBuilder`, feature-local to `features/dashboard`). **Users:** any member. **Backlog:** #80 S1 (AC-4, AC-8, AC-8a, AC-8b, AC-9 to AC-14, AC-17).

Rules: ADR 0030 D2 (the tree, its limits), D3 (the catalog, the parameters, the current harvest per crop and type), D5 (units), D7 (48 source reads). Pickers: `design-system.md` 6.12.

## Purpose

Let a member say "show me this number" in one pick, and, when they want, "combine it with another" with **+, −, ×, ÷**, fixed numbers and groups, without ever typing a formula. The member sees a list of rows in plain words and, below it, **how the account is read** in one sentence. The builder produces the stored tree (D2); the member never sees the tree.

**Progressive disclosure.** A new card opens with **one** measure row and nothing else. The button "Combinar com…" is what reveals operations. A one-measure card therefore looks like a form, not like a calculator.

## Anatomy

One measure (the common case):

```
O que mostrar
Número      [ Estoque                         v ]
Produto     [ Soja                            v ]
Safra       [ Safra atual                     v ]
Tipo        [ Todas as safras em andamento    v ]
Estoque     [ Da companhia                    v ]   (owner)
[ Combinar com…  v ]
```

A formula (Caixa projetado):

```
O que mostrar
1.            [ Saldo das contas ................ v ]   Conta bancária ou caixa [ Todas as contas e caixas v ]
2.  [+ mais ] [ A receber em aberto ............. v ]   Vencimento até [ dd/mm/aaaa ]
3.  [− menos] [ A pagar em aberto ............... v ]   Vencimento até [ dd/mm/aaaa ]
                                        [Subir][Descer][Remover]  (each row)
[ Combinar com…  v ]

Como a conta é lida
Saldo das contas + A receber em aberto − A pagar em aberto
3 de 12 números
[!] Atenção: este card combina unidades diferentes (R$ e sc).     (only when it does)
```

- A `fieldset` with the `legend` "O que mostrar". The rows are an ordered list (`ol`); each row is a block with the **operation** (rows 2 and on), the **term** (a measure, a fixed number, or a group), the term's fields under or beside it, and the row's three icon buttons.
- **Operation** (`Select`, 140 px, never on the first row): "+ mais", "− menos", "× vezes", "÷ dividido por". The accessible name is "Operação antes do número 2". The default for a new row is "+ mais".
- **Term types:** "Número do sistema" (a measure, below), "Valor fixo" (a typed number), "Grupo entre parênteses" (rows inside, indented, with a left border; the same row anatomy, one level deeper).
- **"Combinar com…"** is a `DropdownMenu` button (`outline`) with three items: "Outro número do sistema", "Valor fixo", "Grupo entre parênteses". It adds a row at the end of the current group (or of the card) with "+ mais" and moves focus to the new row's first control (the measure picker, the fixed-number input, or the group's first row's picker). Inside a group, a button "Combinar com…" at the group's end does the same for that group.
- **Row buttons:** `Subir` (`ChevronUp`), `Descer` (`ChevronDown`) and `Remover` (`Trash2`), `ghost` icon buttons named "Subir o número 2", "Descer o número 2", "Remover o número 2" (and "… do grupo 3" inside a group), with a `Tooltip` on desktop; the first row cannot go up and the last cannot go down; the first row's operation is not shown, and when the first row is moved, the operation of the row that becomes first is hidden and the operation of the row that left the top keeps the default "+ mais". Removing sends focus to the next row, or to "Combinar com…" when it was the last. **No confirmation** to remove a row (quick to add again; as 6.21). Removing the last remaining row leaves one empty measure row (the card is never without a term). A polite status says "Número 2 movido para a posição 1 de 3."
- **The readout "Como a conta é lida"** (`FieldDescription`, `text-sm`) appears from two rows on: the whole account in the member's words, with the group parentheses and the **implicit parentheses of the precedence** added ("Saldo das contas + (Estoque × 2)"), the same sentence the card shows under its value (`card.md`). It is the member's check that the account is what they meant. Showing the precedence parentheses is decided (Q-H8, the user).
- **The counter** "3 de 12 números" (the 12-leaf limit, D2) is a muted line; at the limit "Combinar com…" is `disabled` and the line reads "A conta chegou ao máximo de 12 números."

## The measure picker ("Número")

`Popover` + `Command` (a combobox, 6.12), searchable by typing; below 640 px a bottom `Sheet` with the same `Command`. The options are **only** the metrics of `GET /dashboard/catalog` (the member may read them and the company's kind and modules have them), grouped under headings by the module's words (the grouping is the screen's, from the metric id):

| Group | Measures (pt-BR, as the catalog names them) |
|---|---|
| Dinheiro | Saldo das contas · A receber em aberto · A pagar em aberto · Vencidos a receber · Vencidos a pagar |
| Estoque | Estoque · Saldos negativos (quantidade) |
| Contratos | Contratos: a entregar · Contratos: a receber · Contratos sem via assinada |
| Posição da safra (cerealista) | Comprado · Vendido · Descoberto · Preço médio de compra · Preço médio de venda |
| Recebimento e lousa (cerealista) | Capacidade de recebimento · Preço da lousa em vigor |

- Each option shows the name and, in muted text on the right, the **unit** ("R$", "sc", "R$/sc", "quantidade"), so the member knows what they are choosing before they combine units.
- The group headings are only "Posição da safra" and "Recebimento e lousa" (the "(cerealista)" above is a note for the team, not on screen). A farm sees neither group: its "Posição da safra" (#58) is **not a dashboard measure in S1** (U-2), so no position, no average price, no capacity and no lousa. "Contratos: a receber" is not offered to a farm; "Contratos: a entregar" is (by hand, 2026-11-26).
- The trigger shows the chosen name; empty: "Escolha o número". Required: "Escolha o número que o card mostra."
- A **stored** metric the member can no longer read is shown in the trigger with its name from the stored id and a `Lock` icon and the muted text "Você não pode ver este dado agora."; it stays editable only by changing it to another measure or removing the row.
- Changing the measure of a row keeps the fields that the new measure also has (product, harvest, type) and clears the others, with no message.

## The filters of each measure

The fields appear **under the picker**, in this order, only the ones the measure takes (the catalog's `params`). Labels are above the controls.

| Measure | Fields (label · control · default) |
|---|---|
| Saldo das contas | **Conta bancária ou caixa** · `Select` · "Todas as contas e caixas" (`account_id` absent) |
| A receber em aberto, A pagar em aberto | **Vencimento até** · `DateInput` (dd/mm/aaaa, optional; help: "Deixe em branco para somar tudo que está em aberto.") · empty |
| Vencidos a receber, a pagar; Saldos negativos; Contratos sem via assinada | none (the line "Sem filtros." in muted text) |
| Estoque | **Produto** · `ProductCombobox` · none, **required** ("Escolha o produto.") · then, for a grain product: **Safra**, **Tipo da safra** · then **De quem é o estoque** · `Select` "Da companhia" / "De terceiros" · "Da companhia" · then, for a grain product: **Unidade** · `Select` "Sacas (sc)", "Quilos (kg)", "Toneladas (t)" · "Sacas (sc)" |
| Contratos: a entregar, a receber | **Produto** (grain products only), **Safra**, **Tipo da safra** |
| Posição (Comprado, Vendido, Descoberto), Preço médio de compra e de venda | **Produto** (grain products only), **Safra**, **Tipo da safra** |
| Capacidade de recebimento | **Produto (opcional)** · "Sem produto, mostra o total em reais. Com produto, mostra as sacas." · empty |
| Preço da lousa em vigor | **Produto** (grain products only) |

A product that is **not grain** (diesel, adubo) has no "Safra" nor "Tipo da safra" (the API refuses them with 422): the fields are not shown, and for "Estoque" its unit is the product's own label (the "Unidade" field is hidden; a muted line says "Em {unit_label}.").

### Safra and tipo da safra (AC-8, AC-8a, AC-8b)

**Safra** (`Select`; the harvests of the product's crop from the catalog, 6.12):

- First option, the default, **"Safra atual"** with the description "Muda sozinha quando a safra seguinte começa."
- Then the crop's harvests, as `HarvestSelect` shows them: name, then the period and the type ("01/09/2026 a 31/08/2027 · 1ª safra"), newest first. A fixed harvest never moves (AC-8). With a fixed harvest the "Tipo da safra" field is not shown.

**Tipo da safra** (`Select`, only with "Safra atual"):

| Option | Meaning | Shown when |
|---|---|---|
| "Todas as safras em andamento" | the card lists one line per harvest in progress (AC-8a) | **only** while the card has **a single term** (a one-measure card). It is the default there |
| "1ª safra (verão)" | `season: first` | always |
| "2ª safra (safrinha)" | `season: second` | always |
| "3ª safra (inverno)" | `season: third` | always |
| "Sem tipo" | `season: none`: the harvest of the crop with no type (most harvests in production) | always |

- Under the field, a muted line resolves **today**: "Hoje: Soja 2026/27." / "Hoje: nenhuma safra em andamento." (from the catalog's `current` flag and `season`, so the member sees what the card will read; for "Todas…" it lists the harvests in progress: "Hoje: Milho 2026/27 e Milho safrinha 2027."). This line is information, not a promise: the harvest moves with the calendar.
- **In a formula (two or more terms), the type is required** (AC-8b, U-1). The option "Todas as safras em andamento" disappears; a term that had it gets **no value** and the field error **"Escolha o tipo de safra para {produto}."** (with the product's name; "este produto" when the name is not known). The error shows when the second term is added (on that term, with the `Select` marked invalid and focus left where it is), and again on "Salvar card" (focus on the first such field). "Sem tipo" is a valid, deliberate choice. Under "Sem tipo" a help line: "Para a safra cadastrada sem tipo. O card continua lendo essa safra mesmo quando começar outra do mesmo produto."
- Going back to a single term (removing the other rows) makes "Todas as safras em andamento" available again but never changes the value the member had chosen.
- The type is asked **always** in a formula, even when the crop has one harvest in progress (AC-8b: the saved card never breaks when a new harvest starts).

### Product pickers

`ProductCombobox` (6.12) with `only` grain where the table says so; the catalog's `products` give the picker its `grain` and `crop`, so the screen knows when to show the safra fields. Without `product:read` the catalog's list is empty (ADR 0030 D4): the field is `disabled` with the line "Você não tem permissão para escolher produtos." and the measure cannot be saved; the card editor still lets the member pick the measures that need no product.

## A fixed number ("Valor fixo")

- `Input` `inputMode="decimal"`, label "Valor fixo", placeholder "0,00", right-aligned, `tabular-nums`; pt-BR: the comma is the separator, the dot groups thousands (typed dots are dropped); an optional leading minus; up to **13 digits before the comma and 6 after** (D2).
- Examples in the help line: "Por exemplo 0,10 para dez por cento, ou 2 para dobrar."
- Messages: invalid ("1,2,3", letters): "Digite um número, por exemplo 0,10."; too long: "Use até 13 dígitos antes da vírgula e até 6 depois."; empty: "Informe o valor fixo."
- Sent as the decimal string with a dot (`{ "const": "0.10" }`), no float, never rounded by the screen.
- A fixed number has no unit: × or ÷ by it keeps the other term's unit; + or − of a fixed number with another unit is the mixed-units case (the warning, not an error).

## The groups ("Grupo entre parênteses")

A group is a row whose term is a list of rows (the same anatomy, indented). It exists to change the order of the account: "(Saldo das contas + A receber em aberto) ÷ Estoque da companhia". Rules:

- The limit is the **tree's depth, 5** (ADR 0030 D2), not a count of groups: the tree the builder makes (below) spends one or more levels on each group and on each mix of × ÷ and + −. `rowsToFormula` measures the depth of the tree it would send; when one more group would pass 5, "Grupo entre parênteses" is `disabled` in the menu with the line "A conta chegou ao máximo de níveis de grupo." (so the real number of nested groups may be lower than 5; whether the tree's depth counts the leaf is a question for the Architect, the screen counts it conservatively until answered).
- A group with one row is allowed but pointless; the readout shows it without parentheses. An empty group is invalid: "Fórmula incompleta: o grupo está vazio."
- The group's header reads "Grupo" with the row buttons of any row; its own "Combinar com…" is at its end.

## Validation (AC-13)

Validated on each field's blur and on "Salvar card"; **nothing is saved until the formula is valid**. The messages are in `FieldError` at the row, in the member's words; the first one is the only one that moves focus.

| Case | Message | Where |
|---|---|---|
| No measure chosen in a row | "Escolha o número que o card mostra." (first row) · "Fórmula incompleta: falta um número depois de {operação}." (a later row, with the symbol: "× ", "÷ ", "+ ", "− ") | the row's picker |
| Group with no row | "Fórmula incompleta: o grupo está vazio." | the group |
| Required filter missing | "Escolha o produto." · "Escolha a safra." | the field |
| Formula without the type of the harvest | "Escolha o tipo de safra para {produto}." | the "Tipo da safra" field |
| Fixed number | see above | the input |
| More than 12 numbers | "A conta tem números demais. O máximo é 12." | the builder's footer |
| Tree deeper than 5 (API 422 `cards/{i}/formula`, or the client's own count) | "A conta tem grupos demais dentro de grupos." | the builder's footer |
| A harvest or type on a product with no harvest (API 422 backup; the fields are not shown for such a product) | "Este produto não tem safra." | the builder's footer |
| More than 8 terms joined by + (or by ×) at one level | "Não dá para somar mais de 8 números de uma vez. Use um grupo." / "… multiplicar mais de 8 …" | the level's footer |
| The API's 422 on the formula | its `message` as it comes | the builder's footer |
| The panel would need more than 48 source reads (422 on `cards`) | "O painel tem dados demais para calcular de uma vez. Remova alguns cards." | `Alert` at the top of the editor (`card-editor.md`) |

"Fórmula incompleta" is used only when the account has an operation with nothing after it: the builder cannot produce an operator with no operand, so the message is shown when a row exists with no term chosen.

## How the rows become the stored tree (for frontend-dev)

The member's rows are a flat list per group of `term op term op …`. The builder converts it, with the **usual precedence (× and ÷ before + and −)**, to the stored tree (D2), choosing shapes that keep the depth under 5:

1. Split the list at each `+` or `−` into **additive terms**; each additive term is a chain of factors joined by `×` and `÷`. The first term of a group has no sign (`+`).
2. A chain of factors `f1 × f2 ÷ f3 ÷ f4 × f5` becomes `div( mul(numerators…), mul(denominators…) )`: the numerators are the factors joined by `×` and the first factor, the denominators those that come after a `÷`; one factor alone is that factor, and a single-element `mul` is replaced by its element (`mul` and `add` need 2 to 8 arguments; `sub` and `div` exactly 2). With no denominators it is just `mul(…)`.
3. The additive terms become `sub( add(positives…), add(negatives…) )` (positives are the first and those after `+`; negatives those after `−`); with no negatives it is `add(positives…)`; with a single positive it is that term; a single term alone is itself.
4. A group is the same conversion applied to its rows, used as one factor or one additive term.
5. A constant is `{ "const": "0.10" }`, a measure `{ "metric": "<id>", "params": { … } }` with only the params the measure takes.
6. A "one measure" card is the leaf itself (no `op`). **Params:** `harvest` is `"current"` or the harvest id; `season` is sent with "current" only, and always in a formula for a grain product (`none` for "Sem tipo"); a one-measure card with "Todas as safras em andamento" sends **no** `season`.
7. The result is shown **only** through the readout; if the API answers 422 for a limit (depth, leaves, 8 arguments) the message of that table appears in the footer.

An example. The member's rows "Saldo das contas, + A receber em aberto, − A pagar em aberto" are `sub( add(account_balance, receivable_open), payable_open )`. The rows "A receber em aberto, × 0,10" are `mul( receivable_open, const 0.10 )`.

## The units warning (AC-11)

When the preview answers with `warnings: [mixed_units]` (or the screen can tell from the catalog's units that a formula mixes them), an `Alert` `warning` under the readout says **"Atenção: este card combina unidades diferentes (R$ e sc)."** with the units of the answer (`R$`, `sc`, `kg`, `t`, `R$/sc`, "quantidade", the product's label). It does not block saving. The cases that are **not** a warning (AC-11): same unit with + or −; × or ÷ by a fixed number; R$ ÷ sc (= R$/sc); sc × R$/sc (= R$). The member is not told these are fine; the preview just shows the result with its unit.

## Components

`fieldset`/`legend`, `Select`, `Command` with `Popover` (and `Sheet` bottom on phones), `ProductCombobox`, `HarvestSelect`-style options, `DateInput`, `Input` (the fixed number, a decimal mask), `DropdownMenu` ("Combinar com…"), `Button` `ghost` icon, `Tooltip`, `Alert`, `FieldError`, `FieldDescription`. Feature-local: `FormulaBuilder`, `TermRow`, `MeasureCombobox`, `MeasureFilters`, `SeasonSelect` (the type of the safra, with "Todas…" and "Sem tipo"), `FixedNumberInput`, `GroupTerm`, `FormulaReadout`, and the pure functions that turn rows into the tree and back (`rowsToFormula`, `formulaToRows`). Requests to the design system: a shared **`DecimalInput`** with up to 6 decimals and an optional sign (7.14 plans moving it to `components/shared`); `ProductCombobox` fed by a given list (the catalog's) is optional, the shared one reading `GET /products` works.

## Responsive

- Desktop: the row is one line: operation (140 px), the measure picker (flexible), and the row buttons at the right; the filters sit under the picker in a two-column grid (labels above).
- Below 640 px: each row is a block. The operation `Select` is full width above the term; the term full width; the filters one per line; the three row buttons in a row at the bottom, 44 px each, with their names visible as `aria-label`s; a group is indented 12 px with a left border (no deeper than 12 px × level, the content shrinks, never scrolls sideways). The measure picker is a bottom `Sheet`; the harvest picker is a `Select` that opens as a bottom `Sheet` (6.12).
- 320 px and 400 % zoom: one column, nothing clipped; the readout wraps.

## Accessibility

- `fieldset` with `legend` "O que mostrar"; each row a `li` of an `ol` with `aria-label` "Número 2" (a group: "Grupo 3, número 1" inside); every control has a visible label; the operation select's name carries the row ("Operação antes do número 2") and its options carry words and symbols ("+ mais").
- The combobox is a real combobox (`role="combobox"`, `aria-expanded`, `aria-controls`, the active option via `aria-activedescendant`), as the other pickers; the group headings are `role="group"` with labels.
- Errors: `aria-invalid` and `aria-describedby` on the control; a polite status "Corrija os campos marcados." on a failed save; the message of "Escolha o tipo de safra para {produto}." names the product, so a screen-reader user does not need the row's context.
- The readout is plain text in the page; changes to it are not announced (the preview's polite status carries the result).
- Every action is operable by keyboard: the dropdown, the pickers, the row buttons; there is no drag.
- Color is never the only signal: invalid fields have an icon and text; the warning has an icon and words.
- Focus rules: after "Combinar com…" the new row's first control; after Remover the next row or "Combinar com…"; after a failed save the first invalid control.

## Acceptance criteria covered

AC-4 (the measure, its filters), AC-8, AC-8a, AC-8b (current harvest, per crop and type, "Sem tipo", the required type in a formula, "Escolha o tipo de safra para {produto}."), AC-9 (formulas with + − × ÷, fixed numbers, parentheses), AC-10 (nothing is rounded by the screen), AC-11 (the warning), AC-13 (the messages and "nothing saved until valid"), AC-17 (catalog by kind: the options offered).
