# Funcionário PJ e salário lançado (formulário e meses lançados)

**Routes:** `/funcionarios/novo` (register, steps) · `/funcionarios/{id}/editar` (edit) · `/funcionarios/{id}` (section "Salário lançado") · **Layout:** App · **Users:** the owner and the manager (gestor) · **Permission:** as `employee-form.md` and `employee.md`; the salary fields and the launched-months section also need `employee_payment:read` (Q-D1, decided: 1.5) · **Company kinds:** farm and grain merchant · Desktop first, works at 360 px

This spec **extends** `employee-form.md` and `employee.md`; it does not replace them. Where it says "changes", the frontend developer applies it on top of those files, and the designer folds it into them at integration. Feature: `docs/product/features/employees.md`, "PJ kind and the scheduled salary" (AC-17 to AC-27) and `employee-pay.md` (AC-13 to AC-17). Patterns: `design-system.md` 6.3, 6.6, 6.9, 6.20, 7.1, 7.4, 7.6, 9.

**Reference month (user decision 2026-11-05).** Every month named in this screen is the month **worked** (`reference_month`); the due date falls in the next month (due 07/11 pays 10/2026). The table column "Mês" shows the month worked, "Vencimento" the date. The frontend shows the API's `reference_month`, never computes it from the due date.

**Write permission (user decision 2026-11-05).** Salary writes need `employee_payment:read` **and** `employee_payment:create`; seeing needs `read`. A member with `read` only sees the salary read-only (no fields, no "Informe o salário" text or button); without `read` nothing is drawn; without `create` only Diarista is offered (1.5).

**Defaults assumed.** Each place the PO's recommended default is used is marked **[Q-xx default]**. If the user answers differently, only that place changes.

## 1. The form

### 1.1 Tipo: three cards

Step 2 "O trabalho" (and the edit page's section) now offers three option cards (`RadioGroup`, as today), in this order, "Registrado" proposed:

| Card | Title | Line under it |
|---|---|---|
| 1 | Registrado | "CLT. Salário fixo por mês." |
| 2 | PJ | "Presta serviço por uma empresa (CNPJ). Salário fixo por mês." |
| 3 | Diarista | "Paga por dia trabalhado." |

The line "O tipo não muda depois de salvo." stays. **Without `employee_payment:read` the group offers only Diarista** (1.5). A `PJ` uses the same date words as Registrado ("Admissão"); badge in lists and on the page: **PJ** (`outline` neutral, like Registrado and Diarista). The employees list gets "PJ" as an option of the kind filter ("Todos os tipos, Registrado, PJ, Diarista").

**Step 1, document.** "CPF" becomes "CPF ou CNPJ" (`DocumentInput` accepting both, 7.6), because a PJ partner may have a CNPJ (AC-17). The form does not tie document type to kind; the API is the authority. Everything else in step 1 is as today.

### 1.2 New step 3: "O salário"

The form now has 10 questions, so a third step is added, shown **only when the tipo is Registrado or PJ**. With Diarista chosen the form ends at step 2 as today (progress "Etapa 2 de 2"); with the others it reads "Etapa 2 de 3". The progress is recomputed when the tipo changes in step 2.

| # | Step | Questions | Shows when | API fields |
|---|---|---|---|---|
| 3 | O salário | Salário mensal · Dia do pagamento (PJ) · Categoria do salário | tipo is Registrado or PJ | `salary`, `pay_day`, `salary_category_id` |

The primary button moves from step 2 to step 3 ("Continuar" in step 2, "Cadastrar funcionário" in step 3). The info line above the buttons in step 3: "Ao cadastrar, o salário de {mês anterior} e o de {mês atual} entram em Contas a pagar. A cada virada de mês, entra mais um." It names only the months the preview launches; for the ones in `already_in_finance` a second line says "O salário de {mês} não entra em Contas a pagar por este cadastro: já há salário desta pessoa nesse período no financeiro. …" `formId` stays `funcionario`; `draftVersion` becomes 2; the salary is **not** `sensitive` per 6.20's list but is kept out of the draft by decision of this spec (money about a person): the draft holds no `salary`.

Fields:

| Label | Control | Required | Default | Helper | Messages | API |
|---|---|---|---|---|---|---|
| Salário mensal bruto | `MoneyInput` (7.1) | yes | empty; autofocus | "O valor fixo de cada mês." | "Informe o salário." · "Informe um valor maior que zero." | `salary` (cents) |
| Dia do pagamento | PJ: `Select` of 1 to 28, label "Dia" + suffix "de cada mês" · Registrado: not a field, a `LabeledValue` "Vencimento: 5º dia útil de cada mês" with the line "Conta de segunda a sábado, sem domingos e feriados nacionais." | PJ: yes | PJ: empty ("Escolha o dia") | PJ: "Dias 1 a 28, para valer em todos os meses." **[Q-E6 default]** · "Se cair em domingo ou feriado, a conta vence nesse dia mesmo." **[Q-E1 default]** | "Escolha o dia do pagamento." | `pay_day` (PJ only; never sent for Registrado) |
| Categoria do salário | `CategorySelect` (expense categories, 6.12) | yes | the last one used for the company, else empty **[Q-E4 default]** | "Em que categoria entram os salários lançados." | "Escolha a categoria." · from the API: `category_kind_mismatch` ("Escolha uma categoria de despesa.") | `salary_category_id` |

The business-day rule and the holiday list are the backend's; the form only describes them. For Registrado, an `Alert` (info) shows the **first due dates**, computed by the API's preview if the contract offers one, else omitted: "Vencimentos: 07/11/2026 e 05/12/2026." (the months named are the months **worked**: due 07/11 pays 10/2026) (Question for the Architect, Q-D2; the form works without it.)

**Previous month already due [user 2026-12-29, FOL-57].** When the preview answers `previous_month`, a radio group appears under the salary fields, on the register and when the salary is first set on the edit page: "O salário de 10/2026 já foi pago?", with "Já foi pago" ("Nada é lançado para esse mês.", the default) and "Ainda não foi pago" ("Entra em Contas a pagar como vencido.") → `previous_month_paid`.

- With "Já foi pago", an `Alert` (info): "O salário de 10/2026 venceu em 07/11/2026 e será tratado como já pago. Se ainda não foi pago, marque acima antes de salvar." The toast ends with "Salário de 10/2026 informado como pago.", and the employee's page shows "10/2026: informado como pago" under the salary.
- On the edit page the question also appears when the admission of an employee with a salary moves back over months already due. With several: "Os salários de 08/2026 a 10/2026 já foram pagos?".
- The form checks again when saving. A question that was not on the screen yet appears and nothing is saved: "Antes de salvar, responda: O salário de 10/2026 já foi pago?". The same when the API answers `previous_month_unanswered`.
- When the check fails: "Não foi possível conferir se há salário já vencido." with "Tentar de novo"; saving is refused with "… Este envio não salvou nada."
- With "Ainda não foi pago", the `Alert` (info): "O vencimento de 11/2026 já passou. O salário de 10/2026 entra como vencido, no valor cheio." ("proporcional a 11 de 30 dias" on a proportional month)

**Alterar valor [user 2026-12-29].** In "Salário lançado", an open month with no payment has the button "Alterar valor", for who can set salaries. Dialog "Alterar o valor de 11/2026": "Novo valor", "Motivo" (at least 3 characters), "Salvar". An edited month shows "Valor editado. Pelo salário: R$ 2.700,00 (R$ 700,00 a menos)."

**Proportional admission month [user 2026-12-29, FOL-28].** `Alert` (info) under the due dates: "O salário de 11/2026, mês da admissão, é proporcional a 11 de 30 dias: R$ 3.000,00 × 11 ÷ 30 = R$ 1.100,00." The launched month shows "Proporcional: 11 de 30 dias" under its amount. After a raise that reaches the admission month, the toast adds "O mês da admissão, se lançado proporcional aos dias, continua proporcional."

### 1.3 Errors in the form

| Case | Where it shows |
|---|---|
| 422 `invalid` on `salary`, `pay_day`, `salary_category_id` | under that field in step 3 (the API's message) |
| 422 `invalid` on `salary` or `pay_day` for a Diarista | cannot come from the form (step 3 is not shown); if it does, `Alert` destructive at the top of step 2 with the API's message |
| 422 `category_kind_mismatch` | under "Categoria do salário"; the list is fetched again |
| `employee_exists`, `partner_not_employee`, `forbidden`, `conflict` | `Alert` destructive at the top of the last step (as today) |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Loading categories | `Skeleton` in place of the select; error: inline "Não foi possível carregar as categorias." with "Tentar de novo" |
| No permission for categories | "Você não tem permissão para ver as categorias." and the button is disabled with an info `Alert` (as `title-form.md`) |
| Saved but launch failed | the employee is saved and the page opens with an `Alert` destructive in "Salário lançado": "Não foi possível lançar os meses agora. Eles são lançados na próxima rotina diária." (assumes the launcher is retried; Q-D3) |

### 1.4 Editing an existing employee

`/funcionarios/{id}/editar` gets a section **"Salário"** after "O trabalho", only for Registrado and PJ. The tipo is read-only as today ("O tipo não muda depois de salvo.").

| State | What the user sees |
|---|---|
| Employee with a salary | the three fields above, filled. The "Dia do pagamento" of a Registrado is the read-only line. A new amount also asks "Novo valor vale a partir de", the start reference month, with the current month as the default (user 2026-11-13, #74 P3, replaces Q-E3) |
| **Employee registered before this change (no salary)** [AC-26, Q-E7 default] | an `Alert` (info) at the top of the section: "Este funcionário ainda não tem salário. Informe o salário para que os meses passem a ser lançados em Contas a pagar. Nada é lançado antes disso." The three fields are empty, **optional as a group**: all empty saves as today; if any is filled, all that apply are required (messages above). Saving with the group complete launches the current and the next month, and the page says so in the toast: "Alterações salvas. Salário de 10/2026 e 11/2026 lançado." |
| Changing `pay_day` of a PJ | the same line as the salary: "Mudar o dia vale só para os meses ainda não lançados." |
| Terminated employee | the section is read-only (`LabeledValue`s) with the line "Funcionário desligado: nenhum mês novo é lançado." |
| Clearing a salary already set | not offered: "Salário mensal" must stay above zero (422 on empty). To stop launching, use "Parar de lançar" on the employee page (section 2) |

The body sends only the changed fields; `kind` is never sent. 409 `conflict` and the "Descartar as alterações?" guard are as in `employee-form.md`.

### 1.5 Where the salary is seen

`employee.md` said "nobody else sees a salary". That stays true: the salary, the day, the category, and the launched months show only to the owner and to members with `employee_payment:read`. Without it, step 3 and the "Salário" section are **not drawn** (no hint they exist). **Q-D1 (decided by the user, 2026-11-05).** Registering a Registrado or a PJ requires `employee_payment:read` (AC-18 makes the salary mandatory, and the member who cannot see salaries cannot set one). Without it, the form offers only the kinds without a fixed salary. What the member (owner always has the permission) sees, step by step, with no dead end:

| Where | Without `employee_payment:read` |
|---|---|
| Step 2, "Tipo" | the `RadioGroup` has **one card, "Diarista"**, already selected; the Registrado and PJ cards are **not drawn** (a disabled card would be a dead end that only explains itself). Under the card, plain `text-sm text-muted-foreground` text with `Info`: "Para cadastrar um funcionário Registrado ou PJ, peça a quem tem acesso aos salários." The line is text, not a link or a control; it does not name the permission or say who that is |
| Progress | "Etapa 2 de 2" (Diarista has no step 3); the step 3 "O salário" is never drawn and the polite status of the tipo change never fires |
| Step 1 | "CPF ou CNPJ" as for everybody; if a CNPJ is typed, the API's answer is the authority (1.1). The form does not guess the kind from the document |
| Edit page, employee Registrado or PJ | the section "Salário" is not drawn (no hint it exists) and the body never carries `salary`, `pay_day` or `salary_category_id`; the "Tipo" is read-only as today, so nothing else changes. All other fields save as before; AC-26's "Este funcionário ainda não tem salário" alert is **not** shown to this member (it would ask for what he cannot give) |
| Employee page | the section "Salário lançado" is not drawn (section 2) |
| Employees list | the kind filter keeps "Registrado" and "PJ" (filtering and the badge reveal no salary); nothing else changes |
| Permission revoked while the form is open on a Registrado or PJ card | the API answers 403 `forbidden` on save: `Alert` destructive at the top of the last step, "Você não tem mais permissão para informar o salário. Seus dados continuam aqui; você pode cadastrar como Diarista ou sair." with the button "Cadastrar como Diarista" (switches the tipo, keeps the typed data, shows step 2). Focus goes to the `Alert`. No data is lost |
| Permission granted later | the next load of the form shows the three cards; nothing to do |

The owner and members with `employee_payment:read` see the three cards and step 3 as in 1.1 and 1.2. **API note for the Architect/Backend:** the rule must also hold on the server (`POST /employees` with Registrado or PJ without `employee_payment:read` is 403 `forbidden`); the form hides the cards but is not the guard.

## 2. Launched months (employee page)

A new section **"Salário lançado"** on `/funcionarios/{id}`, after "Trabalho" and before "A pessoa". Only for Registrado and PJ, with the permission of 1.5. A Diarista has no such section (his pay is by day).

```
| Salário lançado                                        [ Ver pagamentos ] |
| Salário mensal R$ 2.500,00 · vence no 5º dia útil (PJ: no dia 10)         |
| (!) Salário 10/2026 vencido há 3 dias.                                    |
|                                                                           |
| Mês       Vencimento   Valor         Situação        Conta               |
| 10/2026   07/11/2026   R$ 2.500,00   [Vencida]       Ver a conta         |
| 11/2026   05/12/2026   R$ 2.500,00   [Em aberto]     Ver a conta         |
| 09/2026   07/10/2026   R$ 2.500,00   [Paga]          Ver a conta         |
```

**Content.** A small `Table` (no `DataTable` machinery: at most 12 rows, no sorting) fed by the employee's launched payments. The two **open** months come first (the ones the system keeps ahead), then older months in descending order, the first 12 in all; "Ver pagamentos" (link to `/financeiro/pagamentos-a-funcionarios?funcionario={id}`, with `employee_payment:read`) shows the rest. Columns: Mês (`MM/yyyy`), Vencimento (`dd/MM/yyyy`), Valor (money, right-aligned, tabular), Situação (badge), and "Ver a conta" (link to `/financeiro/contas-a-pagar/{title_id}`, shown with `title:read`; otherwise the cell is empty). A line "Lançado automaticamente" in `text-muted-foreground` marks the origin under each month (AC-15) so a manual "Salário" of the same month is told apart.

**Header lines.** "Salário mensal R$ 2.500,00" and the rule in words: Registrado "vence no 5º dia útil de cada mês", PJ "vence no dia 10 de cada mês". The summary line under the section title, when there is an overdue month: `Alert` (`destructive`, `role="status"` once, not repeated) "Salário 11/2026 vencido há 3 dias." (several: "2 meses de salário vencidos.", the oldest first in the table).

**Vale (salary-advance-carry AC-15).** Read from `GET /employee-payments?employee_id={partner_id}`, the person's last 100 payments, only with `employee_payment:read`; nothing is shown while it loads or fails. The canceled ones come too: a vale canceled after the salary was paid still came off it.

- Above the list, `Alert` (`info`, `role="status"`): "Falta descontar R$ 800,01 de vale" (`meta.totals.waiting_advances`). Not drawn at zero.
- Under the amount of each month a vale came off: "A pagar: R$ 2.199,99, já sem o vale"; in a paid month, "Pago: R$ 2.199,99, já sem o vale"; with the month's lines, the words of "Paga parcialmente", below.
- Only for a vale that goes on to other months: the salary has `advances_from_other_months`, or a vale's `advance_carry.deductions` names it. With any other vale, and until the server answers these fields, the section stays as it was (AC-14).

**Stop and resume (user, 2026-12-29).** With `employee_payment:create`, on an employee with a salary and not terminated, next to "Ver pagamentos":

- "Parar de lançar" (not shown while stopped with no end) opens the dialog "Parar de lançar o salário": "Mês do salário" (current month), "Até quando" (`RadioGroup`: "Deste mês em diante", the default, or "Só este mês"), "Motivo" (required, with "Não escreva sobre doença ou saúde."), and the list of the unpaid months that leave Contas a pagar, each with what is open in its bill (already without its vales), updated as the month changes, with "Mês com algum pagamento fica como está."
- "Voltar a lançar" (shown while a month from the previous one on is stopped) opens the dialog with "Primeiro mês do salário" and says that the stopped months before it are not launched.
- Each stop is a line under the header: "Salário parado a partir de 11/2026. Motivo: …", "Salário de 11/2026 parado. Motivo: …" or "Salário parado de 11/2026 a 12/2026. Motivo: …". A month canceled by it says "Cancelada: salário parado".

**Situação badges (6.9, finance):**

| State | Badge | When |
|---|---|---|
| Em aberto | neutral `outline` | open, due today or later |
| Vencida | `destructive` | open and due before today (AC-20: also a current month past at registration) |
| Paga parcialmente | `warning` | partial settlement; under the amount, "Falta R$ 2.000,00", what is still open (salary-advance-carry AC-16). When a vale changed what is paid, above it, "A pagar: R$ 2.500,00, já sem o vale"; with the month's lines, "A pagar: R$ 2.350,00, já com acréscimos, descontos e vales" (from the list of "Vale", above) |
| Paga | `success` | settled |
| Cancelada | `secondary` + line "Cancelada: funcionário desligado" | a future month canceled at termination **[Q-E2 default]** |

Text is always in the badge (color is not the only signal); "Vencida" also has the icon `AlertCircle`.

**Terminated employee [Q-E2 default].** No new months. The section shows the months up to the termination month as usual and, for canceled ones, the row above in muted style. A line under the table: "Desligado em 30/11/2026: nenhum mês novo é lançado. Os meses seguintes ainda abertos foram cancelados." The salary summary line is dropped.

**Actions.** None here: the amount is fixed and the due date is edited on the conta (AC-24), so "Ver a conta" is the only action. Changing the salary is "Editar".

**States.**

| State | What the user sees |
|---|---|
| Loading | the section title and 3 skeleton rows (cards on phone) |
| Empty, employee with no salary (before this change) | "Nenhum salário lançado. Este funcionário ainda não tem salário. Informe o salário para lançar os meses." + button "Informar o salário" (to the edit page, section "Salário"; owner or `employee:update`) |
| Empty, salary set but nothing launched yet | "Os meses ainda serão lançados. Isso leva alguns instantes." with "Atualizar" (should be rare: the launch happens in the same operation) |
| Error | `Alert` destructive "Não foi possível carregar o salário lançado." + "Tentar de novo"; the rest of the page is unaffected |
| Without `employee_payment:read` | the section is not drawn |
| 403/404 on a title link | the conta's own page handles it |

**Phone (360 px).** The table becomes a list of blocks: first line "11/2026" and the badge at the end; second line "Vence em 07/11/2026"; third "R$ 2.500,00"; then "Ver a conta" as a 44 px outline button full width. The overdue `Alert` stays on top. No horizontal scroll.

## 3. Accessibility

- The `RadioGroup` of the tipo keeps one tab stop; the three cards are labelled "Registrado, CLT, salário fixo por mês" etc.; the visible title is inside the accessible name.
- When the tipo changes, step 3 appears or disappears: a polite status says "O formulário agora tem 3 etapas." / "O formulário agora tem 2 etapas." and the progress `aria-valuemax` follows.
- "Dia do pagamento" has the suffix "de cada mês" tied by `aria-describedby`, with the Q-E1 and Q-E6 helpers; the Registrado line is plain text, not a disabled control.
- The months table has a `caption` (visually hidden) "Salário lançado de {nome}", `scope` on headers; the badge text is read with the month ("11/2026, vencida"); "Ver a conta" links have `aria-label` "Ver a conta do salário 11/2026".
- Dates and money use the shared formatters; focus after saving in edit mode goes to the toast region and then the page title.
- Targets 44 px on phone; contrast per `tokens-color.md`.

## 4. Open points for the PO

- **Q-D1** Answered by the user (2026-11-05): registering Registrado or PJ needs `employee_payment:read`; without it only Diarista is offered (1.5). Backend/Architect confirm the 403 on the server.
- **Q-D2** Does the API give the first due dates as a preview (1.2)? Architect.
- **Q-D3** If the launch fails after saving, is it retried by the daily job (1.3)? Backend.
- **Q-D4** A way to stop launching without terminating (1.4)?
- Defaults assumed and marked in the text: Q-E1, Q-E2, Q-E4, Q-E6, Q-E7, Q2. Q-E3 was replaced on 2026-11-13 (#74 P3).
