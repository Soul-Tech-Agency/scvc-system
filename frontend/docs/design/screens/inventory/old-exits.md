# Saídas antigas e a safra

**Route:** `/estoque/safras/saidas-antigas` (API: `GET /movements/old-exits`) · **Layout:** App · **Users:** the owner, in person; anyone else sees `ForbiddenState` and nothing is asked · **Company kind:** grain merchant only; a farm sees `NotAvailableState`

Feature: `docs/product/features/old-exits-harvest.md` (AC-1, AC-2, AC-4, AC-5). Rules: `backend/crates/inventory/docs/tickets-and-purchases.md` (Old exits that would leave the oldest harvest).

## Purpose

New exits take the grain sem safra first, then the oldest harvest; the ones posted before that rule took the newest. This page shows which of them would leave another harvest, what that does to each balance, and which stay as they are and why, so that the owner decides with the numbers in front of them. It only reads: there is nothing to press but the links and the pagers.

## How one gets here

"Saídas antigas e a safra", an `outline` button in the header of Safras (`harvests.md`), only for the owner of a grain merchant. It isn't in the menu.

## Layout

```
| Safras / Saídas antigas e a safra                                         |
| Saídas antigas e a safra                                                  |
| (i) Esta lista só mostra. Nenhuma saída foi mudada. Ainda não dá para     |
|     mudar por aqui.                                                       |
|                                                                           |
| 2 saídas mudariam de safra                                                |
|  Dia · Ticket               Dono · Produto     Hoje        Passaria a ser |
|  02/10/2026 · Ticket 48101  João · Milho       Milho 2026  300,00 sc de   |
|                                       Milho 2025 e 200,00 sc de Milho 2026|
|  05/11/2026 · Ticket 48115  Estoque da companhia · Milho                  |
|                                    Milho 2026  600,00 sc de Milho 2025    |
|                                                                           |
| O que muda em cada safra                                                  |
| Com todas mudadas. O total de cada dono não muda. Depois de mudar,        |
| confira a lista de novo.                                                  |
|  Safra       Dono · Produto                                        Saldo  |
|  Milho 2025  Estoque da companhia · Milho      1.000,00 sc → 400,00 sc    |
|                                                                           |
| Ficam como estão (2)                                                      |
|  Dia · Ticket               Dono · Produto     Hoje        Motivo         |
|  10/11/2026 · Ticket 48120  Estoque da companhia · Milho                  |
|              Milho 2026  Só cabem 400,00 sc das 500,00 sc desta carga.    |
```

`PageHeader` with the breadcrumb, an `Alert` `info`, and one `section` with an `h2` per list, each a `DataTable` with its hidden caption ("Saídas que mudariam de safra", "O que muda em cada safra", "Ficam como estão"). The order is the API's: the exits from the oldest to the newest; the balances by product, the company first, then each owner, from the oldest harvest. No filters.

"Depois de mudar, confira a lista de novo." is there because what a change gives back to the harvest it left isn't counted: a new count may bring other exits.

## What each cell says

| Part | API field | Text |
|---|---|---|
| Dia · Ticket | `day`, `ticket_code` | the date and "Ticket {code}", a link to `/balanca/tickets/{ticket_id}` |
| Dono · Produto | `owner_id`, `owner_name`, `product_name` | "Estoque da companhia" when `owner_id` is `null` |
| Hoje | `harvest_name` | the harvest it left |
| Passaria a ser | `would_leave` | "300,00 sc de Milho 2025 e 200,00 sc de Milho 2026"; the grain sem safra is "50,00 sc sem safra" |
| Safra | `balances[].harvest_name` | "Sem safra" when `harvest_id` is `null` |
| Saldo | `before`, `after` | "1.000,00 sc → 400,00 sc"; the arrow is hidden from a screen reader, which hears "de 1.000,00 sc para 400,00 sc" |

A harvest removed since is "Safra removida"; a partner removed, "Parceiro removido". Quantities are in sacks, with two places.

### Why an exit stays

| `reason` | Text |
|---|---|
| `partial` | "Só cabem 400,00 sc das 500,00 sc desta carga." |
| `contract` | "A venda está no contrato 901/2026, da safra Milho 2026." ("A venda está num contrato da safra Milho 2026." without a number) |
| `closed_harvest` | "A safra Milho 2025 está fechada." |
| `closed_month` | "O mês 11/2026 está fechado." |
| `stock_working` | "O estoque ainda está registrando. Tente daqui a pouco." |
| `harvest_fixed` | "A safra está fixada no ticket." (a correction at the scale fixed it, not a person) |

The API sends the contracts of the sale with any reason: their sentence follows the reason's, so that nobody reopens a month to find the contract next.

Nothing here tells the owner to reopen a harvest or a month: there is no button yet, and it would be open for nothing. The two sentences come back with the buttons (slice 6, in the spec's table).

## Paging

The answer comes whole, with at most the 500 oldest of each list. Each list shows 20 lines and has its own pager, kept in the address (`pagina`, `pagina_saldos`, `pagina_ficam`). The headings and the balances count every exit; when a list has less than its count, a line under it says "Mostrando as 500 mais antigas."

## States

| State | What the user sees |
|---|---|
| Loading | the title and the notice at once, "Contando as saídas…" and skeleton rows; it is counted again at every visit, and the last count is never shown meanwhile |
| Nothing to change | "Nenhuma saída antiga mudaria de safra." in the place of the first two lists; "Ficam como estão" is still there when it has lines |
| Error | the API's message and "Tentar de novo"; never shown as empty |
| 403 | `ForbiddenState` |

## Phone, accessibility, dark theme

- Below 768 px each line is a card with the same words: the day and the ticket, the owner and the product, then "Hoje: …" and "Passaria a ser: …", the balance, or the reason. No horizontal scroll at 320 px; a number never breaks from its unit.
- The tab stops are the breadcrumb, the ticket links, and the pagers. Semantic tokens only.
- When the count arrives, a polite status says what it found: "2 saídas mudariam de safra", or "Nenhuma saída antiga mudaria de safra."

## Not here yet

- "Vendido" and "Resultado bruto", before and after, in "O que muda em cada safra", and what a closing in force keeps and would show (AC-2, AC-3): they come with the feature's slice 2, in `finance`.
- The order to change the exits, and "Voltar como estava" (AC-6 to AC-12): slices 5 and 6. Until then the notice at the top ends with "Ainda não dá para mudar por aqui."

## Acceptance checks

1. The spec's example shows 48101 split in two harvests, 48115 whole in Milho 2025, the four balances, and 48120 and 48130 under "Ficam como estão (2)", each with its reason.
2. A member with every permission sees no button in Safras and `ForbiddenState` at the address, and no call is made; a farm sees `NotAvailableState`.
3. With nothing to change, the page says so and still lists what stays.
4. Opening the page again reads the API again.
