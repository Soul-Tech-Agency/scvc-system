# Tickets em andamento

**Route:** none, a block at the top of `/balanca/tickets` · **Users and permission:** whoever opens the tickets list (`ticket:read`) · **Company kind:** grain merchant only · **Status:** specified, not built. It waits for the scale app, which does not send these tickets yet.

Rules: `backend/crates/weighing/docs/scales-and-import.md` (Tickets in progress). Patterns: `tickets.md`, `design-system.md`. **Every text below is proposed, to be approved by the user.**

## Purpose

See the trucks that are in the yard now, before the scale finishes them. It is only to look: no link, no action, no total. Nothing in it is in the stock.

## Data

`GET /open-tickets?per_page=100` when the page opens, when the window gets focus, and every 60 seconds while the tab is visible. The filters of the list below do not change it. The server already leaves out the tickets that arrived in the list, the scales removed, and what was not reported for 2 days.

## Layout

```
+------------------------------------------------------------------------------+
| Em andamento na balança (2)                                                  |
| Ainda não terminaram a pesagem e não entram no estoque.                      |
|------------------------------------------------------------------------------|
| 48300  [Entrada]   Soja    Produtor Um    ABC1D23   Bruto 33.000 kg          |
| Pesando · primeira pesagem 13/10/2026 14:20                                  |
| 48301  [Saída]     Milho   Cliente Um     DEF2G34   Bruto 41.200 kg          |
| Aguardando o peso final · primeira pesagem 13/10/2026 13:55                  |
+------------------------------------------------------------------------------+
```

A semantic list with a heading, one item per ticket, in the order of the answer. On a phone the parts of an item wrap, in the same order.

| Part | Rule |
|---|---|
| Ticket | `scale_code`, as text; without it "Sem número" |
| Direction | the badge of `tickets.md`; absent when null |
| Names | `product_name`, then `producer_name`, else `customer_name`, as the scale wrote them; a null one is left out |
| Weights | "Bruto {n} kg", "Tara {n} kg", only the ones taken |
| `situation` | `weighing` "Pesando"; `awaiting_final_weight` "Aguardando o peso final" |
| Scale's name | only when the company has more than one scale |
| Old report | `reported_at` more than 10 minutes ago: "Atualizado pela balança em {dd/mm/aaaa HH:mm}", with the warning icon (10 minutes is proposed: it depends on how often the scale app will report) |

## States

- **Nothing in progress**, or still loading for the first time: the block is not drawn, so a company whose scale does not report never sees it.
- **More than 100** (`meta.total`): the last line says "Mostrando 100 de {n}."
- **Error** on the first read: the block is not drawn, and the tickets list works as before. On a later read: the last answer stays, with "Não foi possível atualizar." and "Tentar de novo".

## Accessibility

The block is a `section` named by its heading. A refresh moves no focus and is not announced. The situation and the old report are text, never only color.
