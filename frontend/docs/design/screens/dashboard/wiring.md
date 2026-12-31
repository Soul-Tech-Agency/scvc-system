# Wiring the dashboard, slice by slice

The charts, the past months and "Editar" are on the page. This is the plan of what is left to connect. Rules: `docs/product/features/custom-dashboard-grid.md` and ADR 0030 D14. G7, G12 and G14 are on the page of the card. Delete this file when the last slice below is.

Paths are under `frontend/src/features/dashboard/`.

## The user's four decisions

Decided on 2026-12-25: option (a) in all four. "Avisos" stays fixed (replaced on 2026-12-26 by the user: the page has only the cards), the phone edits everything but the size, empty rows close, and formulas come before charts.

| | Question | Changes |
|---|---|---|
| D-1 | "Avisos" fixed on top, or cards | replaced on 2026-12-26 by the user: the page has no "Avisos" |
| D-2 | the phone edits, or only shows | G6 |
| D-3 | empty rows close, or stay | done: `cardsInPlace` and each gesture call `closeEmptyRows` |
| D-4 | formulas or charts first | only the order of G7 against G8 and G9 |

## The slices

Hours are of one agent, with its tests and GitHub runs, without review rounds. They are estimates from one measure: the display half of G10 took about 1 h 15, half of it waiting for the runs.

| Slice | Ready | To do | Files | Waits for | Alone in a publish? | Hours |
|---|---|---|---|---|---|---|
| **G3b** "Editar" | **done**: `home.md`, "Editar" | nothing | `components/edit-grid.tsx`, `lib/grid/use-draft.ts`, `src/lib/use-leave-guard.ts` | G1 and G2 in production | only together with G3a | |
| **G4** dragging on the grid | **done**: `home.md`, "Editar". Dragging from the gallery comes with G5 | nothing | `components/use-drag.ts` | G3b | with G3b | |
| **G5** gallery | **done**: `home.md`, "Editar". A new kind joins with its items in `galleryGroups`, and its options beside `CardPanel` in `edit-grid.tsx` | nothing | `lib/gallery.ts`, `components/gallery.tsx`, `components/card-panel.tsx` | G3b; G4 for the drag from the gallery | yes | 2.5 |
| **G6** phone | **done**: `home.md`, "Editar", "On the phone" | nothing | `lib/use-wide-grid.ts`, `components/edit-grid.tsx` | G5 | yes | |
| **G7, G12, G14** in the grid | the bar in the page of the card; functions and other cards; the removal that names who uses the card | the bar in the panel of the gallery; the cards not saved yet in `board.unsaved` and in the `uses` of the preview; the old addresses lead to "Editar" | `edit-grid.tsx`, `gallery.tsx`, `lib/use-live-result.ts` | G5; the servers of G11 and G13 | with G3b | 1.5 |
| **G8**, **G9** charts | **done**: the page, the page of the card, the gallery and the panel in "Editar" (`home.md`, `charts.md`). A new chart joins with its definition in `lib/chart-model.ts`, its title and, when its group is not "Dinheiro", its line in `CHART_GROUPS` of `lib/gallery.ts` | nothing | `lib/use-chart-queue.ts`, `lib/gallery.ts`, `components/card-panel.tsx` | G5 | yes | |
| **G10** past months | **done**: the page, the page of the card, and "Modelo" in the element's menu (`home.md`, "Editar") | nothing | `lib/number-model.ts`, `lib/chart-model.ts`, `components/edit-grid.tsx` | G3b | yes | |
| **G15** a chart seen before it is added | **built in code, not verified**: `home.md`, "Editar", "Preview of a chart" | the runs of its tests, and the review | `components/chart-preview-panel.tsx`, `components/chart-drawing.tsx`, `components/gallery.tsx` | G5, G8 | yes | |

## Order

- **D-4 (a), formulas first:** G3b, G4, G5, G6, the rest of G7, G8, G9, G10. About 12 hours.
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
