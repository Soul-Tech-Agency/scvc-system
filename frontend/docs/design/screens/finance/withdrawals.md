# Retiradas

**Route:** `/comercial/retiradas` · **Layout:** App · **Users:** the office clerk and the grain buyer (set the fee of the retiradas that wait, check what is charged), the owner or manager; read-only for anyone with only `withdrawal:read` · **Permission to open:** owner or `withdrawal:read`; the actions need `withdrawal:update` · **Company kinds:** both; a farm sees it read-only, without the fee ("On a farm" below; company-kinds.md)

Rules: `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Withdrawal, Purchase and Sale usecases, The stock and the money), `backend/crates/finance/docs/board-price-and-settings.md` (Settings), `backend/crates/finance/docs/stock-and-pricing.md` (Applying a movement step 4 and 5, Titles). Contract: `src/infra/http/withdrawal.rs` (`finance_withdrawal_*`) and `settings.rs`. Patterns: `design-system.md` 6.1, 6.2, 6.9 (finance), 6.16 (attention strip), 7.1, 7.2, 7.4, 8.

## Purpose

A retirada is a producer taking his own grain out of the warehouse. He pays only the drying and cleaning fee, per saca, and the fee becomes a conta a receber from him. Like a sale, a retirada is never typed: it is born from an exit from the **producer's** balance in the stock (a scale ticket going out, or an exit registered by hand).

The fee starts as the company's default (`Configurações`) and can be changed on the retirada while its conta has no baixa, for example to leave out the grain the producer bought to withdraw. While the company has no default fee, retiradas wait **Sem taxa**. The list shows every retirada and puts the waiting ones first in the strip.

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------------+
| Retiradas                                                                                            |
| 18 retiradas                                                                                         |
| O produtor que tira do armazém o grão que é dele paga a taxa de secagem e limpeza por saca. A taxa   |
| vira uma conta a receber dele.                                                                       |
|                                                                                                      |
| (!) Retiradas que precisam de você                                                                   |
|     3 retiradas estão sem taxa e ainda não geraram conta a receber.            [ Ver retiradas ]     |
|     A taxa de secagem e limpeza ainda não foi definida.                    [ Definir taxa ]          |
|                                                                                                      |
| [ Período: Últimos 30 dias v ] [ Produtor: Todos v ] [ Produto: Todos v ]                            |
| [ Safra: Todas v ] [ Situação: Todas v ]                                          Limpar filtros     |
| +--------------------------------------------------------------------------------------------------+ |
| | Retirada               Produto · Safra       Quantidade       Taxa              Valor    Situação [..] | |
| |--------------------------------------------------------------------------------------------------| |
| | João da Silva          Milho · Milho 2025    300,00 sc        R$ 3,00 / sc      R$ 900,00 [Taxa definida] | |
| | 14/10/2026             (18.000 kg)                                                                    | |
| | Ana                    Soja · Soja 2025/26   100,00 sc        —                 —        [Sem taxa]      | |
| | 13/10/2026             (6.000 kg)                                                                     | |
| +--------------------------------------------------------------------------------------------------+ |
| 1–18 de 18                                                                                           |
+------------------------------------------------------------------------------------------------------+
```

The second line of the strip, "A taxa de secagem e limpeza ainda não foi definida.", shows whenever the company has no default fee (read from the settings, which any member can read), even with no retirada waiting, because every new retirada will wait. Its button "Definir taxa" goes to `/financeiro/configuracoes` for an owner. For anyone else the line is one text with both sentences and no button: "A taxa de secagem e limpeza ainda não foi definida. Peça a um dono da companhia para definir a taxa em Configurações."

Phone (360 px): the period and the situation inline; the other three filters inside a "Filtros" sheet. Each retirada is a list item: the producer as the link with only the menu beside it, the badges on a line of their own under the name (beside it, two of them squeezed the name to one letter per line), "Milho · Milho 2025" and the quantity below, the fee and the value last (no line while there is no fee).

**Sócios sem taxa (#123):** the badges **Sócio · sem taxa** and **Sócio · taxa manual** beside the situation, the filter "Sócio" (Sócios sem taxa, Sócios com taxa) and the read-only worklist "Sócios com taxa" with its column "Conta a receber" are in `shareholder-withdrawal-exemption.md`, section 3.

**Contrato de sócio (#75):** the third line "Contrato de sócio {número}" in "Retirada" and the row menu items "Ligar a contrato de sócio", "Trocar o contrato de sócio" and "Desligar do contrato de sócio" are in `partner-contract-link.md`.

**On a farm** (user, 2026-12-29): grain of another owner that left the farm's stock, and nothing about the fee. What changes:

- the description is "Quando o grão de outro dono sai do estoque da fazenda, a saída aparece aqui.", and the empty list says the same plus "Escolha um período maior para ver mais.";
- no attention strip, no columns "Taxa" and "Valor", no sócio badges, no filter "Sócio"; `GET /finance/settings` and the count of the waiting ones are not asked;
- the situation is **Registrada** (`success`, `CircleCheck`), **Cancelada** (`outline`, `Ban`) or **Desfeita**; the filter "Situação" has Todas and Canceladas;
- a farm buys no grain: "{x} sc a comprar" is "{x} sc além do saldo", and the badge **Grão a comprar** is **Além do saldo**;
- the row menu has only the links ("Ver retirada", "Ver conta a receber" when there is one, "Ver movimento", "Ver histórico").

## Components

`PageHeader` (no primary button: a retirada is never created here; with `sale:read`, the link "Ver retiradas da companhia" ("Ver retiradas da fazenda" on a farm) to `company-withdrawals.md`), `FilterBar` (`PeriodFilter` with "Todo o período", `PartnerCombobox`, `ProductCombobox` for grain, `HarvestSelect`, `Select`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `Alert` (the strip, 6.16), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Quantity`, `Money`, `DateTime`, `DropdownMenu`, `Dialog` (the fee, `withdrawal.md`), `ConfirmDialog` (`simple`: não cobrar), `Empty`, `Skeleton`, `Button`, `RequirePermission`.

## The attention strip

Between the header and the filters (6.16), title "Retiradas que precisam de você":

| Line | Shown when | Text | Button |
|---|---|---|---|
| Without fee | the count is above 0 and the list is not already filtered to Sem taxa | "{n} retiradas estão sem taxa e ainda não geraram conta a receber." ("1 retirada está sem taxa e ainda não gerou conta a receber.") | "Ver retiradas" (sets `situacao=pending` and `periodo=todos`) |
| No default fee | the settings have no `drying_cleaning_fee_per_sack` | "A taxa de secagem e limpeza ainda não foi definida." | "Definir taxa" (owner) or the sentence for others, as above |

The count is `GET /withdrawals?status=pending&per_page=1` (reads `meta.total`); the second line reads `GET /finance/settings`.

## Filters

The default view is the last 30 days, newest `withdrawn_on` first (the API's order: `withdrawn_on`, `created_at DESC`, then `id DESC`), 20 per page.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Últimos 30 dias" | the presets of 6.2 plus "Todo o período"; default Últimos 30 dias; on `withdrawn_on` | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included), not times |
| Produtor | "Produtor: Todos" | `PartnerCombobox`, first option "Todos os produtores" | `produtor` (the id) | `producer_id` |
| Produto | "Produto: Todos" | `ProductCombobox` limited to grain, first option "Todos os produtos" | `produto` (the id) | `product_id` |
| Safra | "Safra: Todas" | `HarvestSelect` with "Todas as safras" first. No "Sem safra" option: the list takes `harvest_id` only (Q76) | `safra` (an id) | `harvest_id` |
| Situação | "Situação: Todas" | Todas; Sem taxa (`pending`; choosing it changes the period to "Todo o período", unless another one is chosen with it: what waits is usually old); Taxa definida (`priced`); Não cobradas (`canceled`); Desfeitas (`reverted`) | `situacao` | `status` |
| (chip) Um ticket | "Só deste ticket: {código}" with an `X`, when opened from a ticket | none | `ticket` (the id) | `ticket_id` |
| (chip) Um movimento | "Só deste movimento" with an `X`, when opened from a stock movement | none | `movimento` (the id) | `movement_id` |

A change in any filter goes back to page 1. "Limpar filtros" clears them and the chips and puts the period back to Últimos 30 dias. Each chip is one button, named "{texto} (remover filtro)" ("Só deste movimento (remover filtro)", Q90).

**A filter whose id the screen does not find** (an old link, a record removed): the list is still filtered by that id, and the closed control says so instead of "Todos": "Produtor: Parceiro não encontrado" or "Produto: Produto não encontrado" (shown only after the registry answers that the record does not exist, and only to a member who may read partners or products). The list then shows "Nada encontrado" with its "Limpar filtros", and "Limpar filtros" removes the id. An unknown `safra` is dropped from the URL without a message (Q106).

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Retirada | the producer's name as a link to `/comercial/retiradas/{id}` ("Produtor removido" when `producer_name` is `null`); below it `withdrawn_on` | left | `producer_name`, `withdrawn_on` |
| Produto · Safra | the product's name ("Produto removido" when `product_name` is `null`), then the harvest's name, "Sem safra" (`harvest_id` is `null`), or "Safra removida" (`harvest_id` is set and `harvest_name` is `null`) | left | `product_name`, `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in sacas with the kilos under it; then "{x} sc a comprar" while Sem taxa or Taxa definida, when part or all of it passed the producer's balance (EST-18) | right, `tabular-nums` | `quantity`, `uncovered_quantity` |
| Taxa | `Money` with `per="sc"`; "—" while Sem taxa (`charge` is `null`) | right, `tabular-nums` | `charge.fee_per_sack` |
| Valor | `Money`; "—" while Sem taxa; "R$ 0,00" for a fee of zero | right, `tabular-nums` | `charge.value` |
| Situação | the badge of 6.9 (Sem taxa, Taxa definida, Não cobrada, Desfeita); beside it **Isenta pelo contrato** (`outline` neutral, `FileSignature`) when all the sacas were waived, or **Isenção parcial** (same look) and "{isenta} sc isentas" under the quantity when part was (#84 W1, `service-contract-waiver.md` section 4), or **Grão a comprar** (`outline`, `Info`) when none of the grain was his | left | `status`, `waived_quantity`, `charged_quantity` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

The menu button is named "Ações da retirada de {produtor}".

| Item | Visible when | What it does |
|---|---|---|
| Ver retirada | always | goes to `/comercial/retiradas/{id}` |
| Definir taxa | owner or `withdrawal:update`; Sem taxa or Taxa definida, with something to charge (`charged_quantity` above 0) or a conta (`title_id`). Disabled with the second line "A cobrança já tem baixa." when the conta has a baixa (`title_has_settlements`) | opens the dialog of `withdrawal.md` |
| Ver conta a receber | owner or `title:read`, and the retirada has one (`title_id` is not `null`; a fee of zero makes none) | goes to `/financeiro/contas-a-receber/{title_id}` |
| Ver ticket | owner or `ticket:read`, and the retirada came from a ticket | goes to `/balanca/tickets/{id}` |
| Ver movimento | owner or `movement:read` | goes to `/estoque/movimentos/{movement_id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=withdrawal&registro={id}` |
| Não cobrar | owner or `withdrawal:update`; as "Definir taxa"; separated by a `Separator`, `text-destructive`. Disabled with "A cobrança já tem baixa." when it has a baixa | the confirmation of `withdrawal.md` |

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; filter; page | changes the URL, then the query | `GET /withdrawals?page=&per_page=&producer_id=&product_id=&harvest_id=&status=&from=&to=&ticket_id=&movement_id=` (`finance_withdrawal_list`) |
| The attention strip | one count, and the settings | `GET /withdrawals?status=pending&per_page=1`, `GET /finance/settings` |
| Definir taxa, Não cobrar | as in `withdrawal.md` | `PATCH /withdrawals/{id}`, `POST /withdrawals/{id}/cancel` |
| Limpar filtros | as above | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone). The strip's place stays empty until its count arrives |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty (the default filters) | `Empty` with icon `PackageOpen`, title "Nenhuma retirada neste período", text "Quando um produtor tira do armazém o grão que é dele, a saída aparece aqui com a taxa de secagem e limpeza a cobrar. Escolha um período maior para ver mais.", button "Mudar o período" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma retirada corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Empty, "Sem taxa" | the same as the filtered one, with the text "Nenhuma retirada está sem taxa no período e nos filtros escolhidos." |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| Error in the strip | the strip is not drawn; the list works |
| No permission | `ForbiddenState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os parceiros." (or "os produtos", "as safras"); the other filters keep working |
| Success of a row action | the toast of that action and the refreshed list |

## Responsive

360 px as above. From 768 px the table shows its columns; between 768 and 1023 px "Quantidade" and "Valor" share one cell and "Taxa" stays. The pager is the phone version on phones.

## Accessibility

- Table `caption` "Lista de retiradas"; the first column is the link; the situation is a word in a badge with an icon.
- Quantities carry their unit in the same text. The result count is announced politely after a filter changes; the strip is `role="status"`.

## Acceptance criteria covered

None (no feature spec). Derived from `Withdrawal`: it is created by the stock from an exit on a producer's balance, with the default fee (Settings); without a fee it waits as Pending; the fee changes only while the conta has no baixa (`title_has_settlements`); a retirada that should not be charged is canceled and its conta removed; a retirada valued at 0 makes no conta; it is undone by reversing its movement (a ticket's through the ticket).

## Open points

- Answered by the API as built: names, the charge, and the conta with each retirada (Q34), and the `ticket_id` and `movement_id` filters (Q36). The list gives **no total** (Q35). A conta kept by an undone retirada (Q38) is open in `design-system.md`, 14.2. The "Sem safra" filter is not offered (Q76).
