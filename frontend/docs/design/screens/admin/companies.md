# Companhias (diretório da plataforma)

**Route:** `/admin/companhias` · **Layout:** Admin (3.8) · **Template:** List (3.5) · **Users:** the platform admin · **Permission:** active admin with a fresh second factor

Rules: `docs/product/features/platform-admin.md` (D2, D3, AC-6 to AC-8). Patterns: 6.1, 6.2, 6.26, 6.6, 6.9, 7.4, 7.6, 7.7, 7.8.

## Purpose

Know who uses the system and reach an owner at once: every company with its kind, status, owners and their contacts, members, and last activity. Read-only: no action changes a company, and nothing of a company's business data is shown (AC-7: no partners, products, stock, tickets, money, notes, certificates, settings, or audit records). There is no detail page in slice 1: the row carries everything.

## Layout

```
+---------------------------------------------------------------------------------------------------+
| Companhias                                                                                        |
| 42 companhias                                                                                     |
|                                                                                                   |
| [ (lupa) Buscar por nome, documento, e-mail ou celular  x ] [Tipo: Todos v] [Situação: Todas v]  Limpar filtros |
| +-----------------------------------------------------------------------------------------------+ |
| | Companhia              Tipo        Situação            Donos                        Membros  Criada em   Última atividade |
| |-----------------------------------------------------------------------------------------------| |
| | Cerealista Boa Safra   [Cerealista] [Ativa]            Luan Prado                         4  03/02/2026  04/11/2026 |
| | 12.345.678/0001-90                                     luan@boasafra.com.br (mail)                                  |
| |                                                        (14) 99999-9999 (WhatsApp)                                   |
| |                                                        Marta Prado                                                  |
| |                                                        Sem e-mail · (14) 98888-7777 (WhatsApp)                      |
| | Fazenda Santa Rita     [Fazenda]   [Exclusão agendada] Ana Souza ...                      1  10/05/2026  20/10/2026 |
| +-----------------------------------------------------------------------------------------------+ |
| 1–20 de 42            Linhas por página [20 v]               < Anterior  1 [2] 3  Próxima >       |
+---------------------------------------------------------------------------------------------------+
```

Phone (< 768 px), one row per company (`mobileRow`):

```
+--------------------------------+
| Companhias                     |
| 42 companhias                  |
| [ (lupa) Buscar...           ] |
| [ Tipo: Todos              v ] |
| [ Situação: Todas          v ] |
| +----------------------------+ |
| | Cerealista Boa Safra       | |
| | 12.345.678/0001-90         | |
| | [Cerealista] [Ativa]       | |
| | Luan Prado                 | |
| |  luan@boasafra.com.br      | |
| |  (14) 99999-9999 [WhatsApp]| |
| | 4 membros · criada em      | |
| | 03/02/2026 · última        | |
| | atividade 04/11/2026       | |
| +----------------------------+ |
+--------------------------------+
```

## Components

`PageHeader`, `FilterBar` (6.26) with `SearchInput` and two `FilterField kind="select"` (`Select`), `DataTable` (`Table`, `mobileRow`), `StatusBadge`, `Badge`, `Document` (7.6), `Phone` (7.7), `Button` variant `link`, `Pagination`, `Skeleton`, `Empty`, `Alert`.

## Columns

| Column | Content | Align | API field (proposed, `GET /admin/companies`) |
|---|---|---|---|
| Companhia | the name (`font-medium`, plain text: no detail page) and under it the CPF or CNPJ masked (7.6) in `text-muted-foreground` | left | `name`, `document` |
| Tipo | `Badge` outline neutral "Fazenda" or "Cerealista" (as in the company switcher) | left | `kind` (`farm`, `grain_merchant`) |
| Situação | `StatusBadge`: **Ativa**, **Exclusão agendada**, **Removida** (6.9, Platform) | left | `status` (`active`, `purge_scheduled`, `removed`) |
| Donos | one block per owner: name; then the e-mail as a `mailto:` link, or "Sem e-mail" in `text-muted-foreground`; then the phone (7.7) followed by a `link` button "WhatsApp" (`MessageCircle`) opening `https://wa.me/{55DDDNÚMERO}` in a new tab | left | `owners[]`: `name`, `email` (nullable), `phone` |
| Membros | the count, `tabular-nums` | right | `member_count` |
| Criada em | `dd/MM/yyyy` | right | `created_at` |
| Última atividade | `dd/MM/yyyy`; "—" with the hidden text "sem atividade" when null | right | `last_activity_at` |

No actions column: nothing on a row changes anything. The contacts are real selectable text, so they can be copied.

## Filters and search (6.26)

Search + 2 filters: all visible, no "Mais filtros". On phones both selects are **phone inline** (stacked, 6.2: two or fewer stay inline).

| Control | Label (trigger) | Options | Default | URL | API |
|---|---|---|---|---|---|
| Search | hidden label "Buscar companhia"; placeholder "Buscar por nome, documento, e-mail ou celular" | — | empty | `busca` | `search` (name, document, owner's e-mail or phone, AC-6; recorded `[anonymized]`, AC-8) |
| Tipo | "Tipo: Todos" | Todos, Fazenda, Cerealista | Todos | `tipo` (`farm`, `grain_merchant`) | `kind` |
| Situação | "Situação: Todas" | Todas, Ativa, Exclusão agendada, Removida | Todas | `situacao` (`active`, `purge_scheduled`, `removed`) | `status` |

`pagina`, `por_pagina` as in 6.1. The order is the API's (proposed: newest company first). The search is debounced 300 ms; a document typed with or without punctuation is sent without it. A phone typed with a mask is sent as typed digits (the API normalizes).

## Actions

| Action | What it does | Call |
|---|---|---|
| Load the list | as 6.1 | `GET /admin/companies?search&kind&status&page&per_page` |
| e-mail link | opens the admin's e-mail app (`mailto:`) | none |
| WhatsApp | opens WhatsApp with the owner's number, new tab (`rel="noopener noreferrer"`) | none |

## States and texts

| State | What the user sees |
|---|---|
| First load | 8 skeleton rows (5 on phones); title at once |
| Refetch | rows at `opacity-60`, `aria-busy` |
| Empty, nothing yet | `Empty` icon `Building2`, "Nenhuma companhia cadastrada", "As companhias aparecem aqui quando alguém cria a primeira." No button |
| Empty, filtered | "Nada encontrado", "Nenhuma companhia com essa busca ou esses filtros.", `Limpar filtros` |
| Error | `Alert` destructive with the API's message, `Tentar de novo` |
| Owner without phone (should not happen) | "Sem celular" in `text-muted-foreground`, no WhatsApp button |
| Count | "1 companhia", "{n} companhias" |

## Responsive and accessibility

- Desktop: 7 columns at 1280 px; Donos is the widest (`min-w-64`). Between 768 and 1279 px the table scrolls inside its container with the Companhia column sticky (6.1's exception for wide tables).
- `caption` (hidden) "Lista de companhias da plataforma".
- The WhatsApp button's name is "WhatsApp de {nome do dono}" and says it opens a new tab (hidden " (abre em nova aba)"); the e-mail link's name is the address. Targets 24 px minimum on desktop, 44 px on phones.
- Badges carry words and icons, never color alone.

## Acceptance criteria covered

AC-6 (every field, search, pagination, both A and B in the default list), AC-7 (no business data, no detail page), AC-8 (the search is a normal `search` parameter; the API anonymizes it).

## Open points

- The `kind` and `status` filters assume the API offers them; AC-6 only requires the search. If not, the bar is the search alone.
- "Assistant enabled or not", listed in the spec's directory table but not in AC-6, is left out.
