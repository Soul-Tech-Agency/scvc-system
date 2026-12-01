# Card editor (new and edit)

**Routes:** `/painel/novo` (new card) and `/painel/{id}` (edit; `{id}` is the card's id in the member's layout) · **Layout:** App · **Users:** any member (their own dashboard only) · **Permission:** none; the catalog offers only what the member may read · **Company kinds:** every kind; the catalog follows the kind (AC-17) · **Backlog:** #80 S1 (AC-4, AC-5, AC-8b, AC-9 to AC-13)

Rules: `custom-dashboard.md` and ADR 0030 (D2, D3, D6, D7, D11). Patterns: `design-system.md` 6.3 (forms), 6.12 (pickers), 7 (inputs), 6.8 (messages), 9 (errors), 10, 11. The "O que mostrar" block is its own file: `formula-builder.md`. The card shown in the preview is `card.md`.

## Purpose

Create a card or change one, with the live result in front of the member. One job: say what the card shows, in the member's words, and save it. A one-measure card is the common case and takes **two decisions** (pick the measure, confirm its filters) before "Salvar".

**Why a page and not a dialog** (ADR 0030 D11, Delta 3, adopted this: the editor is a page): the editor has a title, the formula with its filters (up to 4 or 5 fields per measure, several measures), a size, a format, and a preview. `design-system.md` 6.4 keeps `Dialog` for one short task with at most 4 fields and sends everything else to a page; a dialog would also have pickers (popovers and bottom sheets) open on top of it on a phone, which 6.4 forbids for dialogs.

## Layout

Desktop (1280 px): the form on the left (`max-w-2xl`), the preview sticky on the right.

```
Resumo / Novo card                                                             
Novo card
Escolha o que o card mostra. Você vê o resultado ao lado enquanto monta.

+------------------------------------------+   +--------------------------------+
| Título                                   |   | Prévia                         |
| [ Estoque · Soja                      ]  |   | +----------------------------+ |
| 21/60 · Os títulos dos cards entram na   |   | | Estoque · Soja           ⋯ | |
| exportação dos dados da companhia.       |   | | 3.000,00 sc                | |
|                                          |   | | Safra atual: Soja 2026/27  | |
| O que mostrar                            |   | +----------------------------+ |
| (formula-builder.md)                     |   | Calculado às 14:32             |
|   Número  [ Estoque              v ]     |   +--------------------------------+
|   Produto [ Soja                 v ]     |
|   Safra   [ Safra atual          v ]     |
|   Tipo    [ Todas em andamento   v ]     |
|   Estoque [ Da companhia         v ]     |
|   [ Combinar com…  v ]                   |
|                                          |
| Aparência                                |
|   Tamanho  (o) Pequeno ( ) Médio ( ) Largo
|   Formato  [ Automático (pela unidade) v]|
+------------------------------------------+
[ Cancelar ]                    [ Salvar card ]   <- FormActions
```

Regions:

1. **`PageHeader`**: breadcrumb "Resumo" > "Novo card" (or "Editar card"), `h1` "Novo card" / "Editar card", description "Escolha o que o card mostra. Você vê o resultado ao lado enquanto monta." (edit: "Mude o que o card mostra ou como ele aparece."). The breadcrumb's "Resumo" goes to `/painel`.
2. **Form** (`FieldGroup`): "Título", then the block "O que mostrar" (`formula-builder.md`), then the "Aparência" `FieldSet` ("Tamanho", "Formato").
3. **Preview** (`Card` headed "Prévia", sticky at `top-20` from 1024 px): the card of `card.md`, evaluated live; below it the line "Calculado às {HH:MM}" (the time of the last evaluation) or the state.
4. **`FormActions`**: "Cancelar" (`outline`) and "Salvar card" (`default`), sticky on phones; summary text (left): empty, or "Há alterações não salvas" once dirty.

Phone (360 px): one column in this order: title, "O que mostrar", **Prévia** (a plain card, full width, right after the formula so the member sees the result of what they just built), "Aparência", then the sticky `FormActions`. The measure picker opens as a bottom `Sheet` (6.12). Every control 44 px.

## Fields

| Field | Component | Mask / format | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Título | `Input` with a counter "21/60" | text, trimmed, no line break | yes | the **suggested title** (below) | empty: "Informe o título do card." · over 60: "O título pode ter até 60 caracteres." | `cards[i].title` |
| O que mostrar | `FormulaBuilder` | see `formula-builder.md` | yes | one empty measure | the builder's messages | `cards[i].formula` |
| Tamanho | `RadioGroup` of three, each a bordered label | — | yes | "Pequeno" | — | `cards[i].width` (1, 2, 3) |
| Formato | `Select` | — | yes | "Automático (pela unidade)" | — | `cards[i].format` (`auto`, `number`, `integer`, `percent`) |
| (not shown) kind | — | — | — | `number` | — | `cards[i].kind` (S1 has only `number`) |
| (not shown) id | — | — | — | a new UUID made on opening `/painel/novo`; kept when editing | — | `cards[i].id` |

- **Título.** The help line under the field (`FieldDescription`): "Os títulos dos cards entram na exportação dos dados da companhia." (approved (PO, 2026-12-01); ADR 0030 D4/D8: the titles are in the export and in the change records). Title control characters and line breaks are refused by the field (not typed).
- **Suggested title (AC-4).** Until the member types in the field, the title follows the card: one measure, "{Medida}" plus the product and the harvest's words when there are some: "Estoque · Soja · Soja 2026/27" (fixed harvest) or "Estoque · Soja" (current harvest; the card's body says which); a formula: the member must write it ("Caixa projetado"), so the field starts empty and the message "Informe o título do card." appears on "Salvar". A suggestion longer than 60 characters is cut at 60 with "…". Once the member edits the field, the suggestion stops following. The link-style button "Usar o título sugerido" (`Button` `link` `sm`) appears beside the counter only when the field was edited and differs from the suggestion.
- **Tamanho.** Labels with a drawing of the width, each with words: "Pequeno" (hint "1 de 3 colunas"), "Médio" ("2 de 3 colunas"), "Largo" ("a linha toda"). On a phone every card is one column whatever the choice; the hint under the group says "No celular, todos os cards ocupam a linha toda." (approved (PO, 2026-12-01)).
- **Formato.** Options: "Automático (pela unidade)", "Número", "Número inteiro", "Porcentagem". The `FieldDescription` of "Porcentagem": "Mostra 0,25 como 25,00 %. Use em contas que dividem uma coisa por outra da mesma unidade." The "Automático" option is always right for the card's unit; the others are for the member who wants them. **The API applies the format** (ADR 0030 D2, D5), so the preview shows what the card will show; the screen never rounds.
- **"Porcentagem" only on a result with no unit** (ADR 0030 D2): the option is `disabled` while the preview's `unit` is a real unit (R$, sc, kg, t, R$/sc, the product's own), with the description line "Use porcentagem só em uma divisão entre valores da mesma unidade." A result of `none` (a ratio, a mix with the units warning) or `count` accepts it. While the preview has not run (an invalid form) the option stays enabled and the API decides. If the member had chosen "Porcentagem" and then changes the formula to a result with a unit, the field shows that sentence as its error (`aria-invalid`), the preview is requested with "Automático" meanwhile, and "Salvar card" is blocked until the format is changed. The API's 422 on `cards/{i}/format` shows the same sentence at the field.

## The preview

- It is the real card (`card.md`) fed by `POST /dashboard/preview` with the unsaved card (`{ card }`). Nothing is stored.
- **When it runs:** 600 ms after the last change, **only when the card is valid** (every required field of the formula is filled and no client validation message is showing). While the form is not valid the preview shows the muted line "Preencha o que falta para ver o resultado." (no skeleton, no call). The title, size and format change the preview at once, with no call (they are not in the value).
- **While it runs:** the previous preview stays at `opacity-60` with `aria-busy="true"`; the first time, a `Skeleton`. A response that arrives after a newer request was sent is dropped.
- **Result:** the card's value or its state, with the card's texts (`card.md`): a measure the member cannot read does not reach the editor (the catalog does not offer it), but a **saved** card that lost its permission opens in the editor with the `no_permission` state in the preview and the measure shown as the stored one.
- **The units warning** appears in the preview card and, in the form, under the formula as an `Alert` `warning` with the same sentence ("Atenção: este card combina unidades diferentes (R$ e sc).", AC-11).
- **A harvest preview is for today:** a card with "Safra atual" previews today's harvest in Brasília time; the preview card names it ("Safra atual: Soja 2026/27").
- **Busy** (503): the preview retries once after 2 s; then the preview shows "O painel está ocupado. Tente de novo em instantes." with "Tentar de novo". **The save does not depend on the preview** (the API validates the layout on its own), so a busy preview never blocks "Salvar card".
- **Heavy** (422 with the message "O painel tem dados demais para calcular de uma vez. Remova alguns cards."): shown as an `Alert` `destructive` at the top of the form with the API's text and the link "Voltar ao painel"; the member removes a card on the home and comes back (the editor keeps the draft in the browser, below).

## Saving

"Salvar card" does, in order:

1. Client validation of the whole form (every field and the formula, below). On failure, focus goes to the first invalid control and a summary is not repeated (the messages are at the fields; the page's polite status says "Corrija os campos marcados."). No call.
2. `GET /dashboard` to know the current `version` and cards (the editor reads it when it opens and uses that `version`; it is read again only on a conflict).
3. `PUT /dashboard` with that `version` and the layout: the saved cards in their order with this card **replaced by `id`** (edit) or **added at the end** (new).
4. Success: toast "Card salvo."; back to `/painel`; focus on the saved card's title. The home shows the new card with its value already read by the preview (it reads the values again when it opens).
5. At 24 cards, a new card cannot be added: "Salvar card" shows the message "O painel tem o máximo de 24 cards. Remova um para adicionar outro." (an `Alert` `warning` at the top; the member can still edit an existing card). The API's 422 is the backup.

Pending: "Salvar card" shows `Spinner` + "Salvando…", the form is `disabled`. Esc and "Cancelar" leave without saving; a dirty form asks first (`ConfirmDialog` `simple`: "Descartar as alterações?" / "O que você mudou neste card não será salvo." / "Continuar editando" and "Descartar"). The browser's `beforeunload` guard also applies.

**The draft** is kept in `sessionStorage` per company, card id, and member while the form is dirty, as the step forms do (6.20), so a reload, the "Voltar ao painel" detour, or a conflict does not lose what was typed. It is cleared on a save, on "Descartar", and on sign-out.

### Errors on save

| Answer | What the member sees |
|---|---|
| 422 `invalid` with `field` `cards/{i}/title` | the message of the API under "Título" |
| 422 `invalid` with `field` `cards/{i}/format` | "Use porcentagem só em uma divisão entre valores da mesma unidade." at "Formato" |
| 422 `invalid` with `field` `cards/{i}/formula` (limits, a harvest on a product with no harvest, a leaf without type) | the API's message in the builder's error line, and the leaf it names when the message names a product; the client's own validation catches the same cases first |
| 422 `invalid` with `field` `cards` ("dados demais") | the `Alert` above |
| 409 `conflict` | **the conflict dialog of this page** (below) |
| 403 | page `ForbiddenState` ("Sem permissão para ver esta página") |
| 5xx, network | toast "Não foi possível salvar o card. Tente de novo." (stays until dismissed); the form stays as it is |

### Conflict (409) in the editor

Unlike the home, the editor keeps what the member typed (Q-H7, decided by the user):

```mermaid
flowchart TD
  A[Salvar card] --> B[PUT with the version read]
  B -- 200 --> C[Toast, back to the panel]
  B -- 409 --> D[AlertDialog: O painel foi alterado em outra tela]
  D --> E[Recarregar painel: GET /dashboard, draft kept]
  E --> F{Is this card still in the layout?}
  F -- yes --> G[Form keeps the typed card; Alert info: Confira e salve de novo]
  F -- no, new card --> G
  F -- no, it was removed elsewhere --> H[Alert info: Este card foi removido em outra tela. Ao salvar, ele volta ao fim do painel.]
  G --> A
  H --> A
```

- The dialog is an `AlertDialog` titled "O painel foi alterado em outra tela" with the body "Recarregue para ver a versão atual." (`home.md`, Conflict) and one button "Recarregar painel".
- After it, an `Alert` `info` at the top of the form: "O painel mudou em outra tela. O que você digitou foi mantido: confira e salve de novo." The second save uses the new `version` and replaces or adds this card by `id` on top of the **current** layout, so the other change is never overwritten.

## States

| State | What the member sees |
|---|---|
| Loading (catalog and layout) | the header is real; the form as `Skeleton` field blocks (title, a measure block, two radio rows); `FormActions` disabled |
| Catalog failed | `Alert` `destructive` "Não foi possível carregar os dados do painel." with "Tentar de novo"; the form is not shown |
| Catalog with no measure | `Empty` icon `Lock`, "Você ainda não pode ver dados no painel", "Peça a um dono da companhia para liberar o acesso.", button "Voltar ao painel" |
| `/painel/{id}` of a card that is not in the layout (removed elsewhere, or a wrong link) | `NotFound`: icon `SearchX`, "Card não encontrado", "Ele pode ter sido removido. Volte ao painel e tente de novo.", button "Voltar ao painel" |
| New, empty | the form with one empty measure; focus on the measure picker; the preview says "Preencha o que falta para ver o resultado." |
| Editing | the form filled from the stored card; the preview runs at once |
| A stored card that points to a removed product or harvest | the builder shows the stored measure, the filter that no longer exists as a field error "Este produto não existe mais. Escolha outro." / "Esta safra não existe mais. Escolha outra.", and the preview is `unavailable` |
| Saved | toast and back to the panel |
| Dirty and leaving | the discard confirmation above |

## Components

`PageHeader` (breadcrumb), `Field` family, `Input`, `RadioGroup`, `Select`, `Card` (the preview), `Alert`, `AlertDialog`, `ConfirmDialog` `simple`, `FormActions`, `Skeleton`, `Spinner`, `Empty`, `sonner`. Feature-local: `CardEditor` (the page), `CardPreview` (debounce, drop of stale answers, uses `DashboardCard`), `TitleField` (counter, suggestion), `SizeField`, `FormatSelect`, and `FormulaBuilder` (`formula-builder.md`).

## Actions and calls

| Action | What it does | Call |
|---|---|---|
| Open | reads the catalog and the layout | `GET /dashboard/catalog`, `GET /dashboard` |
| Change a field | updates the preview after 600 ms when valid | `POST /dashboard/preview` |
| Salvar card | validates, saves | `PUT /dashboard` |
| Cancelar | leaves (asks if dirty) | none |
| Recarregar painel (conflict) | reads the layout again, keeps the draft | `GET /dashboard` |

## Responsive and accessibility

- From 1024 px two columns (form, sticky preview); below, one column with the preview after the formula; the form never scrolls horizontally; 44 px targets.
- Labels are above the controls and always visible; the counter and the help line are tied by `aria-describedby`; errors by `aria-describedby` plus `aria-invalid`; `data-invalid` on `Field`.
- The preview region is `role="region"` with the name "Prévia do card"; the result is announced by a polite live region ("Prévia: R$ 182.340,55", or the state's sentence) **after the 600 ms and only when it changes**, never per keystroke.
- On open, focus goes to "Título" in edit and to the measure picker in new (the first thing to decide); on a failed save to the first invalid control; after a conflict reload to the `Alert`.
- "Tamanho" is a `RadioGroup` with a visible legend; each option's words carry the meaning, not the drawing.
- Reduced motion: no animated skeletons.

## Acceptance criteria covered

AC-4 (measure, filters, title suggested from the measure, the value and the filters in words), AC-5 (edit; saved for that member only), AC-8 and AC-8b (the safra and the required type: `formula-builder.md`), AC-9 to AC-13 (formulas, units warning, the incomplete-formula messages), AC-14 and AC-16 (a stored card that lost its permission opens with `no_permission` in the preview), AC-17 (the catalog follows the kind).
