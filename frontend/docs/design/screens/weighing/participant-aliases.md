# Participantes da balança

**Route:** `/balanca/codigos/participantes` · **Layout:** App · **Users:** the office clerk (links producers all day in the season), the owner or manager (sets up a new scale); read-only for anyone with only `participant_alias:read` · **Permission to open:** owner or `participant_alias:read`; linking needs `participant_alias:update` · **Company kind:** grain merchant only

Rules: `backend/crates/weighing/docs/linking.md` (ParticipantAlias, Usecases: ParticipantAlias get / list / update, Linking scale codes to the system), `backend/crates/weighing/docs/stock.md` (Stock). Routes: the module's Routes section and its `utoipa` annotations (`backend/crates/weighing/src/infra/http/participant_alias.rs`). Patterns: `design-system.md` 3.5 (`SectionNav`), 6.1, 6.2, 6.6, 6.9, 6.12, 7.10, 8. The dialog that links is `link-alias-dialog.md`.

## Purpose

The scale software has its own registry of people and companies: a producer "Marco" with code 15, a driver "Pedro" with code 41. The scale sends the name and the code with every ticket, and the system creates a *participant code* the first time it sees one. This list is where each code is told who it is in the system, by linking it to a partner (or, for a producer, to the company's own stock).

It is the queue the clerk works down: the default view shows the codes **without a link**. A producer code without a link keeps its tickets out of the stock ("Aguardando vínculo") until it is linked. A customer, carrier, driver, or grain merchant code can stay without a link; the stock does not need it, but the link lets the clerk find every ticket of a partner.

The list does not create, rename, or remove a code: only the scale creates them, and a code is removed only with its scale.

## Layout

```
+------------------------------------------------------------------------------+
| Participantes da balança                                                     |
| 9 códigos sem vínculo                                                        |
| Cada pessoa ou empresa cadastrada na balança tem um código. Vincule cada     |
| código ao parceiro do sistema. A mesma pessoa com dois códigos (Marco e      |
| Marco Antonio) tem dois vínculos para o mesmo parceiro.                      |
|                                                                              |
| Participantes | Produtos | Descontos                                         |
|                                                                              |
| [ (lupa) Buscar pelo nome ou código na balança (x) ] [ Vínculo: Sem vínculo v ] |
| [ Papel: Todos v ] [ Balança: Todas v ] [ Parceiro: Todos v ]  Limpar filtros|
| +--------------------------------------------------------------------------+ |
| | Na balança          Papel     Balança            Vínculo           [..]  | |
| |--------------------------------------------------------------------------| |
| | Marco               [Produtor] Balança da matriz [Sem vínculo]            | |
| | código 15                                        [ Vincular ]       [..]  | |
| | Pedro               [Motorista] Balança da matriz [Sem vínculo]           | |
| | código 41                                        [ Vincular ]       [..]  | |
| | João da Silva       [Produtor] Balança da matriz João da Silva      [..]  | |
| | código 8                                         [ Trocar vínculo ]       | |
| +--------------------------------------------------------------------------+ |
+------------------------------------------------------------------------------+
```

The count under the title follows the view: "9 códigos sem vínculo" in the default view, "134 códigos" with "Vínculo: Todos", "1 código" for one; the pager appears only past 20 rows (6.1).

"Participantes | Produtos | Descontos" is the `SectionNav` of the group "Códigos da balança" (`aria-label` "Códigos da balança"); it lists only the tabs the member may open, and "Participantes" is the current one (`aria-current="page"`). The page keeps its own `h1` and `<title>` ("Participantes da balança · {APP_NAME}").

Phone (360 px): the search and the "Vínculo" select inline; the other three filters in a "Filtros" sheet. Each code is a list item: the name on the first line with the role badge, "código 15 · Balança da matriz" below in `text-muted-foreground`, the link on the third line (the partner's name, "Estoque da companhia", or the badge "Sem vínculo"), the button "Vincular" full width at 44 px under it, and the actions button at the top right.

## Components

`PageHeader` (no primary button: codes are not created here), `SectionNav`, `FilterBar` (`SearchInput`, `Select`, `PartnerCombobox`, "Limpar filtros", the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Badge` (role, outline; link, 6.9), `DropdownMenu`, `Button`, `LinkAliasDialog` (`link-alias-dialog.md`), `ConfirmDialog` (`simple`, the undo), `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## Filters

The default view is the codes without a link, in the API's order, 20 per page. The closed "Vínculo" control says it ("Vínculo: Sem vínculo"), so the default is never hidden.

| Control | Label / placeholder | Options | URL | API parameter |
|---|---|---|---|---|
| Search | placeholder "Buscar pelo nome ou código na balança"; hidden label "Buscar participantes"; matches part of the name or of the scale's code (`external_id`), without accents, capitals, or punctuation ("marco antonio" finds "MARCO ANTÔNIO"; "15" finds the code 15) (Q70) | free text, 300 ms debounce | `busca` | `search` |
| Vínculo | "Vínculo: Sem vínculo" | Sem vínculo (`false`, the default); Só vinculados (`true`); Todos (`todos`: the filter is not sent). A producer linked to the company's own stock counts as linked (the API says so) | `vinculado` | `linked` |
| Papel | "Papel: Todos" | Todos; Produtor (`producer`); Cliente (`customer`); Transportadora (`carrier`); Cerealista (`grain_merchant`); Motorista (`driver`). A scale sends only these five roles: the partner types Corretor and Funcionário are not roles of a participant (employees AC-1) | `papel` (the API's value) | `partner_type` |
| Balança | "Balança: Todas" | Todas as balanças; the company's scales by name. **Shown only when the member may read scales and the company has two or more** | `balanca` (the id) | `scale_id` |
| Parceiro | "Parceiro: Todos" | `PartnerCombobox`, first option "Todos os parceiros"; the codes linked to that partner | `parceiro` (the id) | `partner_id` |

A change goes back to page 1. "Limpar filtros" puts the default back (Sem vínculo, nothing else). Choosing a partner while "Sem vínculo" is on would always be empty, so choosing a partner sets "Vínculo" to "Só vinculados" for the person; the person can change it back.

A line under the filters, always shown, in `text-muted-foreground`: "Um produtor sem vínculo impede os tickets dele de entrar no estoque. Os outros papéis podem ficar sem vínculo."

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Na balança | the name as the scale last sent it, as plain text; below, in `text-muted-foreground`, "código {código}" (the first line is not a link: a code has no page of its own). A code the scale sent without a name reads "Código 15" in `text-muted-foreground` on the first line and has no second line (7.10) | left | `name`, `external_id` |
| Papel | the role as an outline `Badge` | left | `partner_type` |
| Balança | the scale's name | left | `scale_name` |
| Vínculo | see below | left | `partner_id`, `partner_name`, `own_stock` |
| (Ações) | `MoreHorizontal` menu | right | — |

**Vínculo:**

| The code | Shows | Inline button |
|---|---|---|
| linked to a partner | the partner's name (`partner_name`), as a link to `/parceiros/{partner_id}` (plain text without `partner:read`). If `partner_name` is `null` with `partner_id` set, the partner was removed: "Parceiro removido" in `text-muted-foreground`, no link | "Trocar vínculo" (`ghost`, `sm`) |
| a producer linked to the company's own stock | "Estoque da companhia" | "Trocar vínculo" |
| a producer without a link | the badge "Sem vínculo" (`warning`, `Link2Off`) | "Vincular" (`outline`, `sm`) |
| any other role without a link | the badge "Sem vínculo" (`outline` neutral, `Link2Off`) | "Vincular" (`outline`, `sm`) |

The inline buttons need `participant_alias:update`; without it the cell only states the link. The order of the rows is the API's: newest code first (`created_at DESC, id DESC`), so the code that arrived last is on top of the queue.

## Row actions

**#127 (S1):** a producer code can be marked "Não é depositante" (a carrier's or a buyer's code that must never be the owner of a load): the badge in "Papel", the menu item "Marcar como não depositante" / "Desmarcar não depositante", the filter "Marca" and its confirmation are in `owner-vs-destination.md`, section 1.

| Item | Visible when | Call |
|---|---|---|
| Vincular / Trocar vínculo | owner or `participant_alias:update` | opens `link-alias-dialog.md` (same as the inline button) |
| Desfazer vínculo | owner or `participant_alias:update`, and the code is linked | the `simple` confirmation of `link-alias-dialog.md` |
| Ver tickets | owner or `ticket:read` | goes to `/balanca/tickets?participante={id}&periodo=todos` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=participant_alias&registro={id}` |

The menu button is named "Ações de {nome} (código {código})", or "Ações do código {código}" when the scale sent no name. The inline button is named "Vincular o código 15, Marco" and, on a linked code, "Trocar vínculo do código 15, Marco" (without a name: "Vincular o código 15").

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; search; filter; page | changes the URL, then the query | `GET /participant-aliases?page=&per_page=&search=&linked=&partner_type=&scale_id=&partner_id=` (`weighing_participant_alias_list`) → `{ data: ParticipantAliasData[], meta }`; an item is `id`, `scale_id`, `scale_name`, `partner_type`, `external_id`, `name`, `partner_id`, `partner_name`, `own_stock`, `created_at`. A `partner_type` or `search` the API refuses is a 422 `invalid` with `field`; `search` is trimmed and has at most 200 characters |
| Limpar filtros | as above | same list call |
| Vincular, Trocar vínculo, Desfazer vínculo | as in the dialog's spec; the list is fetched again after each, and a code that is now linked leaves the default view | `PATCH /participant-aliases/{id}` (`weighing_participant_alias_update`) |

There are no calls to create or remove a code.

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header, the `SectionNav`, and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, default ("Sem vínculo") | `Empty` with icon `Link2`, title "Nenhum código sem vínculo", text "Todos os participantes que a balança já enviou estão vinculados. Quando chegar um novo, ele aparece aqui.", button "Ver todos os códigos" (sets "Vínculo: Todos") |
| Empty, no code at all ("Todos" and no other filter) | `Empty` with icon `Link2`, title "Nenhum participante ainda", text "Os participantes aparecem aqui quando chega o primeiro ticket que os usa. Só a balança cria os códigos; aqui você vincula cada um a um parceiro." |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum código corresponde à busca ou aos filtros escolhidos. Confira o que você digitou ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| A picker without permission | the field is replaced by "Você não tem permissão para ver os parceiros."; the others keep working |
| Success of a row action | the toast of the dialog ("Código vinculado.", "Vínculo trocado.", "Vínculo desfeito.") and the refreshed list |

## Responsive

360 px as above. From 768 px the table shows all columns; between 768 and 1023 px "Balança" goes under the name, with the code, in the first column. The button "Vincular" is `h-9` from 768 px and `h-11` below. The pager hides when the total fits in 20 (6.1).

## Accessibility

- Table `caption` "Códigos de participantes da balança"; the actions column header is the hidden text "Ações"; the `SectionNav` is a `nav` with an `aria-label`.
- The link status is a word in a badge with an icon; the inline button's name says which code ("Vincular o código 15, Marco").
- The result count under the title is announced politely after a filter changes ("21 códigos encontrados"). Focus after "Desfazer vínculo" or a link that makes a row leave the list goes to the page heading.

## Acceptance criteria covered

None (no feature spec). Derived from `weighing`: `list` filters `scale_id`, `partner_type`, linked or unlinked (`own_stock` counts as linked), `partner_id`, and a search by name; `update` links to a partner of the company, or a `Producer` alias to the company's own stock, or unlinks it, and changes nothing else; aliases are created only by the scale and deleted only with their scale or company; linking takes effect at once in every search and filter.

## Open points

- Nothing here is assumed any more: the route, the parameters (`linked`, `partner_type`, `scale_id`, `partner_id`, `search`), and the fields are the module's own (Q24 and Q33 are in 14.1). The module is in `backend/openapi.json`.
- Whether the picker should favor partners of the type of the code (Q31). The list shows the link only; the partner types are on the partners page.
- The search matches the scale's code too (Q70, answered in 14.1), so a code the scale sent without a name is found by typing it.
