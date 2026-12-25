# "Fórmula": the formula bar

**Not a route.** The central block of `card-editor.md` (`FormulaBar`, feature-local to `features/dashboard`). **Users:** any member. **Backlog:** #80, slices G7, G12 and G14 (AC-87 to AC-96, AC-101 to AC-107).

Rules: `docs/product/features/custom-dashboard-grid.md`, "Formulas typed" (what can be written, the messages, the functions, using another card); ADR 0030 D2 and D14 (the stored tree and its limits), D3 (the catalog and its parameters). This block took the place of the page of rows and chips.

## Anatomy

```
Conta
[ =MÁXIMO([Card: Caixa projetado]+[Estoque · Soja · safra atual, 1ª safra];0) ]
  MÁXIMO(número 1; número 2; …)          (while the cursor is inside a function)
  Falta um número depois de +.   Ir para o erro
[ + Número ]  [ Detalhes do número ]
```

- A text field that starts with "=". A figure or another card is one piece, with its name; a function, a number and an operation are text.
- The list opens while a name is typed, or with "Número": the measures the member may read, the functions with their help, and the cards that can be used. Two cards of the same title show their position and their value. "Estoque" and the like ask for the product and the harvest in the same list.
- A figure without permission, or whose record is gone, stays in its place, dashed, and says so. It does not block the save.
- The first problem is underlined about half a second after the last key, and "Ir para o erro" takes the cursor there. A new "=" shows no problem until "Salvar card".
- **A formula saved before opens as text and is saved as it was**, unless its text is changed; undoing a change gives the same formula back.

## The refusals of the server

| 422 on | Shown |
|---|---|
| the formula of this card, or the formula or the format of a card that uses it | under the bar, with the API's message, which names the other card |
| the format of this card | under "Formato" |
| the title | under "Título" |
| `cards`, or any other place | the `Alert` at the top of the form |

## A card that is gone

When the calculation reaches a card that is not on the screen, directly or through another card, the preview says "O card usado nesta fórmula foi removido.", whatever the server answers, except for "no permission", which comes first.

## The filters of each measure

The fields appear under the bar with **"Detalhes do número"**, for the figure at the cursor, in this order, only the ones the measure takes (the catalog's `params`). Labels are above the controls.

| Measure | Fields (label · control · default) |
|---|---|
| Saldo das contas | **Conta** · `Select` · "Todas as contas" (`account_id` absent) |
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
| "3ª safra" | `season: third` | always |
| "Sem tipo" | `season: none`: the harvest of the crop with no type (most harvests in production) | always |

- Under the field, a muted line resolves **today**: "Hoje: Soja 2026/27." / "Hoje: nenhuma safra em andamento." (from the catalog's `current` flag and `season`, so the member sees what the card will read; for "Todas…" it lists the harvests in progress: "Hoje: Milho 2026/27 e Milho safrinha 2027."). This line is information, not a promise: the harvest moves with the calendar.
- **In a formula (two or more numbers), the type is required** (AC-8b, U-1). "Todas as safras em andamento" is offered only while the figure is alone; a figure that had it gets the error **"Escolha o tipo de safra para {produto}."** at its place in the bar, and again on "Salvar card". "Sem tipo" is a valid, deliberate choice, with the help "Para a safra cadastrada sem tipo. O card continua lendo essa safra mesmo quando começar outra do mesmo produto."
- The type is asked **always** in a formula, even when the crop has one harvest in progress (AC-8b: the saved card never breaks when a new harvest starts).

### Product pickers

`ProductCombobox` (6.12) with `only` grain where the table says so; the catalog's `products` give the picker its `grain` and `crop`, so the screen knows when to show the safra fields. Without `product:read` the catalog's list is empty (ADR 0030 D4): the field is `disabled` with the line "Você não tem permissão para escolher produtos." and the measure cannot be saved; the card editor still lets the member pick the measures that need no product.

## Accessibility

- `role="textbox"` with the name "Fórmula"; the list is a `listbox` tied by `aria-controls` and `aria-activedescendant`, each option with its position and the total. Arrows and Enter choose; Escape closes the list, and only then leaves the page.
- The error is tied by `aria-describedby`, with `aria-invalid`. A failed save, by the screen or by the server, puts the focus in the bar.
- What was chosen, and the part of the function at the cursor, are read by a polite status. The result is announced once, by the preview.
- 44 px targets under 768 px. On a touch screen the list opens without the keyboard.
