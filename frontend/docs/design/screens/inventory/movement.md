# Um movimento

**Route:** `/estoque/movimentos/{id}` · **Layout:** App · **Users:** the office clerk and the owner or manager (to check a movement and, when it was a mistake, to reverse it) · **Permission to open:** owner or `movement:read`; to reverse, owner or `movement:create`

Rules: `backend/crates/inventory/CLAUDE.md` (Movement, MovementLine, Value objects, Average cost, Purchases, Input purchases, Transfer purposes, Reversing a movement, Transfer between companies, Tickets). Patterns: `design-system.md` 3.5 (Detail), 6.5 (estorno), 6.7, 6.9, 7.1, 7.2, 8, 9.

## Purpose

Show one movement completely: what it was, when it happened, where it came from, why, and each balance it changed with the quantity and, for products that are not grain, the cost. And, for the few movements that can be undone, offer the estorno.

A movement is never edited or deleted. This page tells the person how a mistake is fixed in each case, so nobody has to guess.

## Layout

```
+------------------------------------------------------------------------------+
| Movimentos / Saída de Diesel S10                                             |
|                                                                              |
| Saída de Diesel S10   [Saída]                            [ Estornar ]        |
|                                                                              |
| O movimento                                                                  |
|   Aconteceu em    14/10/2026 14:30                                           |
|   Registrado em   14/10/2026 14:32                                           |
|   Origem          Manual                                                     |
|   Usado na safra  Soja 2025/26                                               |
|   Comprador       —                                                          |
|   Motivo          Abastecimento da colheitadeira                             |
|                                                                              |
| Linhas do movimento                                                          |
| +--------------------------------------------------------------------------+ |
| | Produto      Dono                  Safra   Quantidade        Custo       | |
| | Diesel S10   Estoque da companhia  —       −1.200 L       R$ 7.320,00    | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Como corrigir                                                                |
|   (texto conforme o tipo; ver abaixo)                                        |
|                                                                              |
| Ver o histórico deste movimento                                              |
+------------------------------------------------------------------------------+
```

`max-w-3xl`; the lines table may use the full width. A reversed movement has the badge "Estornado" next to the kind badge and, under "Origem", the row "Estornado por" with a link to the reversal ("Estorno de 14/10/2026 15:10"). A reversal has the row "Estorno do movimento" with a link to the original.

Phone (360 px): the pairs stack; each line is a block: the product as a heading, then "Dono", "Safra", "Quantidade", and "Custo" as labelled pairs. "Estornar" goes under the title, full width, `outline`.

## Components

`PageHeader` with `Breadcrumb`, `LabeledValue` (`dl`), `Table`, `Badge`, `Quantity`, `Money`, `DateTime`, `Button` (`outline`), a `Dialog` for the estorno (6.5), `Textarea`, `Alert`, `Skeleton`, `RequirePermission`.

## Content

**Title:** "{Tipo} de {produto}": "Entrada de Soja", "Saída de Diesel S10", "Transferência de Soja", "Ajuste de Ureia 46%", "Perda de Soja", "Estorno de Soja". The kind badge comes from 6.9.

| Label | Content | Shown when | API field |
|---|---|---|---|
| Aconteceu em | `DateTime` | always | `occurred_at` |
| Registrado em | `DateTime` | always | `created_at` |
| Origem | "Manual", "Ticket", "Compra", "Compra de insumo", or "Estorno"; for "Ticket", the text is a link to `/balanca/tickets/{origin_id}` with `ticket:read` | always | `origin`, `origin_id` |
| Objetivo | "Compra", "Venda", or "Correção" | a transfer inside one company | `transfer_purpose` |
| Comprador | the partner's name | an exit with a buyer | `counterparty_id` |
| Usado na safra | the harvest's name, as a link to `/estoque/safras/{id}/custos` (with `harvest:read`) | an exit or loss of a product that is not grain, when it says so | `used_in_harvest_id` |
| Motivo | the text | when there is one (adjustments and losses always have one) | `reason` |
| Estorno do movimento | link to the original | origin Estorno | the origin's id |
| Estornado por | link to the reversal | the movement was reversed (Q21) | Q21 |

**Linhas do movimento:** one row per balance it changed.

| Column | Content | Alignment | API field |
|---|---|---|---|
| Companhia | the company's name; only when the movement is a transfer between companies ("Outra companhia" if the person is not a member of the other one) | left | the line's `company_id` |
| Produto | name | left | the line's product |
| Dono | the partner's name, or "Estoque da companhia" | left | `owner_id` |
| Safra | for grain, the harvest or "Sem safra"; otherwise "—" | left | `harvest_id` |
| Quantidade | signed `Quantity`; for grain, the sacas under the kilos | right | `quantity` |
| Custo | `Money`, **without sign** (the sign of the quantity already says if it entered or left); "—" for grain | right | `cost` |

## Como corrigir (what the page says in each case)

The block appears when the movement is not already reversed. It is plain text, with the action when there is one.

| The movement | Text | Action |
|---|---|---|
| A transfer with purpose Compra or Venda, or an entry of a purchase of supplies | "Se este movimento foi registrado por engano, você pode estornar. O estoque volta ao que era e o movimento original continua no histórico." | the button "Estornar" (owner or `movement:create`) |
| A transfer with purpose Correção | "Uma correção se desfaz com outra correção." | the link "Registrar outra correção" to `/estoque/movimentos/novo?tipo=transfer` |
| A movement of a ticket (origin Ticket) | "Este movimento veio de um ticket da balança. Para desfazer, desfaça o lançamento no ticket." | the link "Ver o ticket" to `/balanca/tickets/{origin_id}` (with `ticket:read`; without it the text stays and there is no link) |
| Any other (a manual entry, exit, adjustment, or loss; a reversal) | "Este movimento não pode ser estornado. Para corrigir um erro, registre um ajuste ou uma transferência de correção." | the links "Registrar ajuste" and "Registrar transferência" (with `movement:create`) |

## Estorno

The button "Estornar" opens a `Dialog` (6.5, not an `AlertDialog`, because it has a field):

```
+------------------------------------------------------------+
| Estornar a compra de Soja?                                 |
| O estoque volta ao que era antes. O movimento original     |
| continua no histórico e um movimento de estorno é criado.  |
| O financeiro cancela a compra e remove o título dela. Se o |
| título já tem baixa, ele é mantido e marcado como          |
| estornado. Para desfazer uma compra já paga, desfaça a     |
| baixa antes de estornar.                                   |
|                                                            |
| Motivo (opcional)                                          |
| [__________________________________________________]      |
|                                                            |
|                          [ Cancelar ] [ Estornar ]         |
+------------------------------------------------------------+
```

- **Title:** "Estornar {registro}?", where the registro is "a compra de {produto}", "a venda de {produto}", or "a entrada de {produto}" (entry of a purchase of supplies).
- **Body:** the first two sentences always; the financial sentence by case: purchase as above; sale: "O financeiro cancela a venda e remove o título dela. Se o título já tem baixa, ele é mantido e marcado como estornado."; purchase of supplies: "Todas as entradas desta compra de insumo são estornadas juntas, e o financeiro cancela a compra e remove o título dela. Se o título já tem baixa, ele é mantido e marcado como estornado."
- **Field:** "Motivo (opcional)", `Textarea`, 3 rows (Q20: if the API takes no reason, the field goes away).
- **Buttons:** "Cancelar" and "Estornar" (`destructive`). Pending: "Estornando…", both disabled. The dialog does not close until the answer comes.
- **Success:** the dialog closes; toast "{Registro} estornado." ("Compra estornada.", "Venda estornada.", "Entrada estornada."); the page reloads with the badge "Estornado" and the link to the reversal; the "Estornar" button and the "Como corrigir" block are gone.
- **Errors, inside the dialog as an `Alert` (destructive) with the API's message:** `insufficient_stock`, with the extra line "O estoque já não tem a quantidade. Por exemplo, o grão comprado já foi vendido."; `movement_not_reversible` ("Este movimento não pode ser estornado." or the API's text); any other error as in section 9.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the movement with its lines | `GET /movements/{id}` (inventory, movement get) |
| Estornar | as above | `POST /movements/{id}/reverse` (inventory, reverse movement), with `{ reason? }` (Q20) |
| Ver o histórico deste movimento (owner or `change_record:read`) | goes to `/auditoria/alteracoes?entidade=movement&registro={id}` | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area, then skeleton pairs and 1–2 line blocks |
| Loaded | as in the layout |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para movimentos" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Reversing | the dialog's button "Estornando…" |
| Success | the toast above and the new state of the page |

## Responsive

360 px as above. The estorno dialog is full width with 16 px margins, its buttons stacked (the confirm on top), and the text area 3 rows.

## Accessibility

- `h1` is the title ("Saída de Diesel S10"); the sections are `h2`; the pairs are `dl`; the lines are a real table with a hidden `caption` "Linhas do movimento".
- The signs of the quantities are written ("−1.200 L"); the badges carry words and icons.
- The dialog is `role="dialog"` with title and description; focus starts on the "Motivo" field, "Estornar" is not the initial focus; focus returns to the "Estornar" button, or to the page heading when the button is gone.
- The links to the reversal and to the original have text that says where they go ("Estorno de 14/10/2026 15:10").

## Acceptance criteria covered

None (no feature spec). Derived from the inventory rules: a movement is never edited or deleted; only a transfer with purpose Purchase or Sale, or an entry of an input purchase, that was not reversed yet can be reversed (`movement_not_reversible` otherwise); the reversal flips the lines' signs and costs; a balance without the quantity gives `insufficient_stock` and nothing is written; a Correction is undone with another Correction; a ticket's movement is undone through `weighing`; the movement is visible in both companies of a transfer between companies.

## Open points

- The reason (Q20) and the reversed mark (Q21) are in `design-system.md`, 14.2.
- The sentences about what `finance` does on an estorno follow the inventory doc and the finance rules that exist today; they are provisional until the finance screens (#9) are designed.
- A movement of a ticket links to the ticket page (`screens/weighing/ticket.md`), where "Desfazer lançamento" reverses it through `weighing`.
