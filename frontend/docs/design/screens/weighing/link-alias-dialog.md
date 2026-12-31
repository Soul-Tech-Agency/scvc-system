# Vincular código da balança

**Route:** none of its own: a `Dialog` opened from the participants list (`participant-aliases.md`), the products list (`product-aliases.md`), and the ticket page (`ticket.md`: the block "Aguardando vínculo", the refusals that ask for a link, and the table "Produto e participantes") · **Layout:** App · **Users:** the office clerk (all day, in the season), the owner, the manager who sets up a new scale · **Permission:** owner or `participant_alias:update` (participants) or `product_alias:update` (products); the picker needs `partner:read` or `product:read` · **Company kind:** grain merchant only

Rules: `backend/crates/weighing/docs/linking.md` (ParticipantAlias, ProductAlias, Usecases: ParticipantAlias update and ProductAlias update, Linking scale codes to the system, Routes, Errors), `backend/crates/weighing/docs/stock.md` (Stock), `backend/crates/party/docs/integration.md` (partners as seen by `weighing`), `backend/crates/inventory/docs/products-and-harvests.md` (Product units), and the weighing module's `utoipa` annotations (`backend/crates/weighing/src/infra/http/participant_alias.rs`, `product_alias.rs`). Patterns: `design-system.md` 6.4, 6.5, 6.12, 7.10, 9.

## Purpose

Each scale has its own registry: it calls a producer "Magno", code 15, and a product "MILHO EM GRAO", code 3, and sends those names and codes with every ticket. The system does not know who "Magno, 15" is until someone says it. This dialog says it: **this code of this scale is that partner** (or that product, or the company's own stock).

It is the step that gets tickets into the stock, so it has to be quick and honest about what it changes:

- It changes the code, not the tickets: the names written on the tickets stay as the scale sent them.
- It takes effect at once for every search and filter, for the past and the future.
- Tickets that were waiting for this link go to the stock by themselves, within about a minute. Tickets already in the stock stay as they are.

The dialog does one thing: choose the partner or the product. Undoing a link is a separate confirmation (below).

## Layout

Participant, an unlinked producer code:

```
+--------------------------------------------------------------+
| Vincular “{nome}”                                       [x]  |
| Escolha quem, no cadastro do sistema, corresponde a este     |
| código da balança.                                           |
|                                                              |
|   Na balança   Magno                                         |
|   Código       15                                            |
|   Papel        Produtor                                      |
|   Balança      Balança da matriz                             |
|                                                              |
| Parceiro                                                     |
| [ Escolha o parceiro                                     v ] |
| Escolha “Estoque da companhia” se este produtor é a própria  |
| companhia, como nas vendas de grão da casa.                  |
|                                                              |
| (i) O vínculo vale para todos os tickets deste código, os de |
|     agora e os próximos. Os que esperavam este vínculo       |
|     entram no estoque em cerca de 1 minuto. Os que já estão  |
|     no estoque não mudam: para corrigir um, desfaça o        |
|     lançamento dele e relance.                               |
|                                                              |
|                         [ Cancelar ] [ Vincular ]            |
+--------------------------------------------------------------+
```

Changing a link that already exists: the title is "Trocar o vínculo de “{nome}”", the `LabeledValue` "Vinculado a" with the current partner is added under "Balança", the field is "Novo parceiro", the primary button is "Trocar vínculo", and an `Alert` (warning) is added above the info: "Este código está vinculado a {nome}. Os tickets que já estão no estoque continuam com {nome} como dono." For a code linked to the company's own stock the warning reads "Este código está vinculado ao estoque da companhia. Os tickets que já estão no estoque continuam com o estoque da companhia como dono." and for a code the scale sent without a name the title is "Trocar o vínculo do código 15".

Product: the title is "Vincular o produto “MILHO EM GRAO”", the pairs are "Na balança", "Código", and "Balança" (no "Papel"), the field is "Produto" (`ProductCombobox`) and the helper is "A balança pesa em quilos: só dá para escolher produtos medidos em quilos." After a product is chosen, its line "Categoria · Tipo · kg" is the option text kept in the trigger. In a change, the field is "Novo produto" and the warning reads "…continuam com o produto {nome}." Both versions use `sm:max-w-lg`.

For a participant that is not a producer (a customer, a carrier, a driver, a grain merchant) the dialog is the same without the "Estoque da companhia" option and its helper, and the info line is only "O vínculo vale para todos os tickets deste código, os de agora e os próximos."

Phone (360 px): full width at the bottom, with rounded top corners; the pairs stack; the picker opens as a bottom sheet with the search at the top (6.12); the footer stacks with the confirm on top (6.4).

## Components

`Dialog` (`LinkAliasDialog`, in `features/weighing/components`), `LabeledValue`, `Field`, `FieldLabel`, `FieldDescription`, `FieldError`, `PartnerCombobox` (6.12, with the special first option "Estoque da companhia" for a producer code only), `ProductCombobox` (6.12), `Alert`, `Button`, `Spinner`, and for the undo `ConfirmDialog` (`simple`).

The dialog takes the kind (`participant` or `product`), the code (its id, `name`, `external_id`, role, `scale_name`, and current link: `partner_id`, `partner_name`, `own_stock`, or `product_id`, `product_name`), and where it was opened from, so that the lists and the ticket refresh. The ticket page passes the `alias_id` of its row. A code the scale sent without a name (`name` is `null`) has the title "Vincular o código 15" and the row "Na balança" reads "Código 15" alone (7.10); a current link whose name came `null` with the id set (the partner or product was removed) is written "um parceiro removido" or "um produto removido" in the change warning.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Parceiro (Novo parceiro when changing) | `PartnerCombobox`; for a `producer` code the first option is "Estoque da companhia" (the company itself, `own_stock`); every partner is offered whatever its types (the rules do not limit it, Q31) | none | yes | empty; autofocus on the trigger | "Escolha o parceiro." | `partner_id`, or `own_stock: true` for "Estoque da companhia" |
| Produto | `ProductCombobox`; the options that are not measured in kilograms are disabled, each with the line "Medido em {litros\|unidades}: a balança pesa em quilos." | none | yes | empty; autofocus on the trigger | "Escolha o produto." | `product_id` |

Nothing else changes on a code: its name, its code, and its scale are what the scale sent (`weighing`: "nothing else changes").

The "Cadastrar parceiro" and "Cadastrar produto" links of the empty search open in a new tab here (`target="_blank"`, with the hidden text "abre em outra aba"), unlike everywhere else (6.12), because the dialog would lose its state otherwise; when the window gets the focus back, the search runs again, so the new partner is found.

## Actions

| Action | What it does | Call |
|---|---|---|
| Vincular / Trocar vínculo (submit; Enter) | links the code. On 200 the dialog closes, a toast says "Código vinculado." ("Vínculo trocado." when it was a change), and the lists and the ticket that opened the dialog are fetched again | participant: `PATCH /participant-aliases/{id}` (`weighing_participant_alias_update`) with `{ partner_id }` for a partner, or `{ own_stock: true }` for "Estoque da companhia"; product: `PATCH /product-aliases/{id}` (`weighing_product_alias_update`) with `{ product_id }`. The dialog sends one side only: choosing a partner replaces the own stock and the other way round, and the API refuses both together (422 `invalid` on `own_stock`, "Escolha um parceiro ou o estoque da companhia, não os dois."). → 200 with the code and its new link names. Linking again to what the code already has changes nothing and still answers 200 |
| Cancelar, `X`, Esc | closes with no question | none |

When the dialog was opened from a ticket that is waiting for its links, the ticket page waits for the job (6.13, 5-second window of 90 seconds) and announces the new situation.

**Tickets left behind (BAL-21).** Changing the link of a producer, customer or product code, a member with `ticket:read` sees under the warning: "{n} tickets já lançados ficam com {nome}. Para passar um para o novo vínculo, desfaça o lançamento dele e relance." (one: "1 ticket já lançado fica com {nome}."), the 5 latest ("Ticket {código} · {data} · {peso}") and "Ver todos na lista de tickets", all in a new tab (`GET /tickets?stock_status=posted` with `participant_alias_id` or `product_alias_id`). The tickets still on their way to the stock (`stock_status=requested`) are only counted: "{n} tickets aguardando o estoque ficam com {nome}." (one: "1 ticket aguardando o estoque fica com {nome}."). With none of both, nothing; a failed read says "Não foi possível conferir os tickets já lançados com este código." and does not block saving. No ticket is changed by itself.

### Desfazer vínculo

Not in the dialog: it is the item "Desfazer vínculo" of the row menu of a linked code in the two lists (`participant-aliases.md`, `product-aliases.md`), shown with `participant_alias:update` or `product_alias:update`. It opens a `ConfirmDialog` (`simple`):

- Title: "Desfazer o vínculo de “{nome}”?" ("Desfazer o vínculo do código 15?" for a code the scale sent without a name)
- Text for a producer or a product: "Os próximos tickets com este código esperam um novo vínculo para entrar no estoque. Os tickets que já estão no estoque não mudam." For the other roles: "Os tickets deste código deixam de aparecer quando você filtra por {parceiro}." (the filter takes effect for past and future tickets, `weighing` Linking, rule 5).
- Buttons "Cancelar" and "Desfazer vínculo" (`destructive`); pending "Desfazendo…". Success toast: "Vínculo desfeito."
- Call: the same `PATCH` with the link removed: `{ partner_id: null, own_stock: false }` for a participant (both fields, so it works whichever side the code was linked on), `{ product_id: null }` for a product.

## States and texts

| State | What the user sees |
|---|---|
| Ready | as in the layout |
| Submitting | the button "Vinculando…" (or "Trocando…") with `Spinner`; the picker and both buttons disabled |
| 422 `product_not_in_kilograms` | `FieldError` under "Produto": the API's message, "Só um produto medido em quilos pode ser vinculado, porque a balança pesa em quilos."; the picker is fetched again |
| 422 `own_stock_not_producer` | `Alert` (destructive) inside the dialog with the API's message ("Só um produtor pode ser vinculado ao estoque da companhia."). The dialog offers the own stock to a producer code only, so this means the screen was out of date; the list is fetched again |
| 404 `not_found` (no `field`) | the API answers it for the code or for the chosen partner or product. The dialog reads it as the chosen record, the only one the person can change: `FieldError` under the picker, "Este parceiro não existe mais. Escolha outro." (or "Este produto não existe mais. Escolha outro."), and the picker is fetched again; the list or ticket behind is fetched again too, and if the code is gone the dialog closes |
| 409 `conflict` | `Alert` (destructive) inside the dialog with the API's message (the code changed at the same time) and the button "Atualizar", which fetches the lists and the ticket again and closes the dialog (the person opens it again from the fresh row) |
| 403 `forbidden` | `Alert` (destructive) in the dialog with the API's message; the member's permissions are refreshed (section 8) |
| The picker's list is not allowed | the field is replaced by "Você não tem permissão para ver os parceiros." (or "os produtos") and the dialog shows an `Alert` (info) with it; the confirm button stays disabled |
| Network failure | `Alert` (destructive) "Sem conexão com o servidor. Confira a internet e tente de novo."; the choice stays |
| Success | the dialog closes and the toast above |
| Loading, empty | not applicable (the pickers have their own, 6.12) |

## Accessibility

- `role="dialog"` with the title as its name and the first sentence as its description; the info is read with the description. Focus starts on the picker's trigger and returns to the button or the menu item that opened the dialog, or to the heading of the page when that button is gone (the "Vincular" of a row that left the "Sem vínculo" list).
- The pairs are a `dl`. The picker follows 6.12 (combobox role, arrow keys, Enter, Esc, the count announced politely). A disabled product option carries its reason as text, not only as a gray look.
- The warning about a change is `role="status"` and comes before the field in the reading order.

## Acceptance criteria covered

None (no feature spec). Derived from `weighing`: an alias is linked to a partner of the company (checked with `PartnerDirectory`), or, for a `Producer` alias, to the company's own stock, or unlinked; a product alias is linked to a product that exists in the company and is measured in kilograms (`product_not_in_kilograms`); linking never changes a ticket; the stock picks up the tickets that were waiting within a minute; a ticket already posted is fixed by undoing its launch and relaunching it.

## Open points

- Nothing here is assumed any more: the bodies of the updates, how to unlink, and the codes are the module's own (Q33 is in 14.1). The module is in `backend/openapi.json`.
- The product options that are not measured in kilograms are disabled using the `unit` of `GET /products` (inventory), which the picker already has for every product it lists. The weighing responses carry `product_unit` only for the product already linked (Q69), which does not help to choose another. The API checks it anyway (`product_not_in_kilograms`).
- Whether a `Producer` code may link to a partner that is not of the type Produtor is not limited by the rules; the picker offers every partner (Q31).
