# Wiring the dashboard, slice by slice

The charts and the past months are on the page. The parts of "Editar" exist and are tested, but the page does not use them. This is the plan to connect them. Rules: `docs/product/features/custom-dashboard-grid.md` and ADR 0030 D14. G7, G12 and G14 are on the page of the card. Delete this file when the last slice below is.

Paths are under `frontend/src/features/dashboard/`.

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
| **G7, G12, G14** in the grid | the bar in the page of the card; functions and other cards; the removal that names who uses the card | the bar in the panel of the gallery; the cards not saved yet in `board.unsaved` and in the `uses` of the preview; the removal inside "Editar"; the old addresses lead to "Editar" | `edit-grid.tsx`, `gallery.tsx`, `lib/use-live-result.ts` | G5; the servers of G11 and G13 | with G3b | 1.5 |
| **G8** charts by month | on the page: the queue, the card, the page of the card | in the gallery, with groups and search; "Gráfico" and larger by changing the size | `gallery.tsx` | G5 | yes | 1 |
| **G9** bars | on the page, the four by name included | the gallery | `gallery.tsx` | G5 | yes, or with G8 | 0.5 |
| **G10** past months | on the page, for a card with a stored place; "Modelo" in the page of the card | "Modelo" in the element's menu, with "precisa de…" for the ones that do not fit | `edit-grid.tsx` | G3b | yes | 0.5 |

## Order

- **D-4 (a), formulas first:** G3b, G4, G5, G6, the rest of G7, G8, G9, G10. About 15 hours.
- **D-4 (b), charts first:** G3b, G4, G5, G6, G8, G9, G10, the rest of G7. The same hours.
- One after the other: all of them edit the same files. G6 may move later without holding the others.

## Publishing

- G3a is already on the page of this branch, so **nothing of this branch is published before G3b**, nor before G1 and G2 are in production.
- After someone saves a position, the version to go back to must be one that keeps positions (G2 or later).
- A server slice goes out with its screen or before it. No slice changes the database.

## In every slice

- Turn on only its own kind of card: the test "a card of a newer version" in `dashboard-page.test.tsx` keeps the others closed, and loses one line per slice.
- Bring its browser checks from `agent/tmp-dashboard-chart-pictures` into `frontend/e2e/`: nothing cut in silence, 200% text, both themes, and the frames of a resize with 24 cards. That branch is never merged.
- The texts that wait for approval are at the end of `card.md` and `charts.md`.
