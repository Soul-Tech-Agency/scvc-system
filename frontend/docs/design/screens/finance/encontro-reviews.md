# Encontros de contas: operações desfeitas no estoque para conferir (#126, E0-UX)

**Route:** `/financeiro/encontros/para-conferir` (the second tab of `encontros.md`) · **Layout:** App · **Users:** the owner and the finance office, whoever follows the stock and the finance together · **Permission to open:** owner, or `settlement:read` **and** `title:read` (ADR 0048 D6.4) · **Company kinds:** farm and grain merchant · **Status:** proposed; texts marked (proposed) wait for the user

Feature: `docs/product/features/offset-settlement.md` (AC-20c, Q-16, Q-20 (encontro)). Contract: ADR 0048 D6.4 and its `.openapi.yaml` (`finance_offset_encontro_review_list`, `GET /offsets/encontro-reviews`). Related: `encontro-title-marks.md` (the notice on the conta, section 4), `encontro-reverse-dialog.md`, `scale-review.md` (a different review: tickets of the scale).

## Where it lives (the designer's decision, AC-20c)

A tab of the encontros page: **“Para conferir”**, beside “Encontros”, with the count in its name (“Para conferir (2)”). Reasons: the item is an encontro that needs a person's look, so it belongs with the encontros; it is rare (a race), so it takes no entry of its own in the sidebar; the count in the tab is how the owner finds out. The count is read on the “Encontros” tab too (one `GET`, `meta` or the length of `data`), and the tab shows no number while loading or on error. When the count is above 0, the “Encontros” tab also carries a small `Alert` `warning` above the table: “{n} operação desfeita no estoque tem encontro de contas ativo. Veja em Para conferir.” (“{n} operações desfeitas no estoque têm encontro de contas ativo.”) (proposed), a link, `role="status"`. No banner on the other finance screens.

## Purpose

When the stock undid an operation (a purchase, a sale, a withdrawal or an input purchase) at the very moment an encontro was recorded on its conta, the operation stays “Desfeita”, the conta and the encontro stay as they were (nothing is reversed automatically) and a person must look. This list shows those cases, one per operation, and leads to the conta where the owner can reverse the encontro. It is not a place to fix anything.

```mermaid
flowchart TD
    A["Aba Para conferir"] --> B["GET /offsets/encontro-reviews"]
    B -->|"vazia"| C["Estado vazio: nada para conferir"]
    B -->|"itens"| D["Lista"]
    D -->|"Ver o encontro"| E["Conta, âncora #encontro-{id}"]
    E -->|"dono: Estornar o encontro"| F["Item sai da lista"]
    D -->|"Conferido (Q-20 b)"| G["Dialog: marcar como conferido"]
    G -->|"confirmar"| H["Item sai da lista; fica em Conferidos"]
```

## 1. Layout

```
+----------------------------------------------------------------------------------------+
| Encontros de contas                                                                    |
| [ Encontros ] [ Para conferir (2) ]                                                    |
|                                                                                        |
| Operações desfeitas no estoque cuja conta tem encontro de contas ativo. Nada foi       |
| estornado sozinho: confira o encontro e, se for o caso, peça a um dono para estornar.  |
|                                                                                        |
| 2 operações                                       (Q-20 b) Situação [ Para conferir v ]|
| +------------------------------------------------------------------------------------+ |
| | Operação              Conta                    Encontro                            | |
| | Compra de 14/09/2026  Compra de milho · 1      25/09/2026 · R$ 49.185,00           | |
| |                       a pagar de João Pereira  Motivo: Acordo de 25/09: milho…     | |
| |   Operação desfeita no estoque com encontro de contas ativo: confira o encontro.   | |
| |                                  [ Ver o encontro ]      [ Conferido ] (Q-20 b)    | |
| +------------------------------------------------------------------------------------+ |
+----------------------------------------------------------------------------------------+
```

## 2. Components

`PageHeader`, `SectionNav`, `Table`, `Money`, `Badge`, `Alert`, `Button`, `Dialog` (Q-20 b), `Empty`, `Skeleton`, `ForbiddenState`. No filter bar in variant (a); one `Select` in variant (b). No pagination (the list is a small derived read; the API sends all items).

## 3. The table

| Column | Content | Alignment | API field |
|---|---|---|---|
| Operação | the kind and its date as a link to the operation: “Compra de grão de {data}” → `/comercial/compras/{id}`; “Venda de {data}” → `/comercial/vendas/{id}`; “Retirada de {data}” → `/comercial/retiradas/{id}`; “Compra de insumos de {data}” → `/financeiro/compras-de-insumos/{id}`; plain text when the member cannot read it; the badge “Desfeita” (`secondary`, `Undo2`) | left | `operation.kind`, `.id`, `.date` |
| Conta | “{descrição} · parcela {n}” as a link to the conta, and under it “a pagar” or “a receber” | left | `title.description`, `.installment_number`, `.kind`, `.title_id` |
| Encontro | “{data do acordo} · {R$}” (`Money`, right-aligned in its own cell on desktop) and “Motivo: {motivo}” (two lines at most) | left / right | `encontro.settled_on`, `.amount`, `.reason` |

Second row of each item (muted, full width): the text of the spec, **“Operação desfeita no estoque com encontro de contas ativo: confira o encontro.”** (proposed). Actions at the end of that row: **“Ver o encontro”** (`outline`, `sm`; named “Ver o encontro de 25/09/2026 na conta {descrição}”) goes to the conta of the item with the anchor `#encontro-{encontro.id}`.

“Estornar” is **not** offered here: the reversal needs the conta's version and goes through its page, where the owner sees both contas (`encontro-reverse-dialog.md`). The list leaves the item by itself when the encontro is reversed (the read is derived, nothing to dismiss).

Order: the API's. The reason after a partner's data-deletion request reads “Removido a pedido do titular”, as stored.

## 4. Open variant, Q-20 (encontro): a “Conferido” action

The derived list also shows cases that are not races (an operation already undone whose conta was settled and then received an encontro), and in variant (a) an item leaves **only** when its encontro is reversed. The user has not decided.

| | (a) as the ADR derives it (nothing new to store) | (b) “Conferido”, recommended |
|---|---|---|
| What the owner sees | the list above, with no action beyond “Ver o encontro”; an item that was checked and found right stays for good | the same, plus the button **“Conferido”** on each item, and the `Select` “Situação: Para conferir / Conferidos / Todos” (default “Para conferir”) |
| The effect | none | the item moves to “Conferidos” with “Conferido por {nome} em {dd/MM/yyyy}”; the count of the tab counts only “Para conferir” |
| Cost | a list that never empties stops being read | one more write and its audit; a small table the Architect designs |

If (b) is decided:

- **Who may mark:** proposed, owner or `settlement:create`; the Architect and the user confirm (the spec does not say). The button is not drawn for others.
- **The dialog** (`ConfirmDialog` `simple`, no field): title “Marcar como conferido?”, body “Fica registrado com o seu nome e a data. A operação sai desta lista. O encontro e as contas não mudam.” (proposed), buttons “Cancelar” and **“Marcar como conferido”** (`default`, pending “Marcando…”). Success toast “Operação marcada como conferida.” (proposed); focus goes to the next item's button, or to the heading when none remains.
- **Conferidos**: the row keeps its text, loses the button, gains the badge “Conferido” (`outline`, `Check`) and the line “Conferido por {nome} em {data}.”; no undo in this slice.
- **If the encontro is reversed later** the item leaves every view (the derived rule).
- **API gap** (**Shared change 1**): the contract has no “checked” write or field; the Architect adds them (`checked_by`, `checked_at` on the item and a write such as `POST /offsets/encontro-reviews/{operation_id}/checked`) if (b) is chosen. Names are provisional.

The page is designed so that variant (a) is the same screen without the button and the `Select`.

## 5. States

| State | What the user sees |
|---|---|
| Loading | header and tabs at once; 3 `Skeleton` rows; hidden text “Carregando…”; the tab's count absent |
| Empty | `Empty` (`CircleCheck`): title “Nada para conferir”, text “Quando o estoque desfizer uma operação cuja conta tem encontro de contas ativo, ela aparece aqui.” (proposed); no button |
| Empty, Q-20 (b), “Conferidos” | “Nenhuma operação conferida ainda.” (proposed) |
| Error | `Alert` destructive with the API's message and “Tentar de novo” |
| No permission | `ForbiddenState`; the tab and the entry are not drawn |
| Partner purged | the reason reads “Removido a pedido do titular”; everything else as usual |
| Closed month | no effect on this list; the owner's reversal on the conta may be refused (`encontro-reverse-dialog.md` section 4) |
| Success of “Conferido” | section 4 |
| Counts | “1 operação” / “2 operações” |

## 6. Responsive

360 px: each item is a block: the operation (link, 44 px) and the badge, the conta (link), “{data} · {R$}” and the reason, the muted sentence, then “Ver o encontro” full width and “Conferido” full width under it, 44 px each. The tab names fit by shortening only the count: “Para conferir (2)”. The wide table is not used below 1024 px.

## 7. Accessibility

- `h1` “Encontros de contas”; the list is a real table with a hidden `caption` “Operações desfeitas no estoque para conferir”; on the phone it is a list (`ul`) of articles each named by its operation.
- The tab's count is part of its accessible name; the `Alert` about the count is `role="status"`.
- Each action names its item (“Ver o encontro de 25/09/2026 na conta Compra de milho”; “Marcar como conferido: Compra de 14/09/2026”).
- “Desfeita” and “Conferido” are words with icons.

## 8. Acceptance criteria covered

AC-20c (the list and its sentence; where it lives), AC-20a and AC-20b are screens of `weighing` and `inventory` that show the API's “Estorne o encontro de contas primeiro.” (`encontro-title-marks.md` section 2.6). Q-16 (a) and Q-20 (encontro): both variants.

## 9. Texts marked “proposed”

The sentence of each item (the spec's) · the page description · the `Alert` about the count and its singular and plural · “Nada para conferir” and its text · “Ver o encontro” · variant (b): “Conferido”, “Marcar como conferido?”, its body, “Marcar como conferido”, “Marcando…”, “Operação marcada como conferida.”, “Conferido por {nome} em {data}.”, “Nenhuma operação conferida ainda.”.

## 10. Shared changes and gaps

1. **Q-20 (b) only**: the API for “Conferido” (field and write), and who may do it.
2. **The item** has `operation.kind` among `purchase`, `sale`, `withdrawal`, `input_purchase`; the names and the links are those of `title.md`'s “Origem”.
3. **Count**: the screen takes it from the length of `data` (the endpoint has no paging).
