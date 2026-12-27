# Dashboard, new model: grid, sizes and typed formulas

**Status:** proposed 2026-12-25 from the user's words of that day; G1 and G2 depend on no open question; G3 on wait for [the questions](#open-questions), the designer and the review of ADR 0030 D14 (proposed) · **Backlog:** #80 · **Modules:** `dashboard`, frontend (`/painel`, `/`, navigation), `app` (wiring of S2a), `audit` and `data_export` (the stored layout they already carry) · **Company kinds:** every kind

Continues [custom-dashboard](custom-dashboard.md), which keeps the catalog, permissions, current harvest, units, audit, export, purges and what every chart counts. This file replaces how the dashboard starts, is arranged, is edited, and how a formula is written. Criteria go on from AC-60.

## What the user said (2026-12-25, after using release 1)

> "eu não quero que continue existindo o resumo, pode remover ele, ali aparece uma tela vazia até o usuário ir preenchendo ele com os cards"
>
> "eu não gostei muito do modelo de adicionar o card, sobre as fórmulas, eu queria algo parecido como o Google Sheets ou Excel e que eu tivesse a liberdade de "pegar" e arrastar o elemento para a tela e decidir o tamanho com a dashboard separada em grids e eu decidisse e cada card tivesse vários modelos de acordo com o tamanho"

Still valid (2026-12-24): as many charts as possible, with calculations in them; names of people and companies only for who already sees them elsewhere (C-6).

About the charts (2026-12-26, after using the Dashboard in production), marking the card panel's "Modelo" options and the gallery's lines, where a chart shows only its name and the word "gráfico":

> "eu quero que seja diferente sobre a questão dos gráficos, eu queria que ao invés de ser um 'susto' ao adicionar, o cliente consiga ver como é o gráfico"

**Decided by these words:** "Resumo" and the empty start end; elements are dragged to a grid; the member chooses the size; the size offers models; formulas are written as in Sheets or Excel. **Everything else here is a proposal**, texts included.

## User stories

- **US-14** As a new member, I want the dashboard to open empty and to add cards myself or take the ready-made ones with one click, so that what is on it is what I chose. (Replaces "opens already filled": user, 2026-12-26, "não, pode manter vazio".)
- **US-15** As an owner, I want to take an element and drop it where I want, with the size I want, so that the screen is arranged my way.
- **US-16** As an owner, I want a bigger card to tell me more and a smaller one only the number, so that what matters most takes more room.
- **US-17** As an owner used to spreadsheets, I want to type "=" and my calculation, so that I don't assemble it piece by piece.
- **US-18** As a member who can't use a mouse, I want to do the same with the keyboard or by touch.
- **US-19** As a member who already built a panel, I want to find every card I made, so that the change costs me nothing.
- **US-20** As a member on the phone, I want to read and adjust the dashboard in one column.
- **US-21** As an owner, I want to see what a chart looks like before it goes to my dashboard, so that adding it is not a surprise. (user, 2026-12-26)

## Slices

Each is at most one day of work, plus its review. **No slice drops, rewrites or empties a stored dashboard**, and none before S2c needs a database migration. "Stored layout" means the JSON already kept per member and company.

| # | The user gets | Side | Database | Stored layout |
|---|---|---|---|---|
| **G1** | "Resumo" is gone; "Dashboard" (AC-61 to AC-68) | frontend; uses the suggestions route that exists | none | no new form; a dashboard **without cards** opens empty (2026-12-26) |
| **G2** | nothing visible: a card this version doesn't know no longer breaks the page (AC-69) | server and screen: S2-0 of ADR 0030 D13.2, plus reading and keeping the new fields below | none | **read only:** nothing writes them yet |
| **G3a** | the grid, with the old cards already placed (AC-70, the opening in AC-71, the models of G3 by size); published only together with G3b | server (accept position, phone's order and model, for every later slice), screen | none | none |
| **G3b** | "Editar": place and size with buttons and keyboard, "Salvar" and "Cancelar" (the save in AC-71, AC-72 to AC-78) | screen | none | adds a position, only when the member saves |
| **G4** | drag and resize with the mouse, and with a finger on a tablet (AC-79 to AC-81) | screen | none | none |
| **G5** | the gallery beside the grid: drag or tap a figure, set its filters there (AC-82 to AC-84) | screen | none | none |
| **G6** | the phone: add, change, remove, and an order of its own (AC-85, AC-86) | screen | none | adds the phone's order, only when saved there |
| **G7** | the formula bar: "=", + − * /, parentheses, names suggested, live result, errors at the place; the page with chips ends (AC-87 to AC-96) | screen | none | none: the same formula is stored |
| **G8** | the money charts by month on the grid (AC-97, AC-98) | S2a's server adjusted to sizes; screen | none | adds chart cards |
| **G9** | the money charts in bars (AC-97, AC-98) | screen | none | none beyond G8 |
| **G10** | choosing the model; number with comparison or with a chart, for the accounts' balance, and then the own stock and the lousa (AC-99, AC-100) | server (answer the past months), screen | none | adds the chosen model |
| **G11** | functions on the server (AC-101 to AC-104) | server | none | adds the functions |
| **G12** | functions in the bar | screen | none | as G11 |
| **G13** | a formula that uses another card, on the server (AC-105 to AC-107) | server | none | adds the reference |
| **G14** | the same, in the bar and in the removal of a card | screen | none | as G13 |
| **G15** | a chart seen before it is added: drawings in the gallery and in "Modelo", and the preview (AC-108 to AC-113); needs G5 and G8, not G10 to G14 | screen; uses the chart preview route that exists | none | none |

**Order (ADR 0030 D14.7).** "G3" below means G3a and G3b. The server and the screen advance in parallel, and a screen waits only for its own server slice:

- Server: G2, G3a, G8, G10, G11, G13. **G11 and G13 don't depend on G8 and may go first.**
- Screen: G1, G3a, G3b, G4, G5, G6, G7, G8, G9, G10, G12, G14. The place of G7 before G8 and G9 waits for D-4. G12 and G14 need the bar of G7.

Then S2b (grain charts, and the comparison and chart of a number for the stock and the lousa), S2c (charts of the member's own calculation, now with the formula bar in each series; its widening of the size limit in ADR 0030 D13.6 is the first migration) and S2d, as in [custom-dashboard](custom-dashboard.md#s2-charts), one group of charts per day.

**Publishing.** G1 and G2 may go out together. **G3 goes out only in a publish after G2's**, so the version one would return to already reads what G3 writes. After G2, no later slice needs a publish of its own before it, because G2 already keeps whole what it doesn't know; a server slice goes out with its screen or before it. A return to release 1 itself is safe until G3 is published, not after someone saved a position.

## G1: never empty

Today's list, order and rules of the suggestions (AC-2, items 1 to 9) are the ready-made dashboard. It follows the company's kind, the member's permissions and what has a value today, so a farm gets no contract, lousa or capacity card, and nobody gets a card without a value.

- **AC-61** **"Resumo" ends.** The menu entry, the page title, and the breadcrumbs say "Dashboard". The headings "Meu painel" and the state "Seu painel está vazio" no longer exist. The address `/painel` stays, so saved links work. "Resumo por categoria" and the "Resumo" of "Pagamentos a funcionários" are other pages and don't change.
- **AC-62** **It opens empty** (user, 2026-12-26, asked whether who opens it for the first time should get ready-made cards: "não, pode manter vazio"). Given Carla has no card there, when she opens "Dashboard", then she sees "Seu dashboard está vazio." and "Adicione cards e arrume do seu jeito.", with "Adicionar card" (main) and "Usar cards prontos". Opening writes nothing, for a new member and for who removed the last card. "Usar cards prontos" shows "Montando seu dashboard…" and saves the ready-made cards as her own ordinary cards.
- **AC-63** **Nothing of who has cards changes.** Given a member with one card or more, then G1 shows the same cards, order, sizes, titles and values, and writes nothing.
- **AC-64** **Two tabs.** Given two tabs ask for the ready-made cards at once, then only one fills the dashboard, the other shows the same cards, and no card is repeated.
- **AC-65** **It failed.** Given the cards can't be prepared, then the page shows "Não foi possível montar o seu dashboard." with "Tentar de novo". "Adicionar card" keeps working, nothing is half saved, and the page doesn't repeat the attempt by itself.
- **AC-66** **No permission to any figure.** A member who may read none of the catalog's figures doesn't see "Dashboard" in the menu, and lands where they land today. By the address, they see "Você ainda não pode ver dados no dashboard." and "Peça a um dono da companhia para liberar o acesso.", with no button. If they had cards, the cards stay stored and the address shows them with "Sem permissão para ver este dado." (AC-16). When a permission arrives, the menu entry comes back. This replaces "visible to every member".
- **AC-67** **May read, but nothing has a value yet.** Given a new company where no suggestion applies to the member, when she asks for the ready-made cards, then the page shows "Ainda não há números para mostrar. Eles aparecem quando a companhia tiver registros.", with "Adicionar card" and "Usar cards prontos".
- **AC-68** **Only the cards, and starting over.** The page shows no "Avisos" (D-1, replaced by the user on 2026-12-26) and no visible heading "Cards". "Limpar painel" becomes "Voltar ao dashboard pronto", with a confirmation that says every card is replaced. Removing the last card leaves the dashboard empty (AC-62).

**Who lands on it (Q-B stays):** `/` shows the dashboard to who has a card or has `contract:read`; anyone else goes to their first menu entry. Since AC-62 (2026-12-26) opening it gives no card, so a member without `contract:read` starts landing there only after adding one.

**A permission given later** adds no card by itself, because the dashboard is already the member's: the gallery offers the new figures.

## G2: nothing breaks

- **AC-69** Given a stored dashboard with a card or a field that this version doesn't know, then the other cards work, that one shows that it can't be shown in this version, and saving, reordering or removing other cards keeps it exactly as stored, except its place: from G3 on, its position and size on the grid, and its order on the phone, may change, so it never blocks the others. Today one unknown field makes the whole dashboard fail (`backend/crates/dashboard/src/infra/layout_json.rs:32`, `:48`). G2 is S2-0 (ADR 0030 D13.2) and also reads, keeps and sends back, without using them: a card's position and size, a card's chosen model, and the phone's order.

## The grid

**12 columns**, with rows of a fixed height. A row is about half the height of a one-number card of today [exact height: the designer's]. A position is column, row, width and height, in whole cells.

- Elements never overlap. **Empty spaces beside or under an element stay; a row with nothing in any of its 12 cells closes** (question D-3).
- The reading order is by row, then by column. It is the order of the screen reader, of the Tab key, and, by default, of the phone.
- The limit stays at 24 elements.

| Screen | Shown as | Editing |
|---|---|---|
| 1024 px and up | the grid | everything |
| 640 to 1023 px | two columns, in reading order; an element wider than 6 cells takes both | as the phone |
| under 640 px | one column, in reading order; each element takes the whole width and at least the height its content needs | add, change, remove, and order (question D-2); no size |

### Cards of release 1

- **AC-70** **Every card stays.** Given a dashboard saved in release 1, then each card appears with the same title, value and format. Width 1, 2 or 3 becomes 4, 8 or 12 cells; height is 2 rows, or 3 for a card with one line per harvest. They are placed in their order, left to right; one that doesn't fit in the row goes to the next, and no earlier gap is filled, as the page does today; each new row starts under the tallest card of the one before. The ready-made dashboard is placed the same way. Example: widths 1, 1, 2, 3, 1 give row one with the first two, row two with the third, row three with the fourth, row four with the fifth.
- **AC-71** This placement is computed when the page opens. **Nothing is written until the member saves an edit**, and then every card gets its position at once; adding a chart on the page "Novo card" does the same, so the chart lands at the size of AC-97 and no other card moves. The next save by the same member never loses a title, filter, format or formula.

### "Editar" mode

- **AC-72** Given Carla taps "Editar", then the dots that mark the cells, the handles, "Salvar" and "Cancelar" appear, the values already read stay on screen, and links and menus of the cards don't act. Outside the mode nothing can be moved by accident.
- **AC-73** **Nothing is saved until "Salvar".** Saving writes the whole dashboard once, with one change record (AC-19). "Cancelar" returns to what was stored; with changes, it asks "Descartar as alterações?" first, and so does leaving the page. Closing "Editar" with no change writes nothing.
- **AC-74** **Buttons and keyboard.** Each element has "Mover" and "Tamanho". "Mover" gives four arrows, one cell each. "Tamanho" gives its sizes in words and one-cell steps. By keyboard: focus the element, Enter or Space takes it, the arrows move it, Shift with the arrows resizes, Enter drops it, Esc puts it back. Every step is announced ("Saldo das contas, coluna 5, linha 1, 4 por 2"). Focus stays on the element. No gesture is the only way (design system 6.21).
- **AC-75** **The others make room.** Given an element is moved or enlarged over others, then those go down only as much as needed, with whatever they push, and the empty rows close. Moving it back before dropping returns everybody to their place. At the edges it stops: an element never leaves the 12 columns nor gets narrower than its minimum.
- **AC-76** **Undo.** "Desfazer" returns the last change of the current edit, one at a time, back to the start.
- **AC-77** **Changed in another tab.** Given the dashboard was saved elsewhere meanwhile, when Carla saves, then nothing is overwritten and she reads "O dashboard foi alterado em outra tela." with "Recarregar", which says that this edit will be lost, and "Voltar", which leaves it on the screen to be consulted. A network failure keeps the edit on the screen with "Tentar de novo".
- **AC-78** Moving or resizing asks the server for no new value unless the new model shows something not read yet.

### Dragging

- **AC-79** Given "Editar" with a mouse, when Carla drags an element by its body, then a mark shows the cells where it will land and the others make room while she drags (AC-75); Esc while dragging puts it back. Dragging the corner or a side resizes it cell by cell, and the content changes model as it passes each size.
- **AC-80** On a touch screen of 1024 px or more, dragging starts on the handle, so a finger on the card still scrolls the page. Near the top or bottom edge the page scrolls by itself.
- **AC-81** With "reduce motion" on, elements change place without animation. Otherwise (user, 2026-12-26: "eu achei que ficou muito \"duro\", quero algo mais suave ao arrastar os cards"): the elements that change cell glide (200 ms, ease-out, by transform, from wherever they are), the dragged one lifts a little and glides into its cell, an outline follows the pointer while resizing and settles on the cells, the mark does not flicker at the border between two cells, and the page scrolls faster the closer to the edge and beyond. A chart is not drawn again at every frame.

### Models by size

Size is width × height in cells. Each size shows **the richest model that fits**. No model cuts a number, and a unit always goes with it. What doesn't fit is announced and opens with "Ver tudo", also outside "Editar"; it is never cut in silence.

| Element | Model | Smallest | Shows | Since |
|---|---|---|---|---|
| **Número**: a figure or a formula with one value | Só o número | 3 × 2 | title, value, and one line: the filters, or the warning when there is one | G3 |
| | Número e explicação | 4 × 2 | today's card: title, value, filters or the calculation in words, warning | G3 |
| | Número e comparação | 4 × 3 | the above, and the value at the end of last month, with the difference | G10 |
| | Número e gráfico | 6 × 4 | the number of today, and columns of the last 6 months | G10 |
| **Safras**: one line per harvest in progress | Lista | 4 × 3 | one line per harvest, with its value; more lines as it grows | G3 |
| **Gráfico por mês** | Resumido | 4 × 3 | title, the current month's value of each series, small columns without an axis. A chart with no current month ("Contas vencidas por atraso") shows its first column, by name ("Até 30 dias") | G8 |
| | Gráfico | 6 × 4 | columns with an axis and names, notes; 12 months need 8 cells of width | G8 |
| | Gráfico e tabela | 8 × 6 | the chart and the table with every value | G8 |
| **Gráfico em barras** (category, account, person) | Maiores | 4 × 3 | the first 3 bars in words, the total, and "Mais {n}" | G9 |
| | Barras | 6 × 5 | every bar, "Outros" and the total, each with its value | G9 |

| Element | Largest |
|---|---|
| Número | 12 × 4 |
| Safras | 12 × 6 |
| Charts | 12 × 8 |

- **Comparison and chart in a number** exist only when **every** figure of the card has a value in past months that the server can answer (ADR 0030 D14.5): the accounts' balance, the own stock and the lousa. The third parties' stock has none, because the list of sócios has no dates. A stock with one line per harvest has several values, so none either. A receivable total has only today's value, so the model isn't offered, and the size keeps "Número e explicação". The balance in past months also asks for `transaction:read`.
- **Choosing.** The member may choose any model **that fits the current size**, in the element's menu; larger models appear there with the size they need, not selectable. Without a choice, the richest one is used. A chosen model that stops fitting gives way to the richest that fits, and comes back when it fits again.
- **A small chart doesn't hide numbers from anyone:** the table of values is always there for the screen reader, and "Ver tudo" opens it for everybody. This changes AC-43, which asked for every value on the card with no tap.

## The gallery

- **AC-82** In "Editar", "Adicionar" opens the gallery beside the grid when the area has at least 53 rem, and above it otherwise, by groups (Dinheiro, Estoque, Contratos, and those the kind and the permissions allow), with a search and, at the top, "Conta" (a formula). Charts join their group with G8. Only what the member may read appears (AC-17).
- **AC-83** Given Carla drags "A receber em aberto" to the grid, then it lands on the marked cells with its default size and already shows its value. Tapping a number, or Enter, puts it in the first free place after the last element: the same result, with no dragging; a chart opens its preview first (AC-109) (user, 2026-12-26). An element that needs a choice ("Estoque" needs a product) opens the panel at that field, and can't be saved without it: "Falta escolher o produto em Estoque."
- **AC-84** Selecting an element opens the same panel with its title, filters, model and format. The preview is the element itself on the grid. A choice that needs more room (a number that starts to show one line per harvest) grows the element to the new minimum, and the others make room. Until G7, "Conta" opens today's page of chips from outside "Editar", and the card saved there goes to the end of the grid.
- **AC-108** **A drawing, not the word.** Given Carla opens the gallery, then each chart's line shows, in place of the word "gráfico", a small fixed drawing of its kind: columns, lines or bars. The drawing shows no data, and the line's accessible name says the kind.
- **AC-109** **See before adding.** Given Carla taps or clicks "Entradas e saídas por mês" in the gallery, or presses Enter on it, then its preview opens with the real chart, with the company's own data and the chart's default filters, one line saying what it shows, "Adicionar" and "Voltar", and nothing is added yet. One request is made for the chart opened, none for the lines of the list. Loading, no data, failure and busy use the texts that exist today. Dragging the chart from the gallery still drops it straight on the grid (AC-83).
- **AC-110** **Add or go back.** Given Carla is on a chart's preview, when she chooses "Adicionar", then, and only then, the chart goes to the first free place after the last element. When she chooses "Voltar", nothing is added, the search is kept and the focus returns to the line she came from. Given the dashboard is full, then nothing can be added, from the preview either, as today.
- **AC-111** **A chart that needs a choice.** Given Carla opens the preview of a chart that needs a choice with no default (a product, or the category of "Uma categoria por mês"), then the preview asks for it there, and the chart can't be added without it: "Falta escolher o {campo} em {card}."

## The phone

- **AC-85** Under 1024 px, "Editar" offers: add from the gallery, change, remove, and "Subir" and "Descer". The size isn't offered, and a line says "O tamanho se muda no computador."
- **AC-86** **The phone's order is its own.** Given Carla moves "Vencidos a pagar" to the top on the phone, then her computer's grid doesn't change. What she adds on the phone goes to the end of the grid; what she adds on the computer goes to the end of the phone's order. Until she changes it on the phone, the phone follows the grid's reading order. Before G6, "Organizar cards" keeps working on the phone for a dashboard that never had positions, so nobody loses the reordering they have today.
- **AC-113** **The preview on any device.** Given Carla is on the phone, then a chart's preview takes the panel's whole width and its targets are at least 44 px. The preview and the "Modelo" options work by keyboard, with a screen reader, in the dark theme and with "reduce motion" on.

## Formulas typed

The formula bar appears for a "Conta", and for any number, which is a formula of one figure. **The text is only how the member writes and reads it: the stored formula stays the tree of today**, with ids and never with names, so a renamed product shows its new name and no name is stored.

### How it is written

```
=[Saldo das contas]+[A receber em aberto]-[A pagar em aberto]
=[A receber em aberto · até 31/12/2026]*0,10
=[Preço da lousa em vigor · Soja]*[Estoque · Soja · safra atual, sem tipo de safra]
=SE([Estoque · Soja · safra atual, 1ª safra]>1000;1;0)
```

| Item | Rule |
|---|---|
| Start | "=", already there in a new "Conta"; if erased, the text is read as if it were there |
| Operations | `+` `-` `*` `/` and parentheses; × and ÷ are also read. × and ÷ before + and −; equal ones from left to right |
| Fixed number | decimal comma, up to 13 digits before and 6 after. **A dot is refused, never dropped** (user, 2026-12-24), thousands included |
| Arguments | separated by `;` |
| Function names | capitals, accents or neither: `media` is read as MÉDIA |
| A figure | its catalog name in square brackets, with the filters that differ from the default, in words. The brackets come from the list; nobody has to type them |
| Another card | `[Card: Caixa projetado]` (G13) |
| Not read | `%`, `^`, cell addresses (A1), intervals (A1:A9), text in quotes |

**A figure's filters** (account, product, harvest and its type, whose stock, unit, due date) are picked, never typed as codes. Choosing "Estoque" in the list asks for the product and the harvest in the same list, by name, and writes the figure. With the cursor on a figure, "Detalhes do número" shows its fields, the pickers of today, and changing one rewrites the text. Two records with the same name are told apart in the list by period, type or unit, and the choice, not the name, is what is kept. A period of months belongs to the charts; the figures of today take "até" a due date only.

### Criteria

- **AC-87** Given Carla types "=sal", then the list offers "Saldo das contas", with its unit; arrows and Enter, a click or a tap write it. The list searches any part of a name, without accents, and has only what she may read and the kind has. It also opens by a button, so the phone never depends on typing.
- **AC-88** **Live result.** Given `=[Saldo das contas]+[A receber em aberto]-[A pagar em aberto]` with R$ 100.000,00, R$ 60.000,00 and R$ 83.000,00, then R$ 77.000,00 shows about half a second after the last key, with no "Salvar". While the text can't be read, the last result shows faded. The result is announced once, not at every key.
- **AC-89** **Precedence.** `=2+3*4` is 14, `=(2+3)*4` is 20, `=100/10/2` is 5, `=100/(10/2)` is 20 (values; the decimals shown are those of the unit and the format, as today).
- **AC-90** **Errors in plain words, at the place.** The first problem is underlined, "Ir para o erro" puts the cursor there, and "Salvar" waits. Nothing invalid is saved.

  | Typed | Message |
  |---|---|
  | `=[Saldo das contas]+` | Falta um número depois de +. |
  | `=(2+3` | Falta fechar um parêntese. |
  | `=2+3)` | Há um parêntese fechado a mais. |
  | `=saldo+10` | Não conheço “saldo”. Escolha um nome da lista. |
  | `=SOMA(1;2)`, or any function, from G7 until G12 | Ainda não dá para usar funções. Faça a conta com + - * / e parênteses. |
  | `=SOMAR(1;2)`, from G12 on | A função SOMAR não existe aqui. Funções que você pode usar: {lista}. |
  | `=1.000+2` or `=0.10*2` | Use vírgula para as casas decimais e não use ponto. |
  | `=[Saldo das contas][A pagar em aberto]` | Falta uma operação entre os dois números. |
  | `=10%*2` | Escreva 0,10 no lugar de 10%. |
  | a grain figure of the current harvest without its type | Escolha o tipo de safra para Soja. (AC-8b) |
  | the 13th number | A fórmula tem números demais. O máximo é 12. |

- **AC-91** **Division by zero** isn't an error of writing: it saves, and shows "—" and "Divisão por zero" while the divisor is zero (AC-12).
- **AC-92** **Units** follow AC-11: R$ ÷ sc is R$/sc; mixing others shows the number without a unit and the warning, in the bar and on the card, and it saves.
- **AC-93** **No permission.** A figure the member can't read isn't in the list. Given a saved formula has one, then it appears with its name and "sem permissão", with no product or account name the member can't see, and the card shows "Sem permissão para ver um dos dados deste card." with no partial value (AC-14). She may still change the rest or remove it.
- **AC-94** **A formula of today opens as text with the same result.** "Caixa projetado" of release 1 opens as in the first example, with the same value, unit and warning. **Opening and saving without touching the text keeps the stored formula exactly as it was.** Parentheses are written where the stored order needs them, e.g. `=[A]/([B]*[C])`.
- **AC-95** A product or harvest removed since shows as "não encontrado" inside the figure, marked, and the card stays saved.
- **AC-96** The bar works by keyboard, by touch and with a screen reader: it is a text field, the list is read with the position of each option, and the error is tied to the field. The old addresses `/painel/novo` and `/painel/{card}` lead to "Editar", on the card when there is one.

### Functions (G11, G12)

The names are those of Sheets in Portuguese. Today the server only adds, subtracts, multiplies and divides; the functions below are exact in the same arithmetic, without approximations.

| Function | Result | Today's server |
|---|---|---|
| `SOMA(a;b;…)` | the sum | the sum exists; the function's name needs to be kept |
| `MÉDIA(a;b;…)` | sum ÷ how many | can be computed today; the name needs to be kept |
| `MÍNIMO(a;b;…)`, `MÁXIMO(a;b;…)` | the smallest, the largest | new |
| `SE(condição;então;senão)` | one of the two; the condition compares two values with `=` `<>` `<` `>` `<=` `>=` | new |
| `ABS(a)` | the value without its sign | new |
| `ARRED(a;casas)` | rounded, 0 to 6 decimal places, half away from zero | new |
| `SEERRO(a;senão)` | the second value **only** when the first is a division by zero | new |

Left out: SOMASE, PROCV and any function over a table, because a card has figures and not cells; dates; text results; powers and roots, which are not exact; `E` and `OU`, until someone needs them.

- **AC-101** `=SOMA(1;2;3)` is 6, `=MÉDIA(2;4)` is 3, `=SE(5>3;10;20)` is 10, `=ARRED(2,345;2)` is 2,35, `=ABS(-7)` is 7. `=SOMA(1,2)` is refused with "SOMA precisa de pelo menos dois números, separados por ponto e vírgula.", so a comma typed as a separator is noticed.
- **AC-102** A formula reopens with the functions the member wrote, never turned into its equivalent.
- **AC-103** **SE never hides and never tells.** A figure without permission, not available or that failed makes the whole card so, also in the side that wasn't chosen and in the condition; `SEERRO` never turns those into a number. A division by zero in the side not chosen doesn't matter.
- **AC-104** SOMA, MÉDIA, MÍNIMO, MÁXIMO and the two sides of SE and SEERRO follow the units of a sum: the same unit stays, a mix warns. So does a comparison between different units. **In MÍNIMO, MÁXIMO, SE, SEERRO and a comparison, a side made only of fixed numbers takes the other side's unit, with no warning:** `=MÁXIMO([Saldo das contas];0)` is in R$, and `[Estoque · …]>1000` compares sacas. When both sides of SE are fixed numbers, the result has no unit. In SOMA and MÉDIA a fixed number added to R$ or sacas still warns, as with + (AC-11). ABS and ARRED keep the unit. `ARRED` is the only rounding inside a calculation, because the member asked for it; the rest is rounded once, at the end (AC-10).

### Using another card (G13, G14)

- **AC-105** Given the card "Caixa projetado", when Carla writes `=[Card: Caixa projetado]/2`, then it uses that card's exact result, before rounding, with its unit, and follows any change made to it. The card is recognized by itself, not by its title: renaming it changes only the text, and two cards of the same title are told apart in the list by their value. Only her own dashboard's cards are offered.
- **AC-106** **Circles.** Given A uses B, when she makes B use A, or a card use itself, directly or through others, then it isn't saved: "Este card já usa {título}. Um não pode depender do outro." The server refuses it too. The list doesn't offer such cards.
- **AC-107** A card with one line per harvest, or a chart, can't be used: "{título} mostra mais de um valor. Escolha um card com um valor só." The limit of 12 numbers counts those of the card used. Its state passes on: without permission, unavailable, failed, no harvest in progress, or division by zero. Before removing a card in use, the confirmation names who uses it ("1 card usa este na fórmula e vai parar de mostrar o valor."); the others stay saved and show "O card usado nesta fórmula foi removido."

## Charts and models

- **AC-97** **On the grid.** Given the money charts, then each is dragged from the gallery with its defaults (AC-25's, without its page) at 6 × 4, or 6 × 5 when it is in bars, or added at that size from its preview (AC-109, AC-110) (user, 2026-12-26), and moved, resized and edited as any element. **Why 6 × 5 (2026-12-27):** at 6 × 4 a chart in bars is drawn as "Maiores", with 3 bars, after a preview that showed every bar, and the user asked that adding a chart not be a "susto". Only a chart added from then on starts at 6 × 5: one already saved keeps its size. A chart created on the page "Novo card" starts at the same sizes (AC-71). What each one counts, its values, permissions, texts, notes and loading are those of AC-30 to AC-36, AC-38, AC-40 to AC-42, AC-44, AC-46 to AC-48, AC-59 and AC-60.
- **AC-98** Resizing a chart changes only what is drawn: no value changes, and nothing on the screen is summed by the browser. In "Maiores", "Mais {n}" has no amount, because the server sums "Outros" for the bars of the full chart.
- **AC-99** Given a 6 × 4 number with "Número e gráfico", when Carla chooses "Só o número", then it keeps that model when enlarged. "Gráfico e tabela" appears in a 6 × 4 chart's menu as "precisa de 8 por 6".
- **AC-100** Given the balance was R$ 60.000,00 at the end of October and is R$ 70.000,00 now, then "Número e comparação" shows "R$ 10.000,00 a mais que no fim de outubro", in words and sign, never by color only. With nothing to compare, it says "Sem valor no mês passado." and never treats it as zero.
- **AC-112** **"Modelo" shows how it looks.** Given Carla opens "Modelo" on a chart or a number, then every option has a small drawing of how it looks and its name, and one that doesn't fit the current size says so ("precisa de 8 por 6") and can't be chosen. The chosen one is marked by more than color.

**The ready-made dashboard and charts:** from G8 on, a ready-made dashboard created from then on may start with "Entradas e saídas por mês" after the money cards, for who may read it. No dashboard already saved gains it. This changes AC-29.

## What stays from S2a

S2a's branches were not read for this file; this is from ADR 0030 D13 and the spec.

| Part of S2a | |
|---|---|
| **Reused as it is** | the statements and figures by month, the shared definitions of `finance`, the permissions (payroll included), the answer with its points, bars, notes and reasons, the route that answers one chart, loading by view, the limits for charts, storing a ready-made chart by its id and options, the drawing without a library, S2-0 |
| **Changed** | the stored size: "Médio" and "Largo" become cells, so the rule "width 2 or 3" ends before any chart is saved; the texts of size; the unsupported card also covers the new fields; the drawing gains three sizes |
| **Dropped** | the choice "Número" or "Gráfico" in the page of a new card; the list of ready-made charts in that page; the chart editor as a page, "Personalizar" included, which becomes the element's panel; for S2c, the builder with chips |

If S2a's server is already approved with width 2 or 3, it isn't published before G8: a chart saved then would need one more form to read forever.

## What this changes in rules in force

| Rule | Change |
|---|---|
| Q-5, AC-2, AC-3, ADR 0030 D11: a new member starts empty | replaced (user, 2026-12-25) |
| ADR 0030 D2 and D11, `layout-and-formula.md`: width of 1 to 3 columns and an order | replaced from G3; still read forever |
| ADR 0030 D2: the formula is "a tree, not a text to parse" | **holds**: the text is written and read by the screen; the server keeps the tree. G11 and G13 add to the tree |
| ADR 0030 D5: one rounding, at the end | holds, except `ARRED` |
| ADR 0030 D11: the editor is a page; saved only on an explicit action | the page ends in G7; the explicit save holds, once per edit |
| Navigation: "Resumo" visible to every member | replaced by AC-66 |
| Design system 6.21: no drag-only way | holds (AC-74, AC-83) |
| AC-43: every value on the chart with no tap | replaced in small sizes only |
| AC-83: tapping a chart in the gallery adds it | replaced by its preview (user, 2026-12-26); numbers and dragging hold. No change in values, permissions or stored data |
| Number fields refuse the dot (user, 2026-12-24) | holds, also for thousands in a formula |

## Out of scope

- Several dashboards or tabs per member, sharing, a company model (S4), the assistant (S3, S5).
- Elements of free text, image or link; colors chosen by the member; elements over one another.
- A sheet with cells, intervals or copied formulas: only the way of writing is that of Sheets.
- Positions of their own for a tablet.

## Questions, answered

The user chose **(a) in all four** on 2026-12-25.

| # | Question | Options | Recommendation | Blocks |
|---|---|---|---|---|
| D-1 | Today's "Avisos" (contracts without a signed copy, purchase and sale contracts, incomplete partners) | **Replaced by the user on 2026-12-26:** "ainda está aparecendo o dashbaord acima, eu quero que você remova isso, deixe apenas os cards". The page has no "Avisos"; the figures of contracts stay in the list of elements | decided | (a), the fixed strip, held until then |
| D-2 | Editing on the phone | (a) add, change, remove and order, with an order only for the phone; size only on the computer; (b) only look: simpler, but who has no computer couldn't change anything, and would lose the reordering of today | (a) | G6 |
| D-3 | Empty spaces on the grid | (a) empty rows close by themselves: always tidy; (b) each card stays exactly where it was dropped, with holes: total freedom, and removing a card leaves a hole | (a) | G3b |
| D-4 | What comes after the grid and the gallery | (a) typed formulas, then the money charts; (b) the charts first, and formulas stay with today's page for some more days | (a): the formula is what the user complained about | the order of G7 to G9 |

## For the Architect (amendment of ADR 0030)

Answered in ADR 0030 D14 (Delta 6, proposed on 2026-12-25).

1. Where the position, the model, the phone's order, the functions and the reference live in the stored JSON, and whether `layout_schema` stays 1. The table accepts only 1 (`backend/crates/dashboard/migrations/20261224030000_create_dashboard_tables.up.sql:8`); a 2 would need a migration. By D13.2's reasoning, only adding fields doesn't need it.
2. Whether a save goes on writing the old `width` and the reading order, so the version before still shows the dashboard in order.
3. The server refuses overlaps, sizes out of bounds, circles and unknown functions, and doesn't trust the screen.
4. Evaluating a reference by putting the other card's formula in its place, inside the limits of 12 numbers, depth 24 (12 until G11, which raises it for the functions) and 48 readings.
5. Reading left to right as in AC-89 stores another shape than today's page of chips for a chain of × and ÷. Without functions, a depth of 12 is enough for 12 numbers; the units may come out better (R$ ÷ sc × sc is R$).
6. Whether "Número e comparação" and "Número e gráfico" use the route of one chart, and their count in the 48 readings.
7. Whether dragging needs a library; none is installed (`frontend/package.json`). A new one goes through the license gate.

## Texts for the user's approval

All proposed on 2026-12-25, except the two chart rows at the end (2026-12-26); the messages of AC-90, AC-101, AC-106 and AC-107 are part of the list. The chart preview reuses "Adicionar", "Voltar", "Falta escolher o {campo} em {card}." and today's texts of loading, no data, failure, busy and full dashboard.

| Where | Text |
|---|---|
| Page and menu | Dashboard |
| Opening for the first time | Montando seu dashboard… · Não foi possível montar o seu dashboard. |
| No permission | Você ainda não pode ver dados no dashboard. · Peça a um dono da companhia para liberar o acesso. |
| No value yet | Ainda não há números para mostrar. Eles aparecem quando a companhia tiver registros. |
| Starting over | Voltar ao dashboard pronto · Todos os seus cards saem e o dashboard pronto entra no lugar. Esta ação não pode ser desfeita. |
| Removing the last card | Este é o último card. Na próxima vez que você abrir, o dashboard pronto volta. Esta ação não pode ser desfeita. |
| Edit mode | Editar · Salvar · Cancelar · Desfazer · Adicionar · Mover · Tamanho · Filtros · Modelo · Ver tudo |
| Position | {título}, coluna {n}, linha {n}, {largura} por {altura} |
| Phone | O tamanho se muda no computador. |
| Models | Só o número · Número e explicação · Número e comparação · Número e gráfico · Lista · Resumido · Gráfico · Gráfico e tabela · Maiores · Barras · precisa de {largura} por {altura} |
| Comparison | {valor} a mais que no fim de {mês} · {valor} a menos que no fim de {mês} · Igual ao fim de {mês} · Sem valor no mês passado. |
| Missing choice | Falta escolher o {campo} em {card}. |
| Formula | Conta · Ir para o erro · não encontrado · sem permissão |
| Place or size refused (proposed, ADR 0030 D14.9) | O card {título} não cabe nesse lugar ou nesse tamanho. Mude o lugar ou o tamanho e salve de novo. |
| Another card pushed over 12 numbers by this edit (proposed, D14.9) | Com esta mudança, a fórmula do card {título} passa de 12 números. Use menos números neste card ou no card {título}. |
| A formula uses a card that can't be used in this version (proposed, D14.9) | Esta fórmula usa um card que não funciona nesta versão do sistema. Escolha outro card na fórmula ou tente mais tarde. |
| A name the member can't see, inside a figure (proposed, D14.9); the same for an account, a product or a harvest, removed or not | In the figure: nome oculto. Explanation: Você não tem permissão para ver este nome. Peça a um dono da companhia para liberar o acesso. |
| Too many levels (proposed, D14.9) | A fórmula tem parênteses ou funções demais, uns dentro dos outros. Simplifique a fórmula para salvar. |
| A chart's kind, in the accessible name of its gallery line (AC-108) | gráfico de colunas · gráfico de linhas · gráfico de barras |
| The preview's line saying what the chart shows (AC-109), one per chart, written with the screen spec | Example, "Entradas e saídas por mês": Quanto entrou e quanto saiu em cada mês. |
