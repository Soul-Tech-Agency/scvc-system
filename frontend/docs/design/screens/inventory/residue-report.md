# Movimento do resíduo

**Route:** `/estoque/residuo-da-limpeza` (API: `GET /residue-report`), a block below the form of [Resíduo da limpeza](residue-settings.md), in its own component · **Layout:** App · **Users:** the owner, or a member with both `movement:read` and `stock_balance:read` (the page itself needs `product:read`) · **Company kind:** grain merchant only

Rules: `backend/crates/inventory/docs/products-and-harvests.md` (Residue settings, `report`). Feature: `docs/product/features/inventory-reality.md` (AC-23b, EST-30).

## Purpose

How much residue of the cleaning (quirera) the company produced, sold and used in a period, and what is left. Only the company's own stock, only quantities; nothing is changed here.

## Layout

```
| Resíduo da limpeza                                             |
| [ the settings form ]                                          |
|                                                                |
| Movimento do resíduo                                           |
| Só o estoque da companhia.  Ver Dívidas de grão                |
| [ Este mês v ]                                                 |
| Quirera de Milho                                               |
| Recebe o resíduo de: Milho                                     |
|   Saldo no início                    120,00 sc      7.200 kg   |
|   Produzido na limpeza               +15,00 sc       +900 kg   |
|   Comprado ou lançado à mão            0,00 sc          0 kg   |
|   Vendido                            −50,00 sc     −3.000 kg   |
|     A carga vendida não gera conta a receber: ...              |
|   Doado                              −10,00 sc       −600 kg   |
|   Saiu pela balança sem comprador    −20,00 sc     −1.200 kg   |
|     O ticket saiu sem cliente vinculado. Pode ser uma venda.   |
|   Usado ou perdido                    −2,00 sc       −120 kg   |
|   Correções                           −1,00 sc        −60 kg   |
|   Outros movimentos                   +2,00 sc       +120 kg   |
|     Por exemplo, a transferência para outra companhia.         |
|   Saldo no fim                        54,00 sc      3.240 kg   |
|     Não desconta o resíduo que um parceiro levou e ainda deve. |
```

`h2` "Movimento do resíduo", one `h3` per product, in the API's order (by name), with "(removido)" after a removed one. "Recebe o resíduo de: {grains}" comes from the settings the page already read; it is left out when no grain goes into the product now. The form comes first and keeps its tab order.

## Lines

All ten always show, so the sum can be checked. Weights in sacks with the kilos (`Quantity unit="sc" also="kg"`), from grams.

| Line | API field | Sign | Note under the label |
|---|---|---|---|
| Saldo no início | `opening` | its own minus | |
| Produzido na limpeza | `produced` | + | |
| Comprado ou lançado à mão | `bought` | + | |
| Vendido | `sold` | − | "A carga vendida não gera conta a receber: lance o valor em Contas a receber." |
| Doado | `donated` | − | |
| Saiu pela balança sem comprador | `without_buyer` | − | "O ticket saiu sem cliente vinculado. Pode ser uma venda." |
| Usado ou perdido | `used` | − | |
| Correções | `corrections` | its own | |
| Outros movimentos | `other` | its own | "Por exemplo, a transferência para outra companhia." |
| Saldo no fim | `closing` | its own minus | "Não desconta o resíduo que um parceiro levou e ainda deve." |

The note of a movement shows only when its line isn't zero; the one of "Saldo no fim" always. "Saiu pela balança sem comprador" has no link to its tickets: the tickets list has no filter for a load whose customer had no link.

## Period

`PeriodFilter` (past), "Este mês" by default, no "Todo o período"; the address keeps `periodo`, `de` and `ate`. It is a consultation, so it isn't remembered for the next visit (`system/patterns-filters.md`). Changing it never touches the form or a choice not saved. Saving the form reads the report again.

## States

| State | What the user sees |
|---|---|
| Loading | the heading and the period at once; skeleton rows |
| Changing the period | the last tables at `opacity-60`, `aria-busy` |
| Nothing in the period and nothing ever posted by the cleaning (`ever_produced` false, every figure zero) | "Nenhum movimento de resíduo neste período. Escolha outro período. O resíduo da limpeza aparece aqui quando for lançado no estoque.", no table; to the owner, when no grain has a product, also "Escolha acima o produto que recebe o resíduo." |
| Never produced, with other figures | "Nenhum resíduo da limpeza foi lançado ainda." above the tables |
| No movement in the period | "Nenhum movimento de resíduo neste período. Escolha outro período."; the tables below only when some balance isn't zero |
| One product without movement, another with | "Sem movimento neste período." above its table |
| 422 (`from`, `to`) | the API's message under the period ("Escolha um período de até um ano."); no table |
| Failed | `Alert` destructive in the block with the API's message and "Tentar de novo"; the form still works |
| 403 | "Você não tem permissão para ver o relatório.", without the period |
| Missing one of the two permissions | no block, nothing asked |
| No grain product | the page's empty state; no block |

## Phone, accessibility, dark theme

- Below 640 px the kilos go under the sacks and the label wraps: no horizontal scroll at 320 px.
- Each table has the hidden caption "Movimento de {product} de {from} a {to}" and row headers. The sign is in the text, never only in a color.
- After the period changes, "Relatório de {from} a {to} atualizado" is announced politely, only when the new figures are on the screen.
- Semantic tokens only.

## Acceptance checks

1. Opening 7.200 kg, 900 produced, 3.000 sold, 600 donated, 1.200 without a buyer, 120 used, −60 of corrections and +120 of others close at 3.240 kg, each line with its sign.
2. Each state above shows its text; a refused period hides the last tables.
3. A choice not saved stays when the period changes; saving reads the report again.
4. A member with only one of the two permissions sees the page as before, and no call is made.
