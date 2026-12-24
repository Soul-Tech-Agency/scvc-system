# Money charts (S2a)

**Where:** the grid of "Meu painel" (`home.md`) and the editor (`card-editor.md`) · **Users:** any member (their own dashboard only) · **Permission:** each chart follows the sources of ADR 0030 D13.5; the catalog offers only what the member may read · **Backlog:** #80, slice S2a

Rules: `docs/product/features/custom-dashboard.md` (AC-25 to AC-48, AC-59, AC-60) and `docs/adr/0030-custom-dashboard.md` (D13). The pt-BR texts are in the feature spec, "Texts for S2"; the ones added here are at the end of this file.

## The card

A chart uses the frame of `card.md` (title, ⋯ menu) with, top to bottom:

1. A muted line with what was chosen: "Todas as contas · Últimos 6 meses", "Conta: Banco Exemplo · Últimos 12 meses" or "Este mês: dezembro de 2026". Charts without options have none.
2. The drawing, plain HTML and CSS (D13.10), `aria-hidden`.
3. The values in text: a table for columns, a list for bars. They are always visible, not only for screen readers.
4. The notes of the answer, muted, one per line.

| Shape | Charts | Drawing |
|---|---|---|
| Columns | by month, by due date, by delay | one or two columns per row of the table; the scale ends at a round number above the largest value and always has zero; values below zero go down from the line |
| Bars | by category, by account | one bar per name, the largest first; the rest in "Outros (n categorias)" or "Outras (n contas)", in gray; "Total" below |

- The first series is solid (`--chart-1`) and the second is hatched with a border (`--chart-2`): color is never the only difference.
- The month in progress has a muted background in the drawing, a bold name, and "(em andamento)" in the table.
- A month before the first account is "—" with "Sem conta neste mês", never zero.
- A sentence only for screen readers sums the chart up and says where the values are.

## States

| State | What the member sees |
|---|---|
| Not read yet | "Carregando gráfico…", a skeleton with the size of the answer, and the fixed notes |
| Nothing in the period | the sentence of the chart (spec, "Texts for S2") and only the notes about what was left out |
| `no_permission` | "Sem permissão para ver este dado." and who to ask |
| `unavailable` | "Este registro não existe mais. Edite o card." with "Editar card" |
| Failed or busy | the text with "Tentar de novo", which reads only that chart |
| Read again | the old drawing at `opacity-60` |
| An answer this version does not know | the card of a newer version (`card.md`) |

## Size

Médio (2 columns) or Largo (the whole line). A Médio chart that starts a line takes the whole line when the next card does not fit beside it. The last card of the panel stays Médio. Only the drawing changes: the stored `width` stays the same, and a number card never grows.

Inside the card the layout follows the card's own width: from 560 px the table goes beside the drawing; below it, the table goes under it.

## When a chart is read

Each chart is one request (`POST /dashboard/charts/preview` with `card_id`) and leaves one line in the record of requests, so the screen asks as little as it can:

- A chart is read only when it is on the screen or within one screen of it.
- One request at a time, the nearest chart first. A second one starts only when the first takes more than 3 s and the number cards are not being read.
- An answer is kept for 5 minutes: going to another page and coming back does not read it again. Focusing the window reads nothing.
- "Atualizar" reads the charts near the screen again; the others are read when the member reaches them. The time in "Atualizado às" is the oldest one among the charts near the screen and the numbers.
- A chart saved from the editor keeps the answer of its preview.
- 404 (the card is gone) reads the layout again.

## Choosing a chart

"Novo card" has two tabs, "Número" (`formula-builder.md`) and "Gráfico". Changing tabs keeps what was typed. The page opens on "Gráfico" when the member can read charts and no number.

- The "Gráfico" tab lists the charts of the catalog under "Dinheiro". Touching a name adds the chart at the end of the panel with the default options (6 months or this month, Médio, the suggested title), goes back to the panel and focuses the card: "Gráfico adicionado.".
- "Personalizar" opens the form first. "Uma categoria por mês" always opens it, because the category is required.
- No chart to offer: "Não há gráficos para o que você pode ver agora.".
- A full panel, a conflict and a refusal behave as in `card-editor.md`.

## The form of a chart

`/painel/novo` after "Personalizar", and `/painel/{id}` for a stored chart. Same page, actions, draft and conflict as `card-editor.md`.

| Field | Component | Shown | Message | API field |
|---|---|---|---|---|
| Título | `Input` with the counter | always | as in `card-editor.md` | `cards/{i}/title` |
| Categoria | `Select`, each with "Receita" or "Despesa" | "Uma categoria por mês", with `category:read` | "Escolha a categoria." · "Esta categoria não existe mais. Escolha outra." | `cards/{i}/ready/options/category_id` |
| Período | `RadioGroup`: 6 or 12 months; or this month, last month, this year | charts with the option | — | `.../months`, `.../period` |
| Conta | `Select` with "Todas as contas" first | charts with the option, with `account:read` | "Esta conta não existe mais. Escolha outra." | `.../account_id` |
| Tamanho | `RadioGroup`: Médio, Largo | always | — | `cards/{i}/width` |

- The suggested title follows the account ("Entradas e saídas por mês · Banco Exemplo") and the category ("Fretes por mês") until the member types a title.
- A member without the permission of an option does not see its field; the stored choice is kept on save.
- The preview reads the chart after each choice and shows the same card.

## Accessibility

- The table has `th scope="col"` and `scope="row"`; the drawing is hidden from screen readers.
- Touch targets of 44 px. No horizontal scroll at 360 px.
- After adding or saving, focus goes to the card's title. The preview is announced politely with the sentence of the chart.

## Texts added here

| Where | Text |
|---|---|
| The chart being edited | Gráfico: {name} |
| Adding | Adicionando… |
| Could not add | Não foi possível adicionar o gráfico. Tente de novo. |
| Removed category | Esta categoria não existe mais. Escolha outra. |
| Column of a category whose kind cannot be read | Valor |
| Nothing in "Caixa previsto por mês" | Nada neste período. |
