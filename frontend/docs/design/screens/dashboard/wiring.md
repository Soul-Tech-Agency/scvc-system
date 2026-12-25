# Wiring the dashboard, slice by slice

The parts exist and are tested, but the page does not use them: it shows a chart, a function or a card that uses another as "versão mais nova". This is the plan to connect them. Rules: `docs/product/features/custom-dashboard-grid.md` and ADR 0030 D14. Delete this file when G14 is on the page.

Paths are under `frontend/src/features/dashboard/`.

## Before the first slice

Merge `agent/release-next`. Two files conflict: `lib/texts.ts` (keep its approved text for an unknown card) and `backend/app/docs/middleware.md`.

## The user's four decisions

| | Question | Changes |
|---|---|---|
| D-1 | "Avisos" fixed on top, or cards | nothing here if fixed. As cards, it is a new slice with a server part, not in this plan |
| D-2 | the phone edits, or only shows | G6 |
| D-3 | empty rows close, or stay | G3b: one call to `closeEmptyRows` in the save and in each gesture, or none |
| D-4 | formulas or charts first | only the order of G7 against G8 and G9 |

## The slices

Hours are of one agent, with its tests and GitHub runs, without review rounds. They are estimates from one measure: the display half of G10 took about 1 h 15, half of it waiting for the runs. G3b, G4 and G5 are the least certain, because their screens do not exist yet.

| Slice | Ready | To do | Files | Waits for | Alone in a publish? | Hours |
|---|---|---|---|---|---|---|
| **G3b** "Editar" | geometry: `arrange`, `moveCard`, `resizeCard`, steps, `boundsOf`; the grid; the server | the mode, its draft and undo, "Mover" and "Tamanho", keyboard and announcements, one save, leave warning, conflict | new `components/edit-grid.tsx` and `lib/grid/use-draft.ts`; `dashboard-section.tsx`, `dashboard-grid.tsx`, `card-frame.tsx`, `lib/texts.ts` | D-3; G1 and G2 in production | only together with G3a | 2.5 |
| **G4** dragging | `cellAt`, `sizeAt` | pointer events, landing mark, handle for touch, page scroll at the edges, reduced motion | new `components/use-drag.ts`; `edit-grid.tsx` | G3b | yes | 2 |
| **G5** gallery | `freePlace`, the pickers of today | the panel with groups and search, tap or drag, filters in the panel | new `components/gallery.tsx`; `edit-grid.tsx`, `measure-filters.tsx` | G3b; G4 for the drag from the gallery | yes | 2.5 |
| **G6** phone | `phoneOrder` | add, change, remove, "Subir" and "Descer"; end "Organizar cards" | `edit-grid.tsx`, `dashboard-section.tsx`; remove `organize-panel.tsx` | D-2; G5 | yes | 1.5 (only showing: 1) |
| **G7** formula bar | `FormulaBar`, reading and writing the text | put it in the panel and in the editor's page, remove the page of chips | `card-form.tsx`, `card-editor.tsx`; remove `formula-builder.tsx`, `term-list.tsx` and what only they use | G5, D-4 for the order | yes | 1.5 |
| **G8** charts by month | `ChartCard`, `isKnownChartCard`, types, the server | the request, two at a time and only for what is on the screen; charts in the grid and in the gallery, with their options; names from the catalog; kind `chart` in the placement | `api/dashboard.ts`, `api/keys.ts`, `dashboard-grid.tsx`, `gallery.tsx`, `lib/grid/placed-cards.ts`, new `components/chart-options.tsx` | G5; its server | yes, with or after its server | 2.5 |
| **G9** bars | `TopBars`, `BarsWhole` | the three charts in the gallery, with the period | `gallery.tsx`, `chart-options.tsx` | G8 | yes, or with G8 | 1 |
| **G10** past months | both models, `isKnownHistory`, `hasPastValues` | the request through the queue of G8, asked again once when today's number differs; "Modelo" in the element's menu | `api/dashboard.ts`, `dashboard-grid.tsx`, `edit-grid.tsx`, `lib/number-model.ts` | G8; its server (`reads`, `comparison`, the series `value`) | yes, with or after its server | 1.5 |
| **G12** functions | the bar reads and suggests them | accept functions in `isKnownCard`, and in the reading of the card | `lib/known-card.ts`, `api/types.ts` (`PlainCard`) | G7; the server of G11 | yes, or with G7 | 1 |
| **G14** another card | the bar, `references.ts`, `RemoveCardDialog` | accept the reference in `isKnownCard`; pass `cards` to the grid and to the preview, with the unsaved ones in `uses`; use the dialog when removing | `lib/known-card.ts`, `dashboard-grid.tsx`, `dashboard-section.tsx`, `card-form.tsx` | G12; the server of G13 | yes, or with G12 | 1.5 |

## Order

- **D-4 (a), formulas first:** G3b, G4, G5, G6, G7, G12, G14, G8, G9, G10. About 17 to 18 hours.
- **D-4 (b), charts first:** G3b, G4, G5, G6, G8, G9, G10, G7, G12, G14. The same hours.
- One after the other: all of them edit the same files. G6 may move later without holding the others.

## Publishing

- G3a is already on the page of this branch, so **nothing of this branch is published before G3b**, nor before G1 and G2 are in production.
- After someone saves a position, the version to go back to must be one that keeps positions (G2 or later).
- A server slice goes out with its screen or before it. No slice changes the database.

## In every slice

- Turn on only its own kind of card: the test "a card of a newer version" in `dashboard-page.test.tsx` keeps the others closed, and loses one line per slice.
- Bring its browser checks from `agent/tmp-dashboard-chart-pictures` into `frontend/e2e/`: nothing cut in silence, 200% text, both themes, and the frames of a resize with 24 cards. That branch is never merged.
- The texts that wait for approval are at the end of `card.md` and `charts.md`.
