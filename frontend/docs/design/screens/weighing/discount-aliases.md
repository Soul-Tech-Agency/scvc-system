# Descontos da balança

**Route:** `/balanca/codigos/descontos` · **Layout:** App · **Users:** the owner or manager and the office clerk who want to know which discounts the scale applies, and the one who tells the system which code is the moisture; read-only for anyone with only `discount_alias:read` · **Permission to open:** owner or `discount_alias:read`; marking a code as moisture or as impurity, also for the tickets already received, needs `discount_alias:update` · **Company kind:** grain merchant only

Rules: `backend/crates/weighing/docs/linking.md` (DiscountAlias with its `moisture` mark, Usecases: DiscountAlias get / list / update, Linking scale codes to the system, rule 6), `backend/crates/drying/docs/drying-cost.md` (the grain that went through the dryer). Routes: the module's Routes section and its `utoipa` annotations (`backend/crates/weighing/src/infra/http/discount_alias.rs`). Feature: `docs/product/features/drying-cost.md` (AC-2, AC-20, AC-23). Patterns: `design-system.md` 3.5 (`SectionNav`), 6.1, 6.2, 6.6, 6.8, 7.10, 8. The page follows `participant-aliases.md` without the link.

## Purpose

The scale applies discounts to a ticket (moisture, impurity, shrinkage, damaged grains, and any other it uses) and sends each with its code and name. A discount kind is not a fixed list: a new one appears here the first time a ticket brings it, with no change to the system.

Discount codes have nothing to link to. They exist so that every kind the scale uses is known and can be totaled by kind. The one thing a person does here is **tell the system which code is the moisture** ("É umidade"). A service contract that bills drying per moisture point reads the moisture from the discount marked here (`backend/crates/finance/docs/service-contracts.md`), so without a mark that line cannot be worked out.

Several codes of one scale may be marked (a scale can have "Umidade" and "Umidade extra"). Marking changes no weight, stock or money. It counts for the tickets that arrive after it (user, 2026-12-16): a ticket keeps the mark its code had when it arrived, unless the person says that the change counts for the ones already received too (The tickets already received, below).

The other mark is the impurity ("É impureza"; EST E12a): the discount that becomes the residue of the cleaning (quirera). The weight of the codes marked here enters the company's own stock as residue (Residue in `backend/crates/weighing/docs/stock.md`; `screens/inventory/residue-settings.md` chooses the product) only once that is switched on. Until then the screen says that the mark only identifies the discount and changes no stock; the sentence changes on the day it is switched on. A code is never both: the server refuses the second mark (`discount_mark_conflict`), and the person turns the other one off first.

The ticket correction uses the same codes to let the clerk choose a discount (`ticket-correction.md`); the mark does not affect it.

## Layout

```
+------------------------------------------------------------------------------+
| Descontos da balança                                                         |
| 4 descontos                                                                  |
| Os tipos de desconto que a balança aplica nos tickets. Eles aparecem aqui    |
| sozinhos, quando chegam no primeiro ticket que os usa. Marque o que é a      |
| umidade: é por ele que os contratos de serviço calculam a secagem cobrada    |
| por ponto de umidade. Mudar a marca vale só para os próximos tickets; os já  |
| lançados não mudam. Marque também o que é a impureza; por enquanto, essa     |
| marca só identifica o desconto e não muda o estoque.                         |
|                                                                              |
| (i) Nenhum desconto está marcado como umidade.                               |
|     Sem isso, os contratos de serviço não conseguem calcular a secagem       |
|     cobrada por ponto de umidade.                                            |
|                                                                              |
| Participantes | Produtos | Descontos                                         |
|                                                                              |
| [ (lupa) Buscar pelo nome ou código na balança (x) ] [ Balança: Todas v ]    |
| [ Umidade: Todos v ] [ Impureza: Todos v ]                    Limpar filtros |
| +--------------------------------------------------------------------------+ |
| | Desconto          Código  Balança             É umidade     É impureza   | |
| |--------------------------------------------------------------------------| |
| | Umidade           1       Balança da matriz   (o ) Não      (o ) Não     | |
| | Impureza          2       Balança da matriz   (o ) Não      (o ) Não     | |
| | Quebra técnica    3       Balança da matriz   (o ) Não      (o ) Não     | |
| | Grãos avariados   4       Balança da matriz   (o ) Não      (o ) Não     | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

After the owner turns on "Umidade" (code 1), its row reads `( o) Sim` with the switch on and the `info` alert above the filters disappears. When tickets already received would change, the row also has the button "Valer para os já recebidos" below the switch.

Phone (360 px): the search, and "Balança", "Umidade" and "Impureza" (in the "Filtros" sheet when the three show; up to two stay inline); each discount is a list item: the name on the first line, "código 1 · Balança da matriz" below in `text-muted-foreground`, and two last lines, "É umidade" and "É impureza", with the label at the left and the switch with "Sim" or "Não" at the right (each line is a 44 px target). "Valer para os já recebidos", when there is one, takes the full width right below "É umidade". No actions button.

## Components

`PageHeader` (no actions), `SectionNav`, `Alert` (`info`, the not-marked notice), `FilterBar` (`SearchInput`, `Select`, "Limpar filtros"), `DataTable` with `mobileRow` and the pager, `Switch` (with the word "Sim" or "Não" beside it), `Button` (`outline`) and `ConfirmDialog` (`default`) for the tickets already received, `Empty`, `Skeleton`, `RequirePermission`.

A `Switch` is right here, and not a `Checkbox`, because the mark applies at once, without a Save button (5.1).

## The notice

An `Alert` (`info`, `role="status"`) between the description and the `SectionNav`: title "Nenhum desconto está marcado como umidade.", text "Sem isso, os contratos de serviço não conseguem calcular a secagem cobrada por ponto de umidade." It is drawn when the company has at least one discount code and none is marked. It is read from `GET /discount-aliases?moisture=true&per_page=1` (`meta.total` of 0) and a company-wide `per_page=1` call for the first condition, whatever the filters say. A failed read draws no notice; the list works. Without `discount_alias:update` the second sentence is followed by "Peça a um dono da companhia ou a quem pode editar os descontos para marcar."

## The tickets already received

For a code marked, or taken off, late or by mistake (`linking.md`, Received tickets). The switch alone never reaches them.

- **Question after the switch:** when the moisture mark is saved, the screen reads how many tickets already received would change with it. Above 0, a `ConfirmDialog` opens; with 0, or when the count fails, nothing is said and the mark stays saved. The impurity mark never asks.
- **Button in the row:** "Valer para os já recebidos", under the "É umidade" switch, opens the same question later. It shows on a marked code while the count is above 0 (one count per marked code when the page opens), and on a code just taken off, from the count the switch read; an unmarked code is not counted when the page opens. It is hidden while the row's switch is being saved.
- **Title:** "Marcar «{desconto}» como umidade também nos tickets já recebidos?", or "Desmarcar «{desconto}» também nos tickets já recebidos?". A code without a name is "Código {código}".
- **Text:** "Isto muda a secagem e a taxa de {n} tickets já lançados." (the user's sentence; one: "de 1 ticket já lançado"). When some would have two moistures: "{m} deles ficam com duas umidades e deixam de ser cobrados." (one of many: "1 deles fica com duas umidades e deixa de ser cobrado."; the only one: "Ele fica com duas umidades e deixa de ser cobrado."). Always at the end: "Medição já emitida não muda.", because the count includes tickets of an issued statement.
- **Buttons:** "Só os próximos" (first focus; sends nothing, the mark is already saved) and "Valer para os já recebidos" (pending "Mudando…"). Success: toast "A mudança vale também para os tickets já recebidos.", and the row's button goes away.
- **What it sends:** the mark and the two numbers on the screen, always together.
- **The tickets changed meanwhile** (409 `received_tickets_changed`): the API's message in the dialog, the count is read again, the text shows the new numbers, and the person confirms again. Any other failure is a toast over the open dialog, and the count is read again too: after an answer that was lost, the change may already be done, and then the text is "Não há mais ticket já lançado para mudar." and the button only closes.
- **Closed months** are not held back: the mark moves no weight, stock or money. An open question is never swapped for another code's.
- **Histórico:** the record of the change shows "Tickets já recebidos que mudaram" (`received_tickets`) and "Ficaram com duas umidades" (`received_with_two_moistures`).

## Filters

No default filter. The order is the API's (newest code first: `created_at DESC, id DESC`), 20 per page.

| Control | Label / placeholder | Options | URL | API parameter |
|---|---|---|---|---|
| Search | placeholder "Buscar pelo nome ou código na balança"; hidden label "Buscar descontos"; matches part of the name or of the scale's code (`external_id`), without accents, capitals, or punctuation (Q70) | free text, 300 ms debounce | `busca` | `search` |
| Balança | "Balança: Todas" | Todas as balanças; the company's scales by name. **Shown only when the member may read scales and the company has two or more** | `balanca` (the id) | `scale_id` |
| Umidade | "Umidade: Todos" | Todos; Só os marcados como umidade (`true`); Só os não marcados (`false`) | `umidade` (the API's `true` or `false`) | `moisture` |
| Impureza | "Impureza: Todos" | Todos; Só os marcados como impureza (`true`); Só os não marcados (`false`) | `impureza` | `impurity` |

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Desconto | the name as the scale last sent it; "Código 1" in `text-muted-foreground` when the scale sent the code without a name (7.10) | left | `name` |
| Código | the scale's code for it | left, `tabular-nums` | `external_id` |
| Balança | the scale's name | left | `scale_name` |
| É umidade | with `discount_alias:update`: a `Switch` and beside it the word "Sim" (on) or "Não" (off), and below it "Valer para os já recebidos" when there are tickets to change; without it: only the word "Sim" or "Não" | left | `moisture` |
| É impureza | the same | left | `impurity` |

No row actions and no links: the first column is plain text because there is nothing to open. The page does not offer to change a name, a code, or the scale, and does not link to tickets (the ticket list has no filter by discount).

The switch's accessible name is "É umidade: {desconto} (código {código})", or "É impureza: …", read with its state; for a code without a name the first part is "Código {código}". The word beside it ("Sim", "Não") is the second signal besides the position and color of the switch.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; search; filter; page | changes the URL, then the query | `GET /discount-aliases?page=&per_page=&search=&scale_id=&moisture=&impurity=` (`weighing_discount_alias_list`) → `{ data: DiscountAliasData[], meta }`; an item is `id`, `scale_id`, `scale_name`, `external_id`, `name`, `moisture`, `impurity`, `created_at` |
| Turn the switch on or off (`discount_alias:update`) | shows the new state at once, sends it, and keeps it on success: toast "Desconto marcado como umidade." or "Desconto marcado como impureza." (on) or "Desconto desmarcado." (off). While the request runs the row's two switches are disabled. On any error the switch goes back to what it was and the API's message is a toast (a 403 also refreshes the member's permissions, section 8) | `PATCH /discount-aliases/{id}` with `{ moisture }` or `{ impurity }`, `true` or `false` (`weighing_discount_alias_update`); counts only for the next tickets |
| Count the tickets already received (after a moisture switch; on opening, for each marked code; `discount_alias:update`) | see The tickets already received | `GET /discount-aliases/{id}/received-tickets?moisture=` with the mark as it is now (`weighing_discount_alias_received_tickets`) → `{ data: { tickets, with_two_moistures } }` |
| Valer para os já recebidos (`discount_alias:update`) | see The tickets already received | `PATCH /discount-aliases/{id}` with `{ moisture, received_tickets, received_with_two_moistures }`; a field out of these four is a 400 |
| Limpar filtros | clears `busca`, `balanca`, `umidade`, and `impureza` | same list call |

When the list is filtered to "Só os não marcados" and a row is turned on, it stays in the list until the next read (the person sees the change they made); the next filter, page, or refetch drops it. The same for "Só os marcados" and a row turned off.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, the `SectionNav`, and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, no discount yet | `Empty` with icon `Percent`, title "Nenhum desconto ainda", text "Os descontos (umidade, impureza, quebra…) aparecem aqui quando chega o primeiro ticket que os usa. Depois, marque qual deles é a umidade e qual é a impureza." |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum desconto corresponde à busca ou aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| Switch refused | the switch returns to its state; toast with the API's message |
| Network failure on the switch | the switch returns; toast "Sem conexão com o servidor. Confira a internet e tente de novo." |
| Read-only (no `discount_alias:update`) | the two columns show "Sim" or "Não" as text; no switch, no count, no button |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |

## Responsive

360 px as above. From 768 px the table shows its five columns.

## Accessibility

- Table `caption` "Códigos de descontos da balança"; the `SectionNav` is a `nav` with an `aria-label`; the result count is announced politely after a filter changes.
- The switch is a real `role="switch"` with the name above; Space toggles it; focus stays on it after the change. Its target is 44 px high on phones (the whole line) and at least 24 px on desktop.
- The question takes the focus on "Só os próximos" and gives it back to the switch or to the button that opened it; when that button is gone, to the list. The row's button is named "Valer para os já recebidos: {desconto} (código {código})".
- The `info` notice is text with an icon, not color alone.

## Acceptance criteria covered

`docs/product/features/drying-cost.md`: **AC-2** (a member with `discount_alias:update` marks the code as moisture; the code carries `moisture: true`), **AC-20** (the mark is `weighing`'s `discount_alias:update`), **AC-23** (existing codes start unmarked: the column reads "Não" until someone marks it).

`docs/product/features/inventory-reality.md`: **AC-16** (the impurity mark; a code is never both).

## Open points

- The `moisture` filter of the list and the `PATCH` are in `backend/crates/weighing/docs/linking.md`; the operation id `weighing_discount_alias_update` follows the module's pattern and is confirmed when the backend is built (the module is in `backend/openapi.json` without them today).
- The page has no way to see which tickets a code touched (the ticket list has no filter by discount).
