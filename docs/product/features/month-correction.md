# Correcting the month of a purchase's withheld tax (backlog #172)

**Status:** slices 1 and 2 built (2026-12-30), for the big release; slices 3 to 5 built (2027-01-01), behind the two switches of the guides (#155), off: the screen of slice 5 shows only with both on; no new question for the owner · **Track:** Full (money) · **Modules:** frontend (`finance`), then `finance` · **Company kinds:** grain merchant (a farm withholds nothing) · **Input:** user, 2026-12-29 (FIS-14, FIS-15, FIS-P4) · **Known as:** F7 in the guides' spec, which leaves it out ([What F7 will need](withholding-guides-history.md#what-f7-will-need)) · **Rules:** [Moves, Recompute](../../../backend/crates/finance/docs/withholdings.md#moves)

All names and figures here are invented. The Funrural is 1,63%.

## Problem

João's purchase of 28/11/2026 withheld R$ 163,00 in 11/2026. His note is of 02/12/2026, so the month is 12/2026, but the guide of November was already paid. The list says "Passa para 12/2026 … ainda não foi movida", as if it were late, and the purchase says nothing at all. The owner has a screen to correct it only inside the closing, only in a month that was closed and reopened.

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| The change would touch a paid guide | the amount stays where it is and the purchase shows why | FIS-14, "Concordo" |
| A screen | "Eu queria que houvesse uma tela pra isso, para que a correção seja fácil" | FIS-15 |
| Forcing a change that touches a paid guide | "Permitir", to "Manter para o dono, com motivo" against "Proibir sempre" | FIS-P4 |
| How far it goes | a guide of R$ 500,00 with R$ 200,00 paid can fall to R$ 200,00, never below what was paid | the rule of FIS-15; 2026-11-26 |
| An amount entering a paid month | opens a second guide; a paid guide doesn't change by itself | FIS-P3, FIS-23 |

**Readings taken:** the "tela" is the simulation that exists, "Simular" and then "Aplicar", put where the problem is seen (the purchase) and in every month that isn't closed. The month always comes from the note, so nobody types it: when the note has the wrong date, the note is what gets corrected. "Permitir" keeps the forced correction for the owner, with a reason, and FIS-15's limit still holds.

## What was built first and what waits

| Piece | When | Why |
|---|---|---|
| Why the amount stayed, on the purchase and on the list | built | the API already answered `competence_pending_reason` in both |
| Simulate and apply, in an open month and from the purchase | built | the route exists and, without `force`, never touches a paid guide |
| "Corrigir mesmo com guia paga" | built; shows after parts 4, 5, 8 and 10 of [#155](withholding-guides-history.md), with `GUIDE_REVERSAL_ACTIVE` and `SECOND_GUIDE_ACTIVE` on | today's forced mode rewrites the paid guide in place, which #155 ends (G-3, G-4); shown before, the screen would offer what is about to change. Until then `force` stays as it is: owner, API only |

## What the purchase and the list say

| Reason in the API | Mark | Sentence |
|---|---|---|
| `held_leaving_settled`, `emptying_settled_month` | Mantida no mês já pago | "O imposto desta compra continua em 11/2026, porque a guia desse mês já tinha pagamento. Pela nota, o mês seria 12/2026." |
| `held_entering_settled` | Não mudou de mês | "O imposto desta compra continua em 12/2026, porque a guia de 11/2026 já tinha pagamento. Pela nota, o mês seria 11/2026." |
| `held_installments` | Não mudou de mês | "O imposto desta compra continua em 11/2026, porque as parcelas da guia desse mês não deixam tirar o valor. Acerte as parcelas e simule de novo." |
| `held_period_closed` | Mês fechado | "O imposto desta compra continua em 11/2026, porque um dos dois meses, 11/2026 ou 12/2026, está fechado. O dono precisa reabrir o mês e simular a mudança." |
| `awaiting_recompute` | Passa para 12/2026 | "Pela nota, o mês é 12/2026. Falta o dono confirmar a mudança." |
| any other | Passa para 12/2026 | today's text |
| a purchase undone, guide paid | Compra desfeita | "Esta compra foi desfeita, mas a guia de 11/2026 já foi paga, então o valor continua no mês. Confira com o contador." It no longer names a "recálculo forçado" that no screen has |

Built with every sentence, the reopened month and who can't read the months included, in the table of [purchase.md](../../../frontend/docs/design/screens/finance/purchase.md) ("Why the tax stayed in a month").

## User stories

- **US-1** As the finance clerk, I want the purchase to say why its tax stayed in a month, so that I don't look for a mistake that isn't there.
- **US-2** As the owner, I want to correct the month from the purchase itself, seeing the guides before and after, so that I don't have to close and reopen a month.
- **US-3** As the owner, I want to correct it even when the guide was partly paid, with a reason, so that the accountant's answer can be followed.

## Acceptance criteria

The guide of 11/2026 has João's R$ 163,00 and Ana's R$ 326,00: R$ 489,00. The guide of 12/2026 has R$ 326,00.

### Now: the reason, and correcting without touching a paid guide

- **AC-1** Given any purchase with a tax withheld, then its page shows "Mês do imposto: 11/2026" and, when another month waits, the mark and the sentence of the table. The list shows the same two.
- **AC-2** Given the link of the purchase to "Impostos retidos", then it opens the month where the tax is. Today it opens the month of the purchase's date, where the purchase may not be.
- **AC-3** Given nothing paid now in the two months and the purchase still waiting (the payment was undone, the parcelas were put right, or it is from before months moved by themselves), when the owner clicks "Simular a mudança" on João's purchase, then only that purchase is simulated and nothing is saved: 11/2026 goes from R$ 489,00 to R$ 326,00 and 12/2026 from R$ 326,00 to R$ 489,00. "Aplicar a mudança" asks once and applies exactly that.
- **AC-4** Given R$ 0,01 or more paid on 11/2026, then the simulation shows it under "Guias que não serão alteradas", "Guia já paga (R$ 0,01). Não é alterada.", and there is nothing to apply.
- **AC-5** Given that payment was undone afterwards, then the mark is still there, as today, and the simulation offers the change of AC-3.
- **AC-6** Given 11/2026 open and never closed, then its page in "Fechamento" shows "Funrural deste mês" as a reopened one does, with "Use quando o imposto de uma compra ficou no mês errado. Simule para ver o que mudaria nas guias. Nada é alterado antes de você confirmar." A closed month doesn't show it: the owner reopens it first, as today.
- **AC-7** Given a purchase or a payment saved between the simulation and "Aplicar", then 409 `recompute_plan_changed`, the text that exists, and nothing changes.
- **AC-8** Given someone who isn't the owner, on a purchase with a mark, then he reads the reason and "Só o dono pode corrigir o mês do imposto.", with no button; the API answers 403.

### Shows once the guides' switches are on: "Corrigir mesmo com guia paga"

- **AC-9** Given R$ 200,00 paid on 11/2026, when the owner simulates João's purchase and writes a reason, then it shows each guide apart: 11/2026 with original R$ 489,00, "Estornado" R$ 163,00, paid R$ 200,00 and R$ 126,00 to pay; 12/2026 grows to R$ 489,00. Applying writes that.
- **AC-10** Given the same guide and Ana's R$ 326,00, then it stays: "R$ 326,00 não cabem no que falta pagar desta guia (R$ 289,00). A guia não muda. Confira com o contador." An amount moves whole or not at all.
- **AC-11** Given 11/2026 paid in full, then nothing leaves it, with or without a reason: "Esta guia já foi paga inteira. O imposto fica nela. Confira com o contador." No credit and no offset is created.
- **AC-12** Given Bia's R$ 97,80, also in 12/2026, whose note is of 11/2026, a month already paid, then forcing it opens "Funrural retido em 11/2026 (guia 2)" with R$ 97,80, due 18/12/2026, which may be born "Vencida"; the paid guide isn't touched, and 12/2026 loses the amount by a reversal.
- **AC-13** Given no reason, then 422 `invalid` on `note`, "Informe o motivo para mover meses já pagos.". A closed month refuses even with a reason (`held_period_closed`).

### In every case

- **AC-14** Only the owner simulates and applies; never a key, nor the assistant, not even the owner's. Who has `purchase:read` reads the reason. A purchase of another company is 404 and no month of another company is read.
- **AC-15** Each application has its audit record, as today (`finance.purchase_withholding.recompute_competence`): the purchases, the guides before and after, who, and the forced one's reason as a personal field. The guide's reversal says only "Retenção saiu do mês: compra mudou de competência".

## What exists, and what an older version does

Slices 1 and 2 store nothing new and have no migration; purchases that wait today only gain the right sentence, and none moves until the owner applies. Slices 3 to 5 write only what #155 writes (the reversal `withholding_left_month` and the second guide), which its release 2 already reads: they go live only after its two switches are on, so they need no reading release of their own. The one thing new is a guide with a payment and a reversal by the owner's move: the older version already reads what was paid, what was reversed and what is left of each guide, whatever came first. This feature replaces no database check or index. #155 does: its part 4 must replace `offsets_reason_code_check` to accept that reason code, and no approval of the owner for it was found on 2026-12-30; the index of its part 10 he approved (G-5).

## Notes for the Architect

- Slice 2 reuses `FunruralRecompute`: with one purchase it skips the company-wide simulation and sends that id in `purchase_ids`, so the limit of 5.000 purchases (`recompute_too_large`) never stops the correction of one.
- Slice 3 answers one line per guide: today's simulation has one per tax and month. What fits is decided per guide, all or nothing (user, 2026-11-27).
- Docs with slice 1: `withholdings.md`, Recompute, still says that the forced mode "is open with the user": FIS-P4 answered it. The screens `withholdings.md` (Q-W3), `purchase.md` and `period-close-month.md` change with slices 1 and 2.

## Slices

| # | What goes live (at most a day each) | Module | Depends on |
|---|---|---|---|
| 1 | The month and the reason, on the purchase and on the list (AC-1, AC-2) | frontend | nothing |
| 2 | Simulate and apply from the purchase and in an open month (AC-3 to AC-8) | frontend | 1 |
| 3 | Built: the forced simulation, guide by guide (AC-9 to AC-13, reading) | `finance` | #155, parts 4, 5, 8 and 10 |
| 4 | Built: the forced application (AC-9 to AC-15, writing) | `finance` | 3 |
| 5 | Built: "Corrigir mesmo com guia paga", with the reason (AC-9 to AC-15, screen); shows only when the API answers `guides` | frontend | 4; both switches on to be seen |

**Out of scope:** typing a month by hand; crediting or offsetting a guide paid too much (accountant, C-2 of #155); how a second guide of an overdue month is paid (C-1); moving by itself into a paid month (Q-1 of #155, still with the owner).
