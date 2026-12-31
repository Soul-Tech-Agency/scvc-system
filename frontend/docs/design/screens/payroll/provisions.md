# Provisões (férias e 13º por funcionário)

**Route:** `/folha/provisoes` (`?competencia=yyyy-mm`, `?funcionario={id}` opens the statement) · **Layout:** App · **Users:** the owner, the manager with Folha, the accountant's contact · **Permission to open:** owner or `payroll:read` · **Company kinds:** farm and grain merchant · Desktop first, works at 360 px

Feature: `payroll.md` AC-15, AC-16, AC-17, AC-29. Frame: `overview.md`. Patterns: 6.1, 6.9, 7.1, 8, 9.

## Purpose

Show, for each employee, how much has been set aside for **vacation** (1/12 + 1/3) and for the **13th salary** (1/12), each **plus the employer charges** of the company's profile in effect (AC-15), and what the balance is at the end of a month. A run of type Férias or 13º **consumes** the balance when it is recorded (AC-16, AC-29), and the screen shows the consumption in the statement. Everything is derived from the runs and the profile (nothing is stored as a column), so correcting a run or reversing it changes the balance without any manual step.

## Layout

```
Provisões                                       Competência  < 10/2026 >   (balance at the end of the month)
Saldo no fim de 10/2026 · perfil de encargos de 01/2026 [Confirmar com o contador]

FiguresRow:  Férias R$ 9.120,40 · 13º R$ 4.210,00 · Total R$ 13.330,40 · Provisionado no mês R$ 1.640,22

[ (lupa) Buscar funcionário ]  [ Mostrar: Com saldo v ]
Funcionário     Férias (c/ encargos)  13º (c/ encargos)  Total        No mês        Situação
Ana Souza       R$ 2.120,10           R$ 980,00          R$ 3.100,10  +R$ 330,10
José Lima       R$ 0,00               R$ 612,50          R$ 612,50    +R$ 212,50    
Maria Souza     −R$ 120,00            R$ 700,00          R$ 580,00    +R$ 210,00    [Saldo negativo]
Total           R$ 9.120,40           R$ 4.210,00        R$ 13.330,40
```

Phone: blocks (name; "Férias", "13º", "Total" as rows; "Provisionado no mês"); "Ver extrato" as the whole block's link.

## Columns

| Column | Content | API |
|---|---|---|
| Funcionário | name; a terminated employee with a remaining balance stays with "Desligado" in `text-muted-foreground` | `employee_name` |
| Férias | balance of the vacation provision at the end of the competência, **with** the employer charges (one number; the split is in the statement) | `vacation_balance` |
| 13º | same for the 13th | `thirteenth_balance` |
| Total | sum | derived |
| No mês | provisioned in the competência (accrual minus consumption in that month), signed ("+" accrual, "−" net consumption) | `month_movement` |
| Situação | `Saldo negativo` badge when any balance is below zero | derived |

The "Mostrar" filter: "Com saldo" (default, balance ≠ 0), "Todos", "Saldo negativo". The competência is in the header. No pager (dozens of employees); sorted by name.

## Statement of one employee (`Sheet`)

Row click (or "Ver extrato"): a `Sheet` (right from 1024 px; full-screen below) titled "Provisões de {nome}", URL `?funcionario={id}`, with two small tables, **Férias** and **13º salário**, months in descending order up to the 12 last, "Ver anteriores" loads more:

```
Férias                                            Saldo R$ 2.120,10
Mês        Movimento                         Principal    Encargos    Saldo
10/2026    Provisão do mês (1/12 + 1/3)      +R$ 258,33   +R$ 71,77   R$ 2.120,10
09/2026    Provisão do mês                   +R$ 258,33   +R$ 71,77   R$ 1.790,00
08/2026    Consumo: folha de férias v1       −R$ 1.500,00 −R$ 200,00  R$ 1.459,90   Ver a folha
```

- **Principal** and **Encargos** are the two parts of each movement (the charges come from the profile in effect on that month, `charge-profile.md`); "Saldo" is the running balance.
- A consumption row says "Consumo: folha {tipo} de {mm/aaaa} (versão {n})" and links to `run.md` (AC-16, AC-29). A reversal of that run shows as the opposite movement "Estorno do consumo" (Q-PF10 default).
- A **negative balance** (more paid than provisioned, for example a new employee who took vacation) is shown in `text-destructive` with the minus sign and the badge "Saldo negativo"; the statement line says "Pago além do provisionado." No block.
- The statement shows the **reference** ("Como é calculado"): a `Collapsible` with "Férias: 1/12 do mês mais 1/3 de férias sobre isso, com os encargos do perfil. 13º: 1/12 do mês, com os encargos do perfil." (the base — salary or proventos of the run — is the Architect's call, Q-PF13; the screen states what the API states).

## Who is provisioned

Every employee of the latest monthly run of the competência (employees with a run line). An employee not in that month's run is not provisioned that month (no line). The terminated employee keeps the balance until it is consumed by the termination run (type Rescisão consumes both).

## Actions

None write here (provisions are derived). Links: "Ver a folha" from a consumption row; "Ver custo do funcionário" (→ `relatorios.md`); the sheet's "Baixar extrato" is **not** offered in v1 (exports follow the company export, AC-36).

| Call |
|---|
| `GET /payroll/provisions?competence=yyyy-mm&status=&search=` → `{ profile_id, totals, rows: [{ employee_id, employee_name, terminated, vacation_balance, thirteenth_balance, month_movement, negative }] }` · `GET /payroll/provisions/{employee_id}?months=12&before=` → the two statements (`entries: [{ competence, kind: accrual\|consumption\|reversal, principal, charges, balance, run_id }]`) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | header, figures, 6 rows |
| Empty (no run in the competência) | `Empty` icon `PiggyBank`, "Nenhuma provisão em {mm/aaaa}", "As provisões nascem da folha mensal do mês. Registre a folha para ver os saldos." + "Registrar folha" (`payroll:create`) |
| Empty, filtered | "Nada encontrado" + "Limpar filtros" |
| Error | `Alert` destructive + "Tentar de novo" |
| No permission | `ForbiddenState` |
| Unconfirmed profile | the badge "Confirmar com o contador" beside the profile line |

## Accessibility

Table `caption` "Saldo das provisões em {mm/aaaa}"; money with the minus sign and the word "saldo negativo" in the accessible name; the sheet is modal, titled with the employee, focus returns to the row; statement tables have captions "Extrato da provisão de férias" and "Extrato da provisão de 13º salário".

## Acceptance criteria covered

AC-15 (monthly accrual, balance per employee, charges included), AC-16 and AC-29 (consumption by a Férias or 13º run, visible in the statement), AC-17 (the provisions are a component of the cost, see `relatorios.md`).

## Open points

- Q-PF13 (Architect): the base of the accrual (base salary or the run's proventos) and rounding.
- Q-PF10 (Architect): reversal returns the consumed balance.
