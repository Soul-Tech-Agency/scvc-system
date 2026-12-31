# Saídas na cerealista

**Route:** `/estoque/saidas-na-cerealista` (API: `GET /movements/at-grain-merchants`) · **Layout:** App · **Users:** the owner, or a member with `movement:read` · **Company kind:** farm only; another kind sees `NotAvailableState`

Feature: `docs/product/features/farm-grain-notice.md` (AC-1 to AC-12). Rules: `backend/crates/party/docs/company-links.md`, `backend/crates/inventory/docs/movements.md`.

## Purpose

The farm sees when its grain, kept at a linked cerealista, leaves from there: the day, the product, the weight and the ticket. It is only for checking: nothing is posted in the farm, and there is nothing to do here but change the period. What the cerealista bought left the farm's balance in the purchase, so its exits aren't here, and the page says so.

## How one gets here

- Menu: Estoque, "Saídas na cerealista", after "Movimentos". Every farm has it: the menu can't know whether there is a link, and the card of the bell ends after 7 days.
- Bell: the card "Saídas de grão na cerealista" (`system/app-shell.md`, row 7a).

## Layout

```
| Saídas na cerealista                                               |
| Só para conferência: nada foi lançado na fazenda. O que a          |
| cerealista comprou não aparece aqui.                               |
| [ Últimos 30 dias v ]                                              |
|                                                                    |
| Cerealista Exemplo                                                 |
|  Dia         Produto  Ticket                                  Peso |
|  10/01/2027  Soja     Ticket 4521            30.000 kg (500,00 sc) |
|  09/01/2027  Soja     Retirada sem ticket     6.000 kg (100,00 sc) |
|  08/01/2027  Milho    Ticket 4490 [Desfeita] 12.000 kg (200,00 sc) |
|  Total do período: Soja 36.000 kg (600,00 sc)                      |
|                                                                    |
| Armazém Modelo                                                     |
|  Para ver as saídas em Armazém Modelo, peça acesso ao dono.        |
```

One `section` with an `h2` per cerealista, in the API's order; the lines in `DataTable`, with the hidden caption "Saídas em {cerealista}".

## Lines

Newest first, as the API sends them, one per ticket. No link in a line: the ticket belongs to the other company.

| Column | API field | Text |
|---|---|---|
| Dia | `day` | the date |
| Produto | `product_name` | |
| Ticket | `by_ticket`, `ticket_code` | "Ticket {code}"; "Por ticket" when there is one and the person can't see its code; "Retirada sem ticket" when it was typed by hand |
| Peso | `quantity` (grams) | kilos and, in the same line, the sacks |

An exit undone there (`undone`) keeps its line, with the badge "Desfeita" (`Undo2`, `secondary`) and the weight in `muted-foreground`, and leaves the total. "Total do período" is the API's `totals`: one weight per product, never soy with corn, of the whole period even past the 100 lines. It is left out when every exit was undone.

## Period

`PeriodFilter` (past), "Últimos 30 dias" by default; the address keeps `periodo`, `de` and `ate`. It is a consultation the bell leads to, so it isn't remembered for the next visit. A load typed today with an old day counts in the bell and needs a longer period here.

## States

| State | What the user sees |
|---|---|
| Loading | the title and the period at once; skeleton rows |
| Changing the period | the last lines at `opacity-60`, `aria-busy` |
| No cerealista linked (`data` empty) | "Nenhuma cerealista vinculada.", "Quando uma cerealista vincular o cadastro da fazenda, as saídas do grão que está guardado lá aparecem aqui."; to the owner also "Quem cria o vínculo é o dono da cerealista, em "Dados da companhia"."; no period |
| Nothing in the period | "Nenhuma saída neste período. Escolha um período maior para ver as anteriores.", inside the block |
| No access there (`forbidden`) | "Para ver as saídas em {cerealista}, peça acesso ao dono.", with no figure and no hint of whether there are any |
| Record removed there (`partner_removed`) | "O cadastro da fazenda na cerealista foi removido." |
| Its document changed there (`document_mismatch`) | "O cadastro da fazenda nesta cerealista está com outro documento." |
| More than 100 lines (`more`) | "Mostrando as 100 saídas mais recentes; o total é do período inteiro. Escolha um período menor para ver as outras.", and the total |
| Failed | "Não foi possível carregar as saídas na cerealista." and "Tentar de novo"; never shown as empty |
| 403, or without `movement:read` | `ForbiddenState`; without the permission nothing is asked |

A cerealista whose link was undone isn't in the answer.

## Phone, accessibility, dark theme

- Below 768 px each load is a card: "10/01/2027 · Soja", the weight, the ticket. No horizontal scroll at 320 px; a number never breaks from its unit.
- The only tab stops are the period and "Tentar de novo".
- After the period changes, a polite status says "{n} saídas no período." ("1 saída no período.", "Mais de 100 saídas no período.", "Nenhuma saída neste período."), and nothing when no cerealista can be read.
- "Desfeita" is icon and text, never only a color. Semantic tokens only.

## Acceptance checks

1. 30.000 kg and 6.000 kg of soy, 12.000 kg of soy undone and 600 kg of corn show "Milho 600 kg (10,00 sc) · Soja 36.000 kg (600,00 sc)", also with more than 100 lines.
2. Each state above shows its text; a cerealista without access shows no figure, on the page or in the bell.
3. A new load there moves the bell, with the sound and the toast "Saídas de grão na cerealista.", also when another leaves the 7 days in the same reading; with none in the 7 days there is no card. Linking one more cerealista that has only old loads, or an old load corrected there, moves nothing.
4. In a cerealista, or without `movement:read`, no call is made.
