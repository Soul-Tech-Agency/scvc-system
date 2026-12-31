# Card editor (new and edit)

**Routes:** `/painel/novo` (new card) and `/painel/{id}` (edit; `{id}` is the card's id in the member's layout) · **Layout:** App · **Users:** any member (their own dashboard only) · **Permission:** none; the catalog offers only what the member may read · **Company kinds:** every kind; the catalog follows the kind (AC-17) · **Backlog:** #80 S1 (AC-4, AC-5, AC-8b, AC-9 to AC-13)

Rules: `custom-dashboard.md` and ADR 0030 (D2, D3, D6, D7, D11). Patterns: `design-system.md` 6.3 (forms), 6.12 (pickers), 7 (inputs), 6.8 (messages), 9 (errors), 10, 11. The formula is its own file: `formula-bar.md`. The card shown in the preview is `card.md`.

## Purpose

Create a card or change one, with the live result in front of the member. One job: say what the card shows, in the member's words, and save it. A one-measure card is the common case and takes **two decisions** (pick the measure, confirm its filters) before "Salvar".

**Why a page and not a dialog** (ADR 0030 D11 makes the editor a page since Delta 3, Q-H2): the editor has a title, the formula with its filters (up to 4 or 5 fields per measure, several measures), a size, a format, and a preview. `design-system.md` 6.4 keeps `Dialog` for one short task with at most 4 fields and sends everything else to a page; a dialog would also have pickers (popovers and bottom sheets) open on top of it on a phone, which 6.4 forbids for dialogs. Q-H2 is settled: the routes are `/painel/novo` and `/painel/{card_id}`.

## Layout

Desktop (1280 px): the form on the left (`max-w-2xl`), the preview sticky on the right.

```
Dashboard / Novo card
Novo card
Escolha o que o card mostra. Você vê o resultado ao lado enquanto monta.

+------------------------------------------+   +--------------------------------+
| Título                                   |   | Prévia                         |
| [ Estoque · Soja                      ]  |   | +----------------------------+ |
| 21/60 · Os títulos dos cards entram na   |   | | Estoque · Soja           ⋯ | |
| exportação dos dados da companhia.       |   | | 3.000,00 sc                | |
|                                          |   | | Safra atual: Soja 2026/27  | |
| Fórmula                                  |   | +----------------------------+ |
| [ =[Estoque · Soja · safra atual]      ] |   | Atualizado agora               |
| [ + Número ]  [ Detalhes do número ]     |   +--------------------------------+
|                                          |
| Aparência                                |
|   Tamanho  (o) Pequeno ( ) Médio ( ) Largo
|   Formato  [ Automático (pela unidade) v]|
+------------------------------------------+
[ Cancelar ]                    [ Salvar card ]   <- FormActions
```

Regions:

1. **`PageHeader`**: breadcrumb "Dashboard" > "Novo card" (or "Editar card"), `h1` "Novo card" / "Editar card", description "Escolha o que o card mostra. Você vê o resultado ao lado enquanto monta." (edit: "Mude o que o card mostra ou como ele aparece."). The breadcrumb's "Dashboard" goes to `/painel`.
2. **Form** (`FieldGroup`): "Título", then, only in a new card, "O que mostrar" (Número · Gráfico); then the chart's fields ("A chart", below) or "Fórmula" (`formula-bar.md`), then the "Aparência" `FieldSet` ("Tamanho", "Formato").
3. **Preview** (`Card` headed "Prévia", sticky at `top-20` from 1024 px): the card of `card.md`, evaluated live; below it the line "Atualizado agora" or the state.
4. **`FormActions`**: "Cancelar" (`outline`) and "Salvar card" (`default`), sticky on phones; summary text (left): empty, or "Há alterações não salvas" once dirty.

Phone (360 px): one column in this order: title, "Fórmula", **Prévia** (a plain card, full width, right after the formula so the member sees the result of what they just built), "Aparência", then the sticky `FormActions`. Every control 44 px.

## Fields

| Field | Component | Mask / format | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Título | `Input` with a counter "21/60" | text, trimmed, no line break | yes | the **suggested title** (below) | empty: "Dê um título ao card." · over 60: "O título pode ter até 60 caracteres." | `cards[i].title` |
| Fórmula | `FormulaBar` | see `formula-bar.md` | yes | "=" | the bar's messages | `cards[i].formula` |
| Tamanho | `RadioGroup` of three, each a bordered label | — | yes | "Pequeno" | — | `cards[i].width` (1, 2, 3) |
| Formato | `Select` | — | yes | "Automático (pela unidade)" | — | `cards[i].format` (`auto`, `number`, `integer`, `percent`) |
| O que mostrar | `RadioGroup` of two | — | yes | "Número"; "Gráfico" for who can read no number | — | `cards[i].kind`; a saved card keeps its kind |
| Modelo | `Select`, only when the card has a stored place where more than one model fits | — | — | the richest that fits (sent as `null`); not sent when untouched | — | `cards[i].model` |
| (not shown) id | — | — | — | a new UUID made on opening `/painel/novo`; kept when editing | — | `cards[i].id` |

- **Título.** The help line under the field (`FieldDescription`): "Os títulos dos cards entram na exportação dos dados da companhia." (approve; ADR 0030 D4/D8: the titles are in the export and in the change records). Title control characters and line breaks are refused by the field (not typed).
- **Suggested title (AC-4).** Until the member types in the field, the title follows the card: one measure, "{Medida}" plus the product and the harvest's words when there are some: "Estoque · Soja · Soja 2026/27" (fixed harvest) or "Estoque · Soja" (current harvest; the card's body says which); a formula: the member must write it ("Caixa projetado"), so the field starts empty and the message "Dê um título ao card." appears on "Salvar". A suggestion longer than 60 characters is cut at 60 with "…". Once the member edits the field, the suggestion stops following. The link-style button "Usar o título sugerido" (`Button` `link` `sm`) appears beside the counter only when the field was edited and differs from the suggestion.
- **Tamanho.** Labels with a drawing of the width, each with words: "Pequeno" (hint "1 de 3 colunas"), "Médio" ("2 de 3 colunas"), "Largo" ("a linha toda"). On a phone every card is one column whatever the choice; the hint under the group says "No celular, todos os cards ocupam a linha toda." (approve). A card that already has a place on the grid (`home.md`) does not show this field: its size is the one of its place, and a save keeps it. Neither does a new chart, which starts at the size of AC-97 ("Saving", step 3); with no other field, "Aparência" is not shown for it.
- **Formato.** Options: "Automático (pela unidade)", "Número", "Número inteiro", "Porcentagem". The `FieldDescription` of "Porcentagem": "Mostra 0,25 como 25,00 %. Use em fórmulas que dividem uma coisa por outra da mesma unidade." The "Automático" option is always right for the card's unit; the others are for the member who wants them.

## A chart

| Field | Shown for | Options | API field |
|---|---|---|---|
| Qual gráfico | every chart | the charts of the catalog; the saved one stays even when the catalog no longer offers it | `ready.chart` |
| Produto | charts of one product | the company's grain products by name, the first one chosen; required: "Escolha o produto."; one that is gone has to be chosen again | `ready.options.product_id` |
| Safra | charts that take one, for who can read harvests | "Todas as safras" (default) and the harvests of the product's crop, the latest first; goes back to the default when the product changes; one that is gone has to be chosen again | `ready.options.harvest` |
| Categoria | "Uma categoria por mês" | the categories of the catalog; required: "Escolha a categoria."; one that is gone has to be chosen again | `ready.options.category_id` |
| Conta | charts of one account | "Todas as contas" (default) and the accounts | `ready.options.account_id` |
| Período | charts by month | Últimos 6 meses (default) · Últimos 12 meses | `ready.options.months` |
| Período | charts of a period | Este mês (default) · Mês passado · Este ano · Ano passado (the whole year before; offered from the next release on, `LAST_YEAR_ACTIVE`, and now only in a card that already has it) | `ready.options.period` |

- Only the options that the chart takes are sent. A stored choice whose name the member can't see is "nome oculto" and stays as it is; the category of someone who can't see payroll is gone only when the preview says so.
- **Suggested title:** the chart's name, "{gráfico} · {conta}" with one account, "{categoria} por mês" with a category, "{gráfico} · {produto} · {safra}" in the grain charts. "Tamanho" and "Formato" are not shown for a new chart: it starts at 6 × 4, or 6 × 5 in bars (AC-97).
- Going to "Gráfico" and back keeps the formula typed.
- **Preview:** the chart itself, whole, by `POST /dashboard/charts/preview`, asked at each choice. The preview of a number has no past months.
- Without any chart to offer: "Não há gráficos para o que você pode ver agora."
- A refused option shows the API's message at its field.

## The preview

- It is the real card (`card.md`) fed by `POST /dashboard/preview` with the unsaved card (`{ card }`). Nothing is stored.
- **When it runs:** 600 ms after the last change, **only when the card is valid** (every required field of the formula is filled and no client validation message is showing). While the form is not valid, or the text of the formula cannot be read, the preview drops the old value and shows the muted line "Preencha o que falta para ver o resultado." (no skeleton, no call). The title, size and format change the preview at once, with no call (they are not in the value).
- **While it runs:** the previous preview stays at `opacity-60` with `aria-busy="true"`; the first time, a `Skeleton`. A response that arrives after a newer request was sent is dropped.
- **Result:** the card's value or its state, with the card's texts (`card.md`): a measure the member cannot read does not reach the editor (the catalog does not offer it), but a **saved** card that lost its permission opens in the editor with the `no_permission` state in the preview and the measure shown as the stored one.
- **The units warning** appears in the preview card and, in the form, under the formula as an `Alert` `warning` with the same sentence ("Atenção: este card combina unidades diferentes (R$ e sc).", AC-11).
- **A harvest preview is for today:** a card with "Safra atual" previews today's harvest in Brasília time; the preview card names it ("Safra atual: Soja 2026/27").
- **Busy** (503): the preview retries once after 2 s; then the preview shows "O dashboard está ocupado. Tente de novo em instantes." with "Tentar de novo". **The save does not depend on the preview** (the API validates the layout on its own), so a busy preview never blocks "Salvar card".
- **Heavy** (422 with the message "O dashboard tem dados demais para calcular de uma vez. Remova alguns cards."): shown as an `Alert` `destructive` at the top of the form with the API's text and the link "Voltar ao dashboard"; the member removes a card on the home and comes back (the editor keeps the draft in the browser, below).

## Saving

"Salvar card" does, in order:

1. Client validation of the whole form (every field and the formula, below). On failure, focus goes to the first invalid control and a summary is not repeated (the messages are at the fields; the page's polite status says "Corrija os campos marcados."). No call.
2. `GET /dashboard` to know the current `version` and cards (the editor reads it when it opens and uses that `version`; it is read again only on a conflict).
3. `PUT /dashboard` with that `version` and the layout: the saved cards in their order with this card **replaced by `id`** (edit) or **added at the end** (new). A new **chart** goes with a place: the first free one after the last card, at 6 × 4, or 6 × 5 in bars (AC-97), as from the preview of "Editar". In the same save every other card gets the place where it is drawn today, so none moves, on the computer or on the phone. A new number has no place, and editing a card sends no new one.
4. Success: toast "Card salvo."; back to `/painel`; focus on the saved card's title. The home shows the new card with its value already read by the preview (it reads the values again when it opens).
5. At 24 cards, a new card cannot be added: "Salvar card" shows the message "O dashboard tem o máximo de 24 cards. Remova um para adicionar outro." (an `Alert` `warning` at the top; the member can still edit an existing card). The API's 422 is the backup.

Pending: "Salvar card" shows `Spinner` + "Salvando…", the form is `disabled`. Esc, "Cancelar" and the browser's Back (`patterns-dialogs.md`, "Back", with its limits) leave without saving; a dirty form asks first (`ConfirmDialog` `simple`: "Descartar as alterações?" / "O que você mudou neste card não será salvo." / "Continuar editando" and "Descartar"). The browser's `beforeunload` guard also applies.

**The draft** is kept in `sessionStorage` per company, card id, and member while the form is dirty, as the step forms do (6.20), so a reload, the "Voltar ao dashboard" detour, or a conflict does not lose what was typed. A formula given back is read again from its text: if a card in it was renamed since, the bar says so and nothing is saved. It is cleared on a save, on "Descartar", and on sign-out.

### Errors on save

| Answer | What the member sees |
|---|---|
| 422 `invalid` with `field` `cards/{i}/title` | the message of the API under "Título" |
| 422 `invalid` on a formula or a format | at the bar or at "Formato", with the API's message (`formula-bar.md`, "The refusals of the server") |
| 422 `invalid` with `field` `cards` ("dados demais") | the `Alert` above |
| 409 `conflict` | **the conflict dialog of this page** (below) |
| 403 | page `ForbiddenState` ("Sem permissão para ver esta página") |
| 5xx, network | toast "Não foi possível salvar o card. Tente de novo." (stays until dismissed); the form stays as it is |

### Conflict (409) in the editor

Unlike the home, the editor keeps what the member typed (Q-H7):

```mermaid
flowchart TD
  A[Salvar card] --> B[PUT with the version read]
  B -- 200 --> C[Toast, back to the panel]
  B -- 409 --> D[AlertDialog: O dashboard foi alterado em outra tela]
  D --> E[Recarregar dashboard: GET /dashboard, draft kept]
  E --> F{Is this card still in the layout?}
  F -- yes --> G[Form keeps the typed card; Alert info: Confira e salve de novo]
  F -- no, new card --> G
  F -- no, it was removed elsewhere --> H[Alert info: Este card foi removido em outra tela. Ao salvar, ele volta ao fim do dashboard.]
  G --> A
  H --> A
```

- The dialog is an `AlertDialog` titled "O dashboard foi alterado em outra tela" with the API's text and one button "Recarregar dashboard".
- After it, an `Alert` `info` at the top of the form: "O dashboard mudou em outra tela. O que você digitou foi mantido: confira e salve de novo." The second save uses the new `version` and replaces or adds this card by `id` on top of the **current** layout, so the other change is never overwritten.

## States

| State | What the member sees |
|---|---|
| Loading (catalog and layout) | the header is real; the form as `Skeleton` field blocks (title, a measure block, two radio rows); `FormActions` disabled |
| Catalog failed | `Alert` `destructive` "Não foi possível carregar os dados do dashboard." with "Tentar de novo"; the form is not shown |
| Catalog with no measure | `Empty` icon `Lock`, "Você ainda não pode ver dados no dashboard", "Peça a um dono da companhia para liberar o acesso.", button "Voltar ao dashboard" |
| `/painel/{id}` of a card that is not in the layout (removed elsewhere, or a wrong link) | `NotFound`: icon `SearchX`, "Card não encontrado", "Ele pode ter sido removido. Volte ao dashboard e tente de novo.", button "Voltar ao dashboard" |
| New, empty | the form with one empty measure; focus on the measure picker; the preview says "Preencha o que falta para ver o resultado." |
| Editing | the form filled from the stored card; the preview runs at once |
| A stored card that points to a removed product or harvest | the figure stays in the bar, marked "não encontrado"; the preview says why there is no value, and the card can still be saved (AC-95) |
| Saved | toast and back to the panel |
| Dirty and leaving | the discard confirmation above |

## Components

`PageHeader` (breadcrumb), `Field` family, `Input`, `RadioGroup`, `Select`, `Card` (the preview), `Alert`, `AlertDialog`, `ConfirmDialog` `simple`, `FormActions`, `Skeleton`, `Spinner`, `Empty`, `sonner`. Feature-local: `CardEditor` (the page), `CardPreview` (debounce, drop of stale answers, uses `DashboardCard`), `TitleField` (counter, suggestion), `SizeField`, `FormatSelect`, and `FormulaBar` (`formula-bar.md`).

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open | reads the catalog and the layout | `GET /dashboard/catalog`, `GET /dashboard` |
| Change a field | updates the preview after 600 ms when valid | `POST /dashboard/preview` |
| Salvar card | validates, saves | `PUT /dashboard` |
| Cancelar | leaves (asks if dirty) | none |
| Recarregar dashboard (conflict) | reads the layout again, keeps the draft | `GET /dashboard` |

## Responsive and accessibility

- From 1024 px two columns (form, sticky preview); below, one column with the preview after the formula; the form never scrolls horizontally; 44 px targets.
- Labels are above the controls and always visible; the counter and the help line are tied by `aria-describedby`; errors by `aria-describedby` plus `aria-invalid`; `data-invalid` on `Field`.
- The preview region is `role="region"` with the name "Prévia do card"; the result is announced by a polite live region ("Prévia: R$ 182.340,55", or the state's sentence) **after the 600 ms and only when it changes**, never per keystroke.
- On open, focus goes to "Título" in edit and to the measure picker in new (the first thing to decide); on a failed save to the first invalid control; after a conflict reload to the `Alert`.
- "Tamanho" is a `RadioGroup` with a visible legend; each option's words carry the meaning, not the drawing.
- Reduced motion: no animated skeletons.

## Acceptance criteria covered

AC-4 (measure, filters, title suggested from the measure, the value and the filters in words), AC-5 (edit; saved for that member only), AC-8 and AC-8b (the safra and the required type: `formula-bar.md`), AC-9 to AC-13 (formulas, units warning, the incomplete-formula messages), AC-14 and AC-16 (a stored card that lost its permission opens with `no_permission` in the preview), AC-17 (the catalog follows the kind).
