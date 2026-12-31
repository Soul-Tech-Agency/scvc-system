# Uma aplicação (com o lançamento no estoque, o "Lançar de novo" e o cancelamento)

**Route:** `/lavoura/aplicacoes/{id}` · **Layout:** App · **Users:** the farm manager (checks that what he applied reached the stock, fixes a refusal), the owner and the office clerk (what was applied and what it cost; cancels a wrong one) · **Permission to open:** owner or `field_application:read`; "Lançar de novo" needs `field_application:create`, canceling needs `field_application:delete` · **Company kind:** farm only

Rules: `backend/crates/farming/docs/applications.md` (The stock, Application, ApplicationItem, Usecases, Routes, Errors), `backend/crates/inventory/docs/tickets-and-purchases.md` (Field applications). Feature: `docs/product/features/fields.md` (F2, F7; AC-10, AC-13, AC-16, AC-17, AC-19). Contract: `GET /field-applications/{id}`, `POST /field-applications/{id}/resend`, `POST /field-applications/{id}/cancel` (`farming_application_get`, `_resend`, `_cancel`); confirmed against the API when the backend is built. Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.9, 6.13, 6.15, 7.1, 7.2, 8, 9.

## Purpose

Show one application completely: where it was made, when, with which products and doses, how much of each left the stock, and what it cost. And tell, in words, where it stands in the stock, because the stock is another module that answers a moment after the application is saved. If the stock refused it, the page says why and offers the two ways out: put the missing product in the stock and **lançar de novo**, or cancel.

An application is never edited. This page tells how a mistake is fixed, so nobody has to guess: **cancel it and register another** (F7). Canceling returns the products to the stock with the cost they left with, and the application stays listed as history, with its items.

## Flow: where an application stands in the stock

```mermaid
stateDiagram-v2
    [*] --> Aguardando: registrar
    Aguardando --> Lancada: o estoque lança
    Aguardando --> Recusada: o estoque recusa
    Recusada --> Aguardando: Lançar de novo
    Recusada --> Cancelada: Cancelar aplicação
    Lancada --> Cancelando: Cancelar aplicação
    Cancelando --> Cancelada: o estoque devolve
    Cancelando --> Lancada: o estoque recusa o cancelamento
    Cancelada --> [*]
```

The names are those of 6.9: Aguardando o estoque (`requested`), Lançada no estoque (`posted`), Recusada pelo estoque (`rejected`), Cancelando no estoque (`reversal_requested`), Cancelada (`canceled`). A canceled application is final.

## Layout

```
+------------------------------------------------------------------------------+
| Aplicações / Aplicação de 10/11/2025                                         |
|                                                                              |
| Aplicação de 10/11/2025 no Talhão A  [Lançada no estoque]  [ Cancelar aplicação ] |
|                                                                              |
| (v) Lançada no estoque                                                       |
|     Os produtos saíram do estoque da fazenda em 10/11/2025 e custaram        |
|     R$ 2.500,00. Esse custo conta no Talhão A em Soja 2025/26.               |
|                                                                              |
| A aplicação                                                                  |
|   Talhão          Talhão A · Paraúna                       (link)            |
|   Safra           Soja 2025/26                                               |
|   Operação        Pulverização                                               |
|   Máquina         Trator azul                                                |
|   Quando          10/11/2025 a 11/11/2025                                    |
|   Área aplicada   242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro      |
|   Bombas          10,00 (cada uma cobre 24,20 ha)                            |
|   Observações     —                                                          |
|   Registrada em   10/11/2025 18:42                                           |
|                                                                              |
| Produtos                                                                     |
| +--------------------------------------------------------------------------+ |
| | Produto     Dose                 Dose por bomba  Quantidade       Custo  | |
| | Disperse    100 ml por alq. paulista   1 L         10 L        R$ 500,00 | |
| | Paxeo       130 g por alq. paulista    1,3 kg      13 kg     R$ 1.300,00 | |
| |--------------------------------------------------------------------------| |
| | Total                                                        R$ 2.500,00 | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Como corrigir                                                                |
|   Uma aplicação não muda depois de registrada. Se algo está errado, cancele  |
|   esta e registre outra: os produtos voltam ao estoque com o custo com que   |
|   saíram.                                                                    |
|                                                                              |
| Ver o histórico desta aplicação                                              |
+------------------------------------------------------------------------------+
```

`max-w-3xl`; the table may use the full width. The title is "Aplicação de {início} no {talhão}". The situation badge comes from 6.9. The status block is always first (6.15). "Cancelar aplicação" is an `outline` button in the header (below 768 px it goes under the title, full width at 44 px); the one `default` button on the page is "Lançar de novo" when the application was refused, and it lives in the status block next to the words that explain it. A page of a Lançada or Cancelada application has no `default` button.

Phone (360 px): the pairs stack; the products are blocks headed by the product's name, then "Dose", "Dose por bomba", "Quantidade", and "Custo" as labelled pairs; the total is the last block.

## Components

`PageHeader` with `Breadcrumb`, `Badge` (6.9), `Alert` (the status block), `LabeledValue` (`dl`), `Area`, `Table` (the products, with a `tfoot` total), `Money`, `Quantity`, `DateTime`, `Button`, `CancelApplicationDialog` (a `ConfirmDialog`, `simple`), `Spinner`, `Skeleton`, `RequirePermission`.

## The status block (`Alert`, title is an `h2` with the hidden prefix "Situação: ")

| Situation | Variant | Title and text | Buttons |
|---|---|---|---|
| Aguardando o estoque (`requested`) | `info` with `Spinner` | "Aguardando o estoque" · "Estamos tirando os produtos do estoque da fazenda. Isso leva alguns instantes." | none |
| Lançada no estoque (`posted`) | `success` | "Lançada no estoque" · "Os produtos saíram do estoque da fazenda em {início} e custaram {total}. Esse custo conta no {talhão} em {safra}." | none |
| Lançada, with a refused cancelation (`posted` with `stock_rejection`) | `warning` | "O estoque não desfez a saída" · "O cancelamento foi recusado ({o código em palavras}). A aplicação continua lançada. Tente cancelar de novo." | "Cancelar aplicação" (`outline`) |
| Recusada pelo estoque (`rejected`) | `destructive` | "Recusada pelo estoque" · the reason in words (below) · "Nada saiu do estoque." | "Lançar de novo" (`default`, owner or `field_application:create`) and "Cancelar aplicação" (`outline`, owner or `field_application:delete`) |
| Cancelando no estoque (`reversal_requested`) | `info` with `Spinner` | "Cancelando no estoque" · "Estamos devolvendo os produtos ao estoque da fazenda." | none |
| Cancelada (`canceled`) | `info` with `Ban` | "Cancelada" · with exits: "Os produtos voltaram ao estoque da fazenda com o custo com que saíram. Esta aplicação não conta no custo do talhão." · without exits (it was refused first): "Ela foi cancelada antes de sair do estoque. Nada mudou no estoque e ela não conta no custo do talhão." | none |

**The reason of a refusal**, in words, from `stock_rejection` and `rejected_product_id` (the product's name is read from the items):

| Code | Text |
|---|---|
| `insufficient_stock` | "Saldo insuficiente de {produto} no estoque." and, below, "Registre a entrada do produto no estoque e lance de novo." (without `stock_entry_exit:create`, which `movement:create` includes: "Peça a quem lança no estoque a entrada do produto; depois lance de novo.") with the link "Ver movimentos do produto" (owner or `movement:read`, `/estoque/movimentos?produto={product_id}`) |
| `product_not_found` | "O produto {produto} não está mais no estoque." |
| `product_is_grain` | "Grão não entra em aplicação." |
| `harvest_not_found` | "A safra do plantio foi removida." |
| `period_closed` | "O mês {mm/aaaa} estava fechado. Se ainda estiver, um dono precisa reabrir o mês antes. Depois, lance de novo." (the month of {início}); without `field_application:create` the last sentence is "Depois, quem registra aplicações pode lançar de novo."; in a refused cancelation there is no last sentence |
| `invalid` | "O estoque recusou a quantidade." |
| any other | "O estoque recusou a aplicação. Código: {código}" |

The refused **cancelation** (`posted` with a `stock_rejection`) uses the same table; for a code it does not name it writes "O estoque recusou o cancelamento. Código: {código}".

A refusal never appears as a toast: it is an `Alert` on the page with what to do (6.13).

## Waiting for the stock (6.13)

While the application is Aguardando or Cancelando, the page asks for it again every 3 seconds, up to 40 times (2 minutes), paused while the tab is hidden. When it settles, a visually hidden polite status says it ("Situação da aplicação: Lançada no estoque."), with no second toast. When the time runs out the badge stays and a line says "O estoque ainda não respondeu. Isso pode levar alguns minutos." with an `outline` `sm` button "Atualizar". The wait never blocks the page: the person can read it or leave.

## Content

**A aplicação:**

| Label | Content | API field |
|---|---|---|
| Talhão | "{talhão} · {propriedade}" as a link to `/lavoura/plantios/{planting_id}` (with `field:read`; plain text otherwise) | `field_name`, `property_name`, `planting_id` |
| Safra | the safra's name (a link to `/estoque/safras/{id}/custos` is not offered: the page of the plantio is the way to the costs) | `harvest_name` |
| Operação | Plantio, Adubação, Pulverização, Abastecimento, or Outra; "—" when none | `operation` |
| Máquina | the machine's name; "—" when none | `machine_name` |
| Quando | "10/11/2025 a 11/11/2025", or the single date | `started_on`, `ended_on` |
| Área aplicada | `Area` (`full`) | `applied_area_m2` |
| Bombas | "10,00 (cada uma cobre 24,20 ha)"; the row exists only when the application has an area per bomba | `pumps`, `area_per_pump_m2` |
| Observações | the text, "—" when none | `notes` |
| Registrada em | `DateTime` | `created_at` |

**Produtos** (the items, in the order registered):

| Column | Content | Alignment | API field |
|---|---|---|---|
| Produto | the name; a link to `/estoque/movimentos/{movement_id}` named "Ver o movimento" appears under it once the item is Lançado, for a member with `movement:read` (the exit is undone only by canceling the application, which the movement's page says) | left | `product_name`, `movement_id` |
| Dose | the dose as typed with its area: "100 ml por alq. paulista", "2,5 L por hectare" | left | `dose_per_area`, `dose_area_unit`, `product_unit` |
| Dose por bomba | the dose per bomba in the same unit; the column exists only when the application has an area per bomba | right, `tabular-nums` | `dose_per_pump` |
| Quantidade | `Quantity` in the product's unit: what left (or will leave) the stock | right, `tabular-nums` | `quantity`, `product_unit` |
| Custo | `Money` once Lançada (or Cancelada after having left); "—" with the hidden text "ainda sem custo" before; R$ 0,00 shows "Sem custo no estoque" with `AlertCircle` in `text-warning` (AC-19) | right, `tabular-nums` | `cost` |
| Total (last row) | `Money`: the sum of the items' costs, only when every item has its cost | right | derived from `cost` |

**Como corrigir:** plain text by situation. Lançada: "Uma aplicação não muda depois de registrada. Se algo está errado, cancele esta e registre outra: os produtos voltam ao estoque com o custo com que saíram." Aguardando or Cancelando: "Espere o estoque responder. Depois, se algo estiver errado, você poderá cancelar." Recusada: "Para trocar os produtos ou as quantidades, cancele esta aplicação e registre outra. Se só faltou saldo, lance de novo depois que a entrada estiver no estoque." Cancelada: "Esta aplicação está cancelada e não pode ser desfeita. Para repetir, registre outra."

Who can't do both steps (`field_application:delete`, and `field_application:create` with `harvest:read`, `field:read` and `product:read`) reads whom to ask instead. Lançada: "[...] Se algo está errado, peça a quem pode cancelar esta e registrar outra: [...]" Aguardando or Cancelando, without the permission to cancel: "[...] Depois, se algo estiver errado, peça a quem pode cancelar." Recusada: "Para trocar os produtos ou as quantidades, peça a quem pode cancelar esta aplicação e registrar outra. Se só faltou saldo, ela pode ser lançada de novo depois que a entrada estiver no estoque." Cancelada, without the permissions to register: "[...] Para repetir, peça a quem pode registrar outra."

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the application | `GET /field-applications/{id}` (`farming_application_get`) → the application with its items (`product_name`, `product_unit`, `dose_per_pump`, `movement_id`, `cost`), `field_name`, `property_name`, `harvest_name`, `stock_status`, `stock_rejection`, `rejected_product_id`, `pumps`; a 404 `not_found` is the not-found state |
| Lançar de novo | the button shows `Spinner` and "Lançando…"; on 200 the page shows Aguardando and waits (6.13); toast "Aplicação enviada de novo ao estoque." | `POST /field-applications/{id}/resend` (`farming_application_resend`); no body |
| Cancelar aplicação | the confirmation below | `POST /field-applications/{id}/cancel` (`farming_application_cancel`); no body |

**Cancelar confirmation (`simple`; the dismiss button is "Voltar", because the action is also called "Cancelar", 6.5):** title "Cancelar a aplicação de {início} no {talhão}?"; text (Lançada) "Os produtos voltam ao estoque da fazenda com o custo com que saíram, e a aplicação deixa de contar no custo do talhão. Ela continua na lista, como cancelada. Esta ação não pode ser desfeita."; text (Recusada) "Nada saiu do estoque. A aplicação fica cancelada e continua na lista. Esta ação não pode ser desfeita."; buttons "Voltar" and "Cancelar aplicação" (`destructive`). While it runs: "Cancelando…". Success: the dialog closes, toast "Cancelamento pedido ao estoque." for a Lançada one (the page then shows Cancelando and waits) or "Aplicação cancelada." for a Recusada one (it is final at once). The errors the dialog names: 422 `application_awaiting_stock` ("Aguarde o estoque responder antes de cancelar a aplicação.") and 422 `application_canceled` ("Esta aplicação já foi cancelada.") show as an `Alert` inside it, which stays open; the page reads the application again. Any other error is a toast over the dialog.

**Errors of "Lançar de novo"** (the page, not a dialog): 422 `insufficient_stock` (the balance is still not enough) shows in the status block's `Alert` as the reason of the refusal, with the API's message; 422 `application_not_resendable` is a toast and the page reads the application again; a 409 `conflict` is a toast.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title at once; a skeleton shaped like the status block, the pairs, and 2 table rows |
| Loading, again (polling) | content kept; no `opacity` change, the badge and the block update in place |
| Not found | the not-found state (6.7), "Voltar para aplicações" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| Waiting too long | the line and the "Atualizar" button above |
| No permission | `ForbiddenState`; without `field_application:delete` the cancel button is not drawn; without `field_application:create` "Lançar de novo" is not drawn and the block still explains the refusal; when the balance was short, it adds "Depois da entrada do produto no estoque, quem registra aplicações pode lançar de novo.", and when the month was closed it ends in "Depois, quem registra aplicações pode lançar de novo." |
| Not available (grain merchant) | `NotAvailableState` |
| Success | the toasts above |

## Responsive

360 px as above. The status block's buttons are full width at 44 px, "Lançar de novo" first.

## Accessibility

- `h1` is the title; the status block's title is an `h2` read as "Situação: Lançada no estoque"; the sections are `h2` ("A aplicação", "Produtos", "Como corrigir").
- The products table has a hidden `caption` "Produtos da aplicação", `th scope="col"`, and the total in the `tfoot`.
- Every quantity carries its unit and every amount "R$"; "Sem custo no estoque" is text with an icon.
- The cancel dialog's focus starts on "Voltar" (Radix's default for an `AlertDialog`) and returns to the button that opened it; the polite status of the wait is not repeated by a toast.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-10** (Requested, then Posted: 10 L left the stock at R$ 500,00), **AC-13** (refused after saving: the page shows "Saldo insuficiente de Disperse no estoque." and "Lançar de novo" works once the stock has the product), **AC-16** (cancel: ReversalRequested, then Canceled; canceling one still waiting is refused with `application_awaiting_stock`; canceling again with `application_canceled`; a refused one is canceled at once), **AC-17** (the exit of an application is undone only by canceling the application: the page says so, and the movement's page points back here), **AC-19** ("Sem custo no estoque"), **AC-29** (`field_application:read`, `:create`, `:delete`).

## Open points

- The reason of a refused **cancelation** is a code the docs do not list (`FieldApplicationReversalRejected` carries a code in `stock_rejection`); the screen shows the generic text with the code until the module names them.
- `inventory`'s movement page (`screens/inventory/movement.md`) must show an application's exit with the origin "Aplicação no talhão" (a link to this page) and, instead of "Estornar", the sentence "Esta saída é desfeita cancelando a aplicação." because `POST /movements/{id}/reverse` answers 422 `movement_not_reversible` for it. That spec says it (`screens/inventory/movement.md`, "Como corrigir").
- A Cancelada application shows the cost it had; the list shows it muted and the plantio's costs leave it out.
