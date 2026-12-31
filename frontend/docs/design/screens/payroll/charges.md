# Encargos: estimado × guias pagas

**Route:** `/folha/encargos` (`?competencia=yyyy-mm`) · **Layout:** App · **Users:** the owner, the manager with Folha, the clerk who pays the guides · **Permission to open:** owner, `payroll:read`, `payroll_summary:read` or `payroll_guide:manage`; "Registrar guia" needs `payroll_guide:manage` (the accountant, who sees nothing else of the payroll), or `payroll:create` with `title:read` · **Company kinds:** farm and grain merchant · Desktop first, works at 360 px

Feature: `payroll.md` AC-12, AC-13, AC-14, AC-17, AC-25, AC-26, AC-28, AC-38, AC-39. Frame: `overview.md`. Rates: `charge-profile.md`. Patterns: 6.3, 6.4, 6.9, 6.16, 6.17, 6.18, 7.1, 8, 9. Model: `finance/category-report.md`.

## Purpose

For one competência, show what the employer charges **should** cost (estimated from the run and the profile in effect, never stored, AC-12) next to what the **guides actually paid** (payables recorded in finance, AC-13), and flag a difference above R$ 1,00 (AC-14). **The guide always prevails for cost** (AC-14, AC-28): every report uses the guide's value where there is one and the estimate where the guide is still missing; the screen says which one each line uses.

R$ 1,00 absorbs the accountant's truncation (terceiros 409,04 computed vs 409,03 reported, AC-38). FGTS is estimated per employee and then summed (the accountant rounds per employee, AC-12): the screen shows that in the FGTS drill-down.

## Layout

```
Encargos                                 Competência  < 10/2026 >  (CompetenceSelect)
Estimativa pela folha mensal de 10/2026 (versão 2) e pelo perfil de 01/2026   [Confirme com o contador]

Guia           Estimado        Guia paga       Diferença     Situação                  Custo usado
FGTS           R$ 1.211,94     R$ 1.211,94     R$ 0,00       [Confere]                 Guia
Previdência    R$   409,03     R$   442,12     +R$ 33,09     [Diverge]                 Guia
  INSS patronal    R$ 0,00
  RAT × FAP        R$ 0,00
  Terceiros (2,70%) R$ 409,03
Total          R$ 1.620,97     R$ 1.654,06     +R$ 33,09
               [ Registrar guia ]

Guias do mês
Guia                      Vencimento  Valor        Situação da conta   Arquivo       
FGTS Digital 10/2026      20/11/2026  R$ 1.211,94  [Em aberto]         guia-fgts.pdf   Ver a conta
DARF DCTFWeb 10/2026      20/11/2026  R$ 442,12    [Em aberto]         darf.pdf        Ver a conta
```

The groups of the table follow the **guides**, not the charges, because that is what is paid: the FGTS guide (FGTS Digital) is compared with the estimated FGTS; the previdenciário guide (DARF of the DCTFWeb) is compared with the sum of the estimated INSS patronal + RAT × FAP + terceiros. The row "Previdência" expands (a `Collapsible` row, closed by default) to show its three components. **Q-PF6** asks the owner what the accountant's previdenciário guide contains, because the real DARF may also include the INSS withheld from the employees; until the answer, the screen compares the employer part only and the Diferença can show the withheld INSS as a divergence (the line under the table says "A guia previdenciária pode incluir o INSS descontado dos funcionários.").

Phone (360 px): each guide group is a block (title, "Estimado", "Guia paga", "Diferença" and the badge as `dl` rows), the components inside an expandable `details`; the guides list is cards; "Registrar guia" is full width, 44 px.

## Components

`PageHeader`, `CompetenceSelect`, `Table` (small, no pager), `Collapsible` rows, `Badge` (`DivergenceBadge`, `ProfileBadge`, finance status of 6.9), `PayrollMoney`, `Alert`, `Dialog` (registrar guia), `FileInput` (the guide file), `CategorySelect`, `PartnerCombobox`, `MoneyInput`, `DateInput`, `Empty`, `Skeleton`.

## Header lines

- "Estimativa pela folha {tipo} de {mm/aaaa} (versão {n}) e pelo perfil de {mm/aaaa}." — it names the run version and the profile version used, with links to `run.md` and `charge-profile.md`. When more than one run is recorded for the competência (monthly + férias, for instance) the estimate sums the **latest version of each**, and the line says "Estimativa pelas {n} folhas de {mm/aaaa}." with the list in a `Popover`.
- The badge "Confirme com o contador" when the profile version used is not confirmed (AC-2).
- No run for the competência: `Alert` info "Não há folha registrada em {mm/aaaa}. Registre a folha para estimar os encargos." with "Registrar folha"; guides recorded for that month are still listed.

## The table

| Column | Content | Alignment | API |
|---|---|---|---|
| Guia | "FGTS" · "Previdência (INSS patronal, RAT e terceiros)" | left | `group` |
| Estimado | derived from the run and profile, to the cent on the group total (AC-38); FGTS is the sum of the per-employee estimates | right | `estimated` |
| Guia paga | the sum of the guides recorded for the group and competência (the guide's value, regardless of whether the payable is paid yet — it is the value of the guide); "—" when none | right | `actual` |
| Diferença | guia − estimado, signed ("+R$ 33,09", "−R$ 4,00" with the minus sign, 7.1), "—" when no guide | right | `difference` |
| Situação | `DivergenceBadge`: **Confere** (|difference| ≤ R$ 1,00), **Diverge** (> R$ 1,00, with the difference written beside), **Guia pendente** (no guide yet) | left | `status` |
| Custo usado | "Guia" or "Estimativa" (plain text with a tooltip-free help line: "Os relatórios usam o valor da guia quando há guia; senão, a estimativa.") | left | `cost_basis` |

The total row sums the columns and has its own badge. This screen shows its own `Alert` (`warning`, `role="status"`, 6.16) above the table when any group diverges: "A guia de {Previdência} está R$ 33,09 acima do estimado. Os relatórios usam o valor da guia." (once, names each group).

**FGTS detail.** The row "FGTS" expands to the per-employee estimate: Funcionário, Base FGTS, FGTS estimado (rate in effect × the employee's FGTS base, rounded **per employee**, AC-12), FGTS do contador (the value the accountant reported for the employee) and Diferença. The sum of the estimated column is the group's "Estimado". The per-employee difference with the accountant's value is informative and does not enter the group's Situação, which compares only with the guide. (This drill-down shows individual values and needs `payroll:read` like the rest of the screen.)

## Registrar guia (as built, FOL F13, user 2026-12-29)

This section rules over the next one, which is the first plan. The dialog doesn't create a payable: it links bills that already exist (`GET /payroll/guides/payables`).

- **Registrar guia**, under the guides; **Editar** and **Remover** (with a confirmation) on each guide of "Guias do mês".
- Fields: "Guia" (FGTS Digital, DARF DCTFWeb, DARF IRRF, Outra guia; fixed after saving), "É a guia do 13º" (only a DARF of December), "Contas a pagar desta guia" (one or more, with payee, due date and value), "Códigos de receita" (code and value, typed as on the guide; nothing is suggested) and "Cadastrar código de receita" (code, description, what it pays).
- **No bill to link.** Whoever has `title:read`, `payroll:read` and `title:create` reads "Nenhuma conta a pagar para vincular. Lance a guia em Contas a pagar, numa categoria de folha, e volte aqui." Without `title:create` the person can't record it. Without one of the other two, the server offers only the bills of a payee with a CNPJ, so the guide may already be recorded. Either way the person reads "Nenhuma conta a pagar para vincular. Peça a quem lança contas que ponha a guia em Contas a pagar, numa categoria de folha, com um favorecido que tenha CNPJ.", and doesn't record it twice. When other bills are listed, who doesn't get every bill also reads, below them, "A guia não está na lista? Peça a quem lança contas que a ponha em Contas a pagar, numa categoria de folha, com um favorecido que tenha CNPJ."
- An edit keeps the Funrural bills linked to the guide; linking a new one isn't offered here. The Funrural and other-tax codes never enter the personnel cost.
- The alert and the badge "Diverge" appear only above R$ 1,00.

## Registrar guia (a conta a pagar)

Button "Registrar guia" (`payroll:create` and `title:create`; otherwise hidden) opens a `Dialog` ("Registrar guia", 7 fields, one task):

| Label | Control | Required | Default | Messages | API |
|---|---|---|---|---|---|
| Guia | `Select`: FGTS Digital · DARF previdenciário (DCTFWeb) | yes | the group not yet recorded for this competência | "Escolha a guia." | `guide_kind` |
| Competência | `MonthInput`, read-only here (the screen's competência; to change, change the screen's) | yes | the screen's | — | `competence` |
| Valor da guia | `MoneyInput` | yes | empty | "Informe o valor da guia." | `amount` |
| Vencimento | `DateInput` (7.5) | yes | the 20th of the next month (an assumption; the field is editable, the date is the accountant's) | "Informe o vencimento." | `due_on` |
| Categoria | `CategorySelect` (despesa), the company's payroll category | yes | the one used in the last guide | "Escolha a categoria." | `category_id` |
| Favorecido | `PartnerCombobox` (optional) | no | empty | — | `payee_id` |
| Arquivo da guia | `FileInput` single (PDF/image, document-attachments limits) | no, recommended | — | "Use um arquivo PDF ou uma foto." | the attachment |

On success the guide exists as a **conta a pagar** linked to this company + competência (AC-13), toast "Guia registrada." with the action "Ver a conta"; the table and the guides list update. The conta follows the finance screens (`finance/title.md`) for payment, due date, and settlement; the document of the account follows the Folha permission (AC-39). A second guide of the same kind and competência is allowed (a complementary guide): the group's "Guia paga" sums them, and the list shows both.

**Guides list.** Columns: Guia (kind and competência), Vencimento, Valor, Situação da conta (the finance badge: Em aberto, Parcial, Paga, Vencida; 6.9), Arquivo (opens the viewer of 6.18, only with `payroll:read`), "Ver a conta" (link to `/financeiro/contas-a-pagar/{title_id}` with `title:read`). A canceled guide stays in the list, shown in `text-muted-foreground` with the word "Cancelada", and is **not** counted in "Guia paga".

## Actions and calls

| Action | Call |
|---|---|
| Open, change competência | `GET /payroll/charges?competence=yyyy-mm` → `{ run_ids, profile_id, groups: [{ group, estimated, actual, difference, status, cost_basis, components: [..] }], guides: [{ title_id, kind, due_on, amount, title_status, document_id, canceled }], fgts_detail: [..] }` (everything derived; nothing stored) |
| Registrar guia | `POST /payroll/guides` (`payroll_guide_create`) — creates the payable in `finance` and links it; the Architect may expose it as the finance create with a `payroll_competence` field instead |

## States and texts

| State | What the user sees |
|---|---|
| Loading | header, 3 skeleton rows |
| Empty (no run and no guide) | `Empty` icon `Receipt`, "Nada para mostrar em {mm/aaaa}", "Registre a folha do mês para ver a estimativa dos encargos e depois registre as guias para compará-las." + "Registrar folha" |
| Error | `Alert` destructive + "Tentar de novo" |
| No permission | `ForbiddenState` |
| 422 `invalid` in the dialog | under the field |
| 404 `not_found` on category or partner | `Alert` in the dialog with the API's message, pickers reload (9) |
| Saving | "Registrando…" |

## Accessibility

Table `caption` "Encargos estimados e guias pagas de {mm/aaaa}"; the difference has a sign and a word ("a mais", "a menos") in the accessible name ("Diferença: R$ 33,09 a mais"); the badges carry text; expanding rows are buttons with `aria-expanded`; the dialog follows 6.4.

## Acceptance criteria covered

AC-12 (estimated, derived, FGTS per employee), AC-13 (guides as payables linked to company + competência with the file), AC-14 and AC-28 (divergence above R$ 1,00, the guide prevails, "Custo usado"), AC-25/AC-26 (the estimate under the farm's and the grain merchant's profile, e.g. terceiros 409,03; INSS 3.029,94 on 15.149,70), AC-38 (R$ 1,00 tolerance), AC-39.

## Open points

- **Q-PF6** (owner): what each guide contains (see above).
- The default due date (20th of the next month) is an assumption only; the accountant's guide date is typed.
