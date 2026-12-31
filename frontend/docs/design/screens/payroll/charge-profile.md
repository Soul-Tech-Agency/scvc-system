# Encargos do empregador (perfil por companhia)

**Route:** `/folha/configuracoes` (first tab of the `SectionNav` "Configurações da folha": "Encargos do empregador", "Rubricas") · **Layout:** App · **Users:** the owner (decides the rates with the accountant), the manager with Folha · **Permission to open:** owner or `payroll:read`; "Nova vigência", "Editar" and "Marcar como confirmado" need `payroll:update` · **Company kinds:** farm and grain merchant · Desktop first, works at 360 px

Feature: `payroll.md` AC-1, AC-2, AC-3, AC-24. Frame, permissions, badges: `overview.md`. Patterns: 6.3, 6.4, 6.5, 6.6, 7.3, 7.5, 8, 9.

## Purpose

Show the rates this company's employer charges use, month by month, and let the owner keep them right. The system does not calculate payroll: the profile only feeds the **estimate** of the charges (`charges.md`), the provisions (`provisions.md`) and the cost. Each version has a validity (from a month, until the month before the next), the one in effect on a competência applies to that competência, and a new version never changes a past competência (AC-3).

The seed (AC-2) arrives as the first version of the company, flagged **"Confirme com o contador"** until someone marks it confirmed. Farm: individual rural producer, FPAS 604, INSS 0%, RAT 0%, terceiros 2,7% (2,5 + 0,2), FGTS 8%, INSS patronal substituído pelo Funrural. Grain merchant: Lucro Real, FPAS 515 (a confirmar), INSS 20%, RAT e FAP (a confirmar pelo CNAE), terceiros 5,8% (a confirmar), FGTS 8%.

## Layout

```
Folha                                      [ Nova vigência ]
Configurações da folha:  [Encargos do empregador]  Rubricas
----------------------------------------------------------------
(!) Estes valores ainda não foram confirmados pelo contador.     <- Alert warning, only while any version in effect is unconfirmed
    [ Marcar como confirmado ]

Em vigor em 11/2026 (desde 01/2026)   [Em vigor] [Confirme com o contador]
+--------------------------------------------------------------+
| Tipo de empregador     Produtor rural pessoa física          |
| Regime tributário      Pessoa física (produtor rural)        |
| FPAS                   604                                   |
| INSS patronal          0,00%   Substituído pelo Funrural     |
| RAT                    0,00%                                 |
| Fator FAP              1,0000                                |
| RAT ajustado (RAT × FAP)  0,00%                              |
| Terceiros              2,70%                                 |
|     Salário-educação   2,50%                                 |
|     INCRA              0,20%                                 |
| FGTS                   8,00%                                 |
+--------------------------------------------------------------+
                          [ Editar ]  (only while not confirmed)

Histórico de vigências
| Vigência              INSS   RAT×FAP  Terceiros  FGTS  Situação                 | 
| 01/2026 em diante     0,00%  0,00%    2,70%      8,00% [Em vigor][Confirmar..]  |
Note: dates are months; "Mudar uma taxa não altera folhas já lançadas."
```

Phone (360 px): the "Em vigor" block is a `dl` of label/value rows full width; the history is a list of cards (vigência as the title, the four rates in a 2-column grid, badges under). "Nova vigência" goes under the title, full width, 44 px.

## Components

`PageHeader`, `SectionNav`, `Alert` (warning, info), `Card`-less sections (`h2` each, borders only), `dl` of `LabeledValue`, `ChargeBreakdown` (read), `DataTable`-less small `Table` (the history has few rows, no sort), `Badge` (`ProfileBadge`, overview 5), `Dialog` (new vigência / edit, a long form: `Dialog` with `max-h` and scroll, it is the one case of a dialog above 4 fields, because it is one task over one record and the alternative is a page with one block; on phones a full-screen `Sheet`), `Field*`, `Select`, `PercentInput` (4 decimal places for FAP: see fields), `Switch` is **not** used (a `Checkbox`, inside a form with Save, 5.1), `MonthInput`, `ConfirmDialog`, `Empty`, `Skeleton`.

## "Em vigor" block and the competência selector

The block shows the version in effect on the **competência chosen** (`CompetenceSelect` in the header of the block, default the current month): "Em vigor em 11/2026 (desde 01/2026)". Choosing an older month shows the older version ("Vigente em 03/2026: 01/2025 a 12/2025"), badge "Encerrada". It is how the owner answers "which rate did October use?". A month with no version at all (before the first): `Alert` info "Nenhum perfil vale em 03/2024. A primeira vigência começa em 01/2026."

A RAT of 0% says "Não preenchido" beside it: the accountant types it, the system never invents it (user, 2026-12-29).

`RAT ajustado (RAT × FAP)` is **derived** (shown, never typed): RAT × FAP, to 4 decimals ("1,2000% × 0,9000 = 1,0800%" in the helper).

## Fields (the form of "Nova vigência" and "Editar")

| Label | Control | Required | Default | Helper | Messages | API |
|---|---|---|---|---|---|---|
| Vale a partir de | `MonthInput` (7.5), the first day of the month | yes (new) | the next month after the last version's start; in "Editar" read-only | "A vigência anterior termina no mês anterior a este." | "Informe o mês." · "Escolha um mês depois de {mm/aaaa}, o início da vigência atual." (must be later than the latest start; a start earlier than an existing version is refused: see Q-PF8 default) | `valid_from` |
| Tipo de empregador | `RadioGroup` of 2 cards: "Produtor rural pessoa física" · "Empresa" | yes | the current version's | "Define quais contribuições o empregador paga na folha." | "Escolha o tipo de empregador." | `employer_type` (`rural_individual`, `company`) |
| Regime tributário | `Select`: Lucro Real · Lucro Presumido · Simples Nacional · Pessoa física (produtor rural) | yes | the current version's | — | "Escolha o regime." | `tax_regime` |
| FPAS | `Input` digits, 3 characters | yes | current | "Código do FPAS que o contador usa (604, 515…)." | "Informe o FPAS com 3 números." | `fpas` |
| INSS patronal | `PercentInput` (2 decimals) | yes | current | "0% quando o INSS patronal é substituído por uma contribuição sobre a receita." | "Informe o percentual." · "Informe um valor de 0 a 100." | `employer_inss_rate` |
| INSS patronal substituído por contribuição sobre a receita (Funrural) | `Checkbox` | no | current | "Marque para o produtor rural pessoa física: o INSS patronal da folha é 0% e o Funrural é pago na venda da safra." | — | `inss_replaced_by_revenue` |
| RAT | `PercentInput` (2 decimals) | yes | current | "Alíquota do RAT pelo CNAE." | as above | `rat_rate` |
| Fator FAP | `DecimalInput` (4 decimals, 0,5000 to 2,0000) | yes | "1,0000" | "Fator Acidentário de Prevenção. Multiplica o RAT." | "Informe o FAP." · "Informe um valor de 0,5000 a 2,0000." | `fap_factor` |
| Terceiros | a table of lines "Entidade" (`Input`, ex.: "Salário-educação") + `PercentInput`, "Adicionar entidade", "Remover" per line; under it the **sum** "Total de terceiros: 2,70%" (derived, `aria-live` polite) | at least one line; every line needs a name and a percent | current lines | "Some as entidades. O total é o que entra no cálculo." | "Informe o nome da entidade." · "Informe o percentual." · "Já existe uma entidade com esse nome." | `third_parties: [{name, rate}]`; total derived |
| FGTS | `PercentInput` | yes | "8,00" | — | as above | `fgts_rate` |
| Confirmado pelo contador | `Checkbox` "O contador já confirmou estes valores" | no | unchecked on a new version; the seed starts unchecked | "Enquanto não estiver marcado, os relatórios mostram o aviso “Confirme com o contador”." | — | `confirmed` |

Order in the form: Vale a partir de, Tipo de empregador, Regime, FPAS, then a `FieldSet` "Contribuições" (INSS patronal, Funrural checkbox, RAT, FAP, Terceiros, FGTS), then the checkbox. "Nova vigência" is prefilled from the version in effect on the last month so the owner changes only what changed.

## Actions

| Action | Who | What it does | Call (names the Architect confirms) |
|---|---|---|---|
| Nova vigência | `payroll:update` | `Dialog` above; on success toast "Perfil de encargos salvo." and the list reloads | `POST /payroll/charge-profiles` (`payroll_charge_profile_create`) |
| Editar | `payroll:update`, **only a version that is not confirmed** [Q-PF8 default] | same dialog, "Vale a partir de" read-only; the dialog shows first an `Alert` (info) "Esta mudança vale para {mm/aaaa} a {mm/aaaa} e muda a estimativa desses meses. As folhas lançadas não mudam." (the months are the ones the version covers) | `PATCH /payroll/charge-profiles/{id}` (`payroll_charge_profile_update`), with `version` |
| Marcar como confirmado | `payroll:update`, a version that is not confirmed | `ConfirmDialog` `simple`: title "Marcar a vigência de 01/2026 como confirmada?"; body "O contador confirmou estes valores. Depois disso eles não podem mais ser editados; para mudar, crie uma nova vigência." Buttons "Voltar" and "Marcar como confirmado". Toast "Vigência marcada como confirmada." | `POST /payroll/charge-profiles/{id}/confirm` |
| Ver histórico de alterações | audit readers | link to `/auditoria` filtered by this record | none |

A confirmed version has no "Editar": the card says "Para mudar uma taxa, crie uma nova vigência." (a quiet line, not a disabled button). The rule is the safe reading of "append-only" for facts and "effective-dated" for rates; Q-PF8 asks the Architect whether editing an unconfirmed (seeded) version in place is allowed or whether it also must be a new vigência.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the title, `Skeleton` of the block (10 lines) and 2 history rows |
| Empty (no version yet, which should not happen after the seed) | `Empty` icon `Percent`, title "Nenhum perfil de encargos", text "Cadastre as taxas do empregador para estimar os encargos.", button "Nova vigência" (`payroll:update`) |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Read-only (`payroll:read` only) | no buttons; same blocks |
| Saving | the dialog button "Salvando…" |
| 422 `invalid` on a field | under the field, focus moves to it |
| 422 `overlapping_validity` | `Alert` in the dialog, "Já existe uma vigência a partir deste mês. Escolha um mês depois de {mm/aaaa}." |
| 409 `conflict` | the `Alert` of 9 with "Atualizar" |
| Unconfirmed version in effect | the `Alert` (warning) at the top, once; every report that uses an unconfirmed rate shows the small badge "Confirme com o contador" in its figures' header (AC-2) |

## Responsive and accessibility

- The `dl` is a two-column grid from 768 px, one column below. The history `Table` becomes cards below 768 px.
- The terceiros lines are a `fieldset` named "Terceiros" with rows of two inputs; "Adicionar entidade" returns focus to the new line's name; removing a line returns focus to the previous line or to the add button; the sum is a polite status.
- Percentages are always written with the % sign and the decimal comma; the badge text carries the confirmation state.

## Acceptance criteria covered

AC-1 (all the fields, with the Funrural replacement), AC-2 (seed visible, flagged, editable, confirmable), AC-3 (the vigência selector and the "Mudar uma taxa não altera folhas já lançadas" note), AC-24 (history link), AC-25/AC-26 indirectly (the same base under the two profiles is visible in `charges.md`).

## API needs

`GET /payroll/charge-profiles` (all versions, ordered) and `?competence=yyyy-mm` (the one in effect), the derived `rat_adjusted` and `third_parties_total`, `confirmed`, `confirmed_by`/`confirmed_at`, `valid_from`/`valid_to` (derived from the next version), the `version` for concurrency; error codes `overlapping_validity`, `profile_confirmed` (edit of a confirmed version). The seed per company kind on company creation (Architect).

## Open points

- **Q-PF8** (Architect): editing an unconfirmed version in place vs always a new vigência; default here: in place until confirmed, audited.
- The FPAS 515 terceiros breakdown (entities and rates) is not in the spec; the cerealista's seed shows one line "Terceiros (a confirmar)" 5,80% until the accountant gives the entities (the owner edits it).
