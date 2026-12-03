# Aviso da balança no sistema (banners e contador do menu)

**Route:** none. Two banners in the shell's banner slot (3.4) and a counter on the sidebar entry "Para revisar" · **Layout:** App · **Users:** the people who can correct tickets: the clerk and the owner (decide); a user with only `ticket:read` (the scale operator) does **not** see the banners (decided 2026-12-03), and the farm-side roles never (a farm has no scale) · **Permission to see the banners:** owner or `ticket:update`; the sidebar counter and the review page stay readable with `ticket:read` · **Company kind:** grain merchant only

Rules: `docs/product/features/scale-app.md` (AC-67, AC-68, AC-85), `docs/adr/0008-ticket-removed-at-scale.md` (§8 and §R6: `GET /scale-reviews/summary`). Patterns: `design-system.md` 3.2 (sidebar), 3.4 (banner slot), 6.8, 8. Destination: `scale-review.md`.

## Purpose

While something waits for a person, everyone who can correct tickets (owner or `ticket:update`) sees it on every screen, in the words of the business, with one way in. It disappears by itself when nothing waits. It is information with one action, never a modal and never dismissible: a pending deletion is a stock that may be wrong.

## The summary

`GET /scale-reviews/summary` (`ticket:read`) answers `{ removals, changes, reasons_pending }`:

| Field | Counts |
|---|---|
| `removals` | tickets deleted at the scale that wait in "Exclusões" |
| `changes` | tickets changed at the scale that wait in "Alterações" |
| `reasons_pending` | tickets deleted at the scale, in any state, without a reason ("Motivo pendente") |

The shell asks for it when the App layout loads (grain merchant companies only, and only for the owner or `ticket:update`: a read-only user makes no summary call for the banners; the sidebar counter, for `ticket:read`, asks for the same summary), when the window gets focus, every 60 seconds while the window is visible, and after any decision or reason saved on the review screen. A failed read draws nothing (no error banner: the warning is an extra, and the connection banner already covers a lost line).

## The two banners

Both are `Alert` **without** `role="status"` (an exception to 3.4, because their counts change while the page is open and a live region would announce each change; they are plain regions read in page order) in the slot of 3.4, full width, in the catalog order after the certificate banner (4 and 5). Neither can be dismissed. Each has one action, an `outline` `sm` `Button` at the right of the text on desktop and under it, full width at 44 px, on phones.

**Banner 4, "Balança: para revisar"** (`warning`, icon `TriangleAlert`). Shown when `removals` or `changes` is above 0. One sentence per nonzero count, stacked, `text-sm` (`text-base` below 640 px):

| Count | Text |
|---|---|
| `removals` = 1 | "Há 1 exclusão da balança para revisar." |
| `removals` > 1 | "Há {n} exclusões da balança para revisar." |
| `changes` = 1 | "Há 1 alteração da balança para revisar." |
| `changes` > 1 | "Há {n} alterações da balança para revisar." |

Action "Revisar": goes to `/balanca/revisao?aba=exclusoes` when `removals` > 0, else `?aba=alteracoes`. The other tab is one click away there, with its count.

**Banner 5, "Sem motivo"** (`info`, icon `Info`). Shown when `reasons_pending` is above 0. Text: "Há 1 ticket excluído na balança sem motivo." or "Há {n} tickets excluídos na balança sem motivo." Action "Informar motivo": goes to `/balanca/revisao?aba=exclusoes&mostrar=sem-motivo`. It is `info`, not `warning`: a missing reason changes nothing in the stock, and two orange banners would make the first one easier to ignore.

Both banners are hidden on `/balanca/revisao` (the page has the same numbers in its tabs and its "Mostrar" control). On every other page of the App layout they show, in the order of 3.4.

A member with `ticket:read` but not `ticket:update` sees no banner (user decision, 2026-12-03); the review page opens read-only from the sidebar entry.

```
+----------------------------------------------------------------------------------+
| (!) Há 3 exclusões da balança para revisar.                         [ Revisar ]  |
|     Há 1 alteração da balança para revisar.                                     |
| (i) Há 2 tickets excluídos na balança sem motivo.            [ Informar motivo ] |
+----------------------------------------------------------------------------------+
```

Phone (360 px):

```
+--------------------------------+
| (!) Há 3 exclusões da balança  |
|     para revisar.              |
|     Há 1 alteração da balança  |
|     para revisar.              |
|     [      Revisar           ] |
+--------------------------------+
| (i) Há 2 tickets excluídos na  |
|     balança sem motivo.        |
|     [   Informar motivo      ] |
+--------------------------------+
```

## The sidebar counter

The entry "Para revisar" of the group Balança (`navigation.md`: `/balanca/revisao`, icon `ListChecks`, visible with `ticket:read`) carries an `outline` `Badge` at the right with `removals + changes` while it is above 0 (99 at most, "99+" above). The hidden text after the entry's name is "{n} para revisar". The count of reasons is not in the entry (it is not a review). On the collapsed rail the badge becomes a small dot with the entry's hidden text.

## Components

`AppBanner` (the shell's, 3.4), `Alert` (`warning`, `info`), `Button` (`outline`, `sm`), `Badge` (outline, the counter), `SidebarMenuBadge`, `useCan('ticket:read')`, a query for the summary (`useScaleReviewSummary`, shared in `features/weighing`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Revisar, Ver | goes to the review screen on the tab of the first nonzero count | none |
| Informar motivo | goes to the "Sem motivo" view | none |
| (background) | reads the summary | `GET /scale-reviews/summary` (`weighing_scale_review_summary`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | nothing; the slot takes no space until the answer arrives |
| All zero | nothing |
| Some count above 0 | the banners above, in order |
| Error or offline | nothing from this banner; the connection banner (3.4) says the connection is lost |
| No `ticket:update` (read-only) | no banner; the query for the banners is not made |
| Farm company | nothing; the query is not made |
| Counts change while the page is open | the text updates in place, with no announcement and no animation |

## Responsive

As in the wireframes. The two banners are never taller than the text needs; the button wraps under the text below 640 px.

## Accessibility

- Neither banner is a live region (no `role="status"`, no `aria-live`), so a change of the count after a refetch is never announced. The person reads it in the page's order (it sits right after the header, with the `aria-label` "Avisos da balança" on the group). The review page announces what the person did.
- The icon is decoration; the first word of the text is "Há". The action's name is its words ("Revisar", "Informar motivo"), and tabbing reaches it right after the header.
- The banner's colors: `warning` and `info` have the contrast of the tokens (`tokens-color.md`) with the icon and the words as signals; nothing is only color.
- The counter badge has the hidden text; the dot of the collapsed rail has it too.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-67 (the warning for those who can correct tickets, by the user's decision of 2026-12-03, narrowing "everyone with `ticket:read`"; "Há {n} exclusões da balança para revisar." and "Há {n} alterações da balança para revisar."; the button "Revisar"; a counter on the menu; it goes away when empty) | banner 4, the counter |
| AC-85 ("Há {n} tickets excluídos na balança sem motivo." with "Informar motivo") | banner 5 |
| AC-68 (visible with `ticket:read`) | Permission |

## Open points

- AC-67 proposed a banner "on the ticket list and the home screen" plus a counter on the menu; the design puts it in the shell's slot, so it shows on every screen (the user asked for "on-screen warning in the app shell"). The user decided (2026-12-03): top banners on every screen, but only for users who can correct tickets (owner or `ticket:update`).
- Two banners instead of one: the pattern of 3.4 allows one action per banner, and "Revisar" and "Informar motivo" lead to different views.
- The 60-second refresh is the resolver's own pace (it runs every minute); the Architect may offer a lighter signal later.
