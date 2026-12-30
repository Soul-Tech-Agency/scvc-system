# Colheitas

**Route:** `/lavoura/colheitas` · **Layout:** App · **Users:** the office clerk or the farm manager typing the loads from the cerealista's tickets, the owner (what each talhão produced) · **Permission to open:** owner or `field_harvest:read`; the actions need `field_harvest:create`, `field_harvest:update`, `field_harvest:delete` · **Company kind:** farm only

Rules: `backend/crates/farming/docs/harvest-records.md` (HarvestRecord, Usecases, Routes, Errors), `backend/crates/farming/docs/costs-and-yield.md` (the figures). Feature: `docs/product/features/fields.md` (F9, F10, F12; slice 4: AC-24 to AC-27). Contract: `/harvest-records` (`farming_harvest_record_list`, `_remove`); confirmed against the API when the backend is built. Patterns: `design-system.md` 6.1, 6.2, 6.5, 6.6, 7.2, 7.4, 8, 9.

## Purpose

The record of what each talhão harvested, **one record per load** (or one record for a total). The farm's grain is weighed at the cerealista, which is another company, so the farm types the loads here from the tickets it files per talhão (the date, the cerealista's ticket code, the peso líquido and the peso final, and where it went).

A colheita **never moves the stock**: the farm's grain is at the cerealista, as the farm's balance there. This page says so under its title, so nobody looks for the grain in the stock after typing it. The productivity (sacas per hectare or per alqueire) and the cost per saca of each talhão are worked out from these records, by the **peso final** (after the moisture and impurity discounts), with the peso líquido beside it (F10); they are shown on the talhão's plantio (`planting.md`) and in the safra's comparison (`harvest-comparison.md`).

## Layout

Desktop:

```
+------------------------------------------------------------------------------------------------------+
| Colheitas                                                              [ + Registrar colheita ]      |
| 36 cargas                                                                                            |
| As cargas colhidas em cada talhão, com o peso do ticket da cerealista. Aqui é só o registro: a       |
| colheita não muda o estoque.                                                                         |
|                                                                                                      |
| [ (lupa) Buscar pelo código do ticket (x) ] [ Safra: Soja 2025/26 v ] [ Talhão: Todos v ]            |
| [ Destino: Todos v ] [ Período: Todo o período v ]                                  Limpar filtros   |
| +--------------------------------------------------------------------------------------------------+ |
| | Colheita              Talhão e safra          Destino                  Líquido        Final   [..]| |
| |--------------------------------------------------------------------------------------------------| |
| | 02/04/2026            Talhão A · Soja 2025/26 Cerealista Boa Safra    18.000 kg     17.460 kg    | |
| | ticket 48213          Paraúna                                                       291,00 sc    | |
| | 02/04/2026            Talhão A · Soja 2025/26 Cerealista Boa Safra    27.400 kg     27.400 kg    | |
| | ticket 48212          Paraúna                                                       456,67 sc    | |
| +--------------------------------------------------------------------------------------------------+ |
| 1–20 de 36      Linhas por página [20 v]                           < Anterior 1 2 Próxima >          |
+------------------------------------------------------------------------------------------------------+
```

The first column carries the date as the link to `/lavoura/colheitas/{id}` and, under it in `text-muted-foreground`, "ticket {código}" (nothing when the record has none). A `Badge` warning under it says "Ticket corrigido pela cerealista" or "Ticket não está mais na cerealista" when `ticket.state` is `changed` or `gone`; the phone row has it too. The "Final" cell carries the kilograms and, under them in `text-muted-foreground`, the sacas, in the style of the stock screens (7.2, "Grain in two units").

Phone (360 px): the search and "Safra" inline, the other filters inside a "Filtros" sheet. Each load is a list item:

```
+--------------------------------+
| 02/04/2026 · ticket 48213   [..]|
| Talhão A · Soja 2025/26         |
| Cerealista Boa Safra            |
| Final 17.460 kg (291,00 sc)     |
| Líquido 18.000 kg               |
+--------------------------------+
```

The date is the link (44 px), the actions button at the top right. "Registrar colheita" goes under the title, full width.

## Components

`PageHeader`, `FilterBar` (`SearchInput`, `HarvestSelect`, `FieldCombobox`, `PartnerCombobox`, `PeriodFilter`, "Limpar filtros", the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Quantity`, `DateTime` (date only), `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is the safra in progress (the one that started last, else the latest), every talhão, every destination, no period, newest first (`harvested_on` descending, then registration), 20 per page.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Busca | `SearchInput`, label hidden "Buscar colheitas", placeholder "Buscar pelo código do ticket". It matches a whole code, so it has **no debounce**: it runs on Enter and on the clear `X`, and a helper under the box says "Digite o código inteiro e tecle Enter." (6.2) | free text, trimmed, max 200 characters | `busca` | `ticket_code` |
| Safra | "Safra: Soja 2025/26" | `HarvestSelect` with the first option "Todas as safras" | `safra` (the id, or `todas`) | `harvest_id` |
| Talhão | "Talhão: Todos" | `FieldCombobox`, first option "Todos os talhões" | `talhao` (the id) | `field_id` |
| Propriedade | "Propriedade: Todas". **Shown only when the company has at least one propriedade** | Todas as propriedades; the propriedades by name | `propriedade` (the id) | `property_id` |
| Destino | "Destino: Todos" | `PartnerCombobox` (the cerealistas first, 6.12), first option "Todos os destinos" | `destino` (the id) | `destination_id` |
| Período | "Período: Todo o período" | the presets of 6.2 plus "Todo o período"; default Todo o período; on `harvested_on` | `periodo`, `de`, `ate` | `from`, `to`: **dates** (`yyyy-MM-dd`, both included) |

A change goes back to page 1. "Limpar filtros" puts the safra back to its default and clears the rest. The links from the plantio's page and from the talhões' list send `safra` and `talhao`.

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Colheita | `harvested_on` as the link; below it "ticket {código}" | left | `harvested_on`, `ticket_code` |
| Talhão e safra | "{talhão} · {safra}"; below it the propriedade. Hidden below 768 px (it joins the item's second line) | left | `field_name`, `harvest_name`, `property_name` |
| Destino | the partner's name, "—" when none; a name that came `null` with the id set reads "Parceiro removido" in `text-muted-foreground` | left | `destination_name`, `destination_id` |
| Líquido | `Quantity`, in kg | right, `tabular-nums` | `net_grams` (grams; shown in kg, 7.2) |
| Final | `Quantity` in kg and, under it, in sacas | right, `tabular-nums` | `final_grams` |
| (Ações) | `MoreHorizontal` menu | right | — |

## Row actions

| Item | Visible when | What it does |
|---|---|---|
| Editar (or "Ver" without `field_harvest:update`) | always | goes to `/lavoura/colheitas/{id}` |
| Ver o talhão na safra | owner or `field:read` | goes to `/lavoura/plantios/{planting_id}` |
| Ver histórico | owner or `change_record:read` | goes to `/auditoria/alteracoes?entidade=harvest_record&registro={id}` |
| Remover | owner or `field_harvest:delete`; after a `Separator`, `text-destructive` | the confirmation below |

The menu button is named "Ações da colheita de {data} do {talhão}".

**Remover confirmation (`simple`):** title "Remover a colheita de {data} do {talhão}?"; text "Ela deixa de contar na produtividade e no custo por saca do talhão. O estoque não muda. Esta ação não pode ser desfeita."; buttons "Cancelar" and "Remover". Success: toast "Colheita removida." and the list reloads. A 404 `not_found` closes the dialog and reads the list again; any other error is a toast.

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar colheita (`field_harvest:create`) | goes to `/lavoura/colheitas/nova?safra={id}` with the safra the filter shows (no `safra` param when the filter is "Todas as safras"); the form starts with that safra (`harvest-record-form.md`) | none |
| Open the list; search; filter; page | changes the URL, then the query | `GET /harvest-records?page=&per_page=&harvest_id=&field_id=&property_id=&destination_id=&ticket_code=&from=&to=` (`farming_harvest_record_list`) → `{ data: [{ id, planting_id, field_name, property_name, harvest_name, harvested_on, net_grams, final_grams, destination_id, destination_name, ticket_code, notes, created_at }], meta }` |
| Remover | the confirmation above | `DELETE /harvest-records/{id}` (`farming_harvest_record_remove`) |
| Limpar filtros | see Filters | same list call |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, none yet | `Empty` with icon `Wheat`, title "Nenhuma colheita registrada", text "Registre as cargas que saíram de cada talhão, com o peso do ticket da cerealista. Assim você vê quantas sacas por hectare cada talhão produziu e quanto custou cada saca.", button "Registrar colheita" (only with `field_harvest:create`) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhuma colheita corresponde aos filtros escolhidos. Confira a safra, o talhão e o código do ticket, ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Not available (grain merchant) | `NotAvailableState` |
| Removing | the dialog's confirm button "Removendo…" |
| Success | toast "Colheita removida." |

## Responsive

360 px as above. The pager is shown only past 20 loads (6.1). From 768 px the table shows all its columns but "Talhão e safra" below 1024 px (it moves under the date).

## Accessibility

- Table `caption` "Lista de colheitas"; the first column is the link; weights carry their unit ("17.460 kg", "291,00 sc" with `title`/`abbr` "saca de 60 kg" the first time on the page).
- The result count is announced politely after a filter changes; focus after a removal goes to the page heading.
- The search field's helper is tied to it by `aria-describedby`.

## Acceptance criteria covered

`docs/product/features/fields.md`: **AC-24** (the loads of a plantio are listed with the date, the ticket's code, the peso líquido, the peso final, and the destination), **AC-27** (the page says the stock does not change), **AC-29** (`field_harvest:read`, `:delete`). Derived: `list` is ordered by `harvested_on DESC, created_at DESC, id DESC` and filters by plantio, talhão, safra, propriedade, destination, ticket code, and period; a removed record no longer counts.

## Open points

- The list shows no totals: the API paginates and gives none, and a page's sum would mislead. The plantio's page (`planting.md`) has the sums of the net and final weights of the whole plantio.
- `ticket_code` is a filter of the API (`backend/crates/farming/docs/harvest-records.md`, Usecases); whether it matches the whole code or a part is not said, so the search is written as a whole-code search. If it is a partial match, the helper becomes "Digite parte do código." and the debounce comes back.
- None about the cerealista's ticket: it is chosen in the form (`harvest-record-form.md`, "The ticket dialog").
