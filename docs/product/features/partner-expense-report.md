# Expense report for the partners (sócios), per company

**Status:** the user answered Q-1 to Q-11 on 2026-11-07, all **(a)** [confirmed] (`docs/delivery/decisions.md`). **Slices 1 and 2 are ready**; slice 3 is ready and waits for ADR 0016 to be built; slice 4 is dropped (Q-6 (a)). Technical decisions: ADR 0020 (`build/arch-partner-expense-report`). · **Backlog:** #76 (confirmed by the Maestro, 2026-11-07) · **Modules:** `finance` (a read over titles, settlements and transactions), frontend; reads payroll totals under ADR 0017 · **Company kinds:** farm and grain merchant, one report per company · **Rules linked, not copied:** [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [categories and the report](../../../backend/crates/finance/docs/categories-and-report.md), [accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md), [withholdings](../../../backend/crates/finance/docs/withholdings.md), [company kinds](../../../backend/crates/finance/docs/company-kinds.md), ADR 0017 payroll (`build/arch-payroll`), ADR 0016 attachments (`build/arch-attachments`), [mcp-assistant](mcp-assistant.md)

Labels: **[confirmed]** the user said it · **[proposal]** the PO's default · **[assumption]** unchecked · **[blocker]** stops a slice.

## The request [confirmed]

> "preciso também que tenha um relatório fácil para apresentar para os sócios da empresa como estão os gastos das companhias, cada companhia precisa do relátorio" (user, 2026-11-07)

- **Users:** the owner, or whoever the owner chooses, presents to the company's sócios in a meeting. The sócios are the audience, not necessarily users of the system [assumption].
- **Problem:** the system has each expense, but no one-page answer to "how much did this company spend, on what, and is it more or less than before". Today the closest thing is "Resumo por categoria" (`/financeiro/resumo-por-categoria`), a table with no comparison, no chart, no print layout and no export.
- **Outcome:** for each company, a report that opens on a one-page summary that can be shown on a screen or printed as a PDF for the meeting, with the detail below it.

## What exists today [fact]

- **Expenses** are payables (`Title`, `kind=Payable`) with installments (`due_on`, `amount`) and settlements (`settled_on`, `amount + interest - discount`; `Payment`, or a barter `Offset`), plus manual `Out` transactions with a category. A title has **one category** and no issue or competência date: only `due_on`, `settled_on` and `created_at`.
- **Categories** are flat (`Expense` / `Income`), per company. System categories: `Compra de grão`, `Frete`, `Comissão de corretagem`, `Impostos retidos` (and income ones). Suggestions: `Energia`, `Salários`, `Combustível`, `Manutenção`, `Impostos`, `Outras despesas`.
- **No cost center in `finance`.** ADR 0017 creates payroll cost centers (machine, silo, field, administrative) for personnel cost only. The voice guide treats "centro de custo" as the category. A farm's manual expense may carry a `planting_id` (talhão · safra).
- **No harvest (safra) on a title.** The header's "Safra padrão" never reaches the API.
- **Existing report:** `GET /finance/reports/categories?from=&to=` (`finance_report:read`) gives per category `due` (installments due in the period) and `done` (settled in the period plus manual transactions). The assistant can read it (`read` class).
- **Personnel cost (ADR 0017, accepted):** a payroll title is `origin=employee_payment` or a category with `is_payroll`. Individual data needs `payroll:read` ("Folha"); aggregates need `payroll_summary:read` ("Custos de pessoal (totais)"). Funrural is **not** personnel cost. R-3 (small-group aggregates reveal an individual) was accepted by the user (U-2a). Q-PF15 (a): the Fazenda × Cerealista payroll comparison has **no group total**; each company is checked and read on its own.
- **Grain purchase** (cerealista) is stock bought for resale; its payable is in `Compra de grão`. **Impostos retidos** is the producers' Funrural withheld from their payment and passed to the government.
- **Attachment indicators** (ADR 0016, accepted, not built): a title is "Sem comprovante" when a payment has no receipt, and "Sem nota fiscal" when it has no invoice.
- **No PDF or XLSX export** exists in the product. The time sheet prints from the browser (`window.print()`).
- **The spending sheet (#47)** (payment means, cards, the owners' own cards as "someone else's money") is an idea, not built.

## Decisions (user, 2026-11-07: Q-1 to Q-11 all (a)) [confirmed]

| Topic | Decision (Q) | Why |
|---|---|---|
| Basis | **Pago** (cash out in the period) as the headline, **A vencer/vencido no período** as a second column (Q-1) | "how are the expenses" for sócios is usually the money that left; the second column is already computed by the category report |
| Grain purchases, withheld taxes | shown **apart**, below the total, not inside "Gastos" (Q-2) | at the cerealista grain purchases are the business's stock and dwarf every other line; withheld taxes are the producers' money passing through |
| Personnel | **one line "Pessoal"**, never by employee, shown only to whoever has `payroll_summary:read` or `payroll:read` (Q-3) | keeps ADR 0017's permissions; R-3 stays accepted |
| Grouping | **by category**, plus the **top 10 suppliers** (Q-4) | category is the only dimension every expense has; there is no cost center |
| Period | month (default: the **last closed month**), quarter, year, or dates; no safra in v1 (Q-5) | a title has no safra |
| Comparison | the **previous period of the same length** and the **same period a year before** (Q-5) | |
| Presenting | a print layout ("Imprimir / salvar em PDF" from the browser) in v1; XLSX later only if asked (Q-6) | no PDF engine exists; the browser print is how the time sheet works |
| Who sees it | reuse **`finance_report:read`** (Q-7) | it already shows category totals; a new permission adds a checkbox for the same data |
| Multi-company | **one report per company**, no group total (Q-8) | precedent Q-PF15 (a) |
| Assistant | reads the report as it reads the category report today [proposal] | |

## Slices

| Slice | Content | ACs | Owner(s) | Blocked by |
|---|---|---|---|---|
| 1 | The report on screen: summary, categories, comparison, the apart lines, personnel line, suppliers; permissions; isolation; the assistant | AC-1 to AC-19 | backend (ADR 0020); frontend (design `build/design-partner-expense-report`) | **ready** |
| 2 | Print layout for the meeting (one-page summary + detail), saved as PDF from the browser | AC-20 to AC-23 | frontend | **ready**; builds on slice 1's screen |
| 3 | Document indicators: what was paid "Sem comprovante" / "Sem nota fiscal" in the period | AC-24, AC-25 | backend, frontend | **ready**; waits for ADR 0016 built and slice 1 |
| 4 | ~~XLSX export~~ dropped: Q-6 (a), browser print only; a later backlog item if the user asks | — | — | — |

Slices 2 and 3 are independent of each other.

## Acceptance criteria

Wording on screen is pt-BR. Amounts in R$ with two decimals; percentages with one decimal.

### Slice 1: the report

- **AC-1. Open it.** Given a member with `finance_report:read` (or the owner) in a company, when they open "Relatório de gastos", then they see that company's report for the default period (Q-5: the last closed month). Without the permission the menu item is absent and the API answers 403.
- **AC-2. One company only.** The report reads only the active company's titles, settlements and transactions. A member of two companies sees two separate reports by switching company; no screen or API answer adds companies together (Q-8). Another company's ids in the request are never read (404 or ignored, as the architect rules).
- **AC-3. The summary first.** The top of the report shows: the period, the **total of Gastos** on the chosen basis (Q-1), the change against each comparison period in R$ and %, the **top 5 categories** with their share of the total, and a chart of the categories. When a comparison period's total is zero, the change shows "—", never an infinite or blank percentage.
- **AC-4. Paid basis (Q-1 = (a) [confirmed]).** "Pago" in a period is the sum of settlements of expense titles with `settled_on` in the period (`amount + interest - discount`) plus manual `Out` transactions with an expense category in the period, as `done` in the category report today. Removed titles and transactions do not count. **[assumption, for the architect]** a barter `Offset` settlement counts as paid, as it does in the category report; if it does not there, the report says so with a line "Pago em grão/insumo (permuta)".
- **AC-5. Due basis.** "A vencer/vencido no período" is the sum of installments of expense titles with `due_on` in the period, paid or not, as `due` today. Each category shows both columns; the summary uses the headline basis (Q-1).
- **AC-6. Categories.** Each expense category with an amount in the period or in a comparison period shows its amount, its share of the total and its change. A category with nothing in all periods is not listed. Removed categories with amounts still show by name.
- **AC-7. Apart, not in the total (Q-2 = (a) [confirmed]).** `Compra de grão` and `Impostos retidos` show below the total as "Fora dos gastos: compras de grão {valor} · impostos retidos repassados {valor}", with their own change, and are not in the total or the top 5. A farm with neither shows nothing there.
- **AC-8. Personnel, total only (Q-3 = (a) [confirmed]).** Payroll titles (ADR 0017: `origin=employee_payment` or an `is_payroll` category) are summed into **one line "Pessoal"**, whatever their category, with its change. No employee, payee or payroll cost center is named in this report.
- **AC-9. Personnel for whom.** The "Pessoal" line shows to the owner and to a member with `payroll_summary:read` or `payroll:read`. For anyone else the line is replaced by "Pessoal: sem permissão para ver" and the total is labeled "Total sem pessoal", so a number never looks complete when it is not. The API leaves the amount out (not zero) for them. **What this does not hide (ADR 0020 e62c1ea8 P-1; Q-10 = (a) [confirmed]):** "Resumo por categoria" (`GET /finance/reports/categories`) and the assistant's read of it already show the totals of the payroll categories (`is_payroll`) to anyone with `finance_report:read`. So AC-9 is a **presentation rule** in this report, not a protection of the payroll total; that residue is the one ADR 0017 accepted: a member with `finance_report:read` can compute the **exact** payroll total of a period (the sum of the categories in "Resumo por categoria" minus this report's "Total sem pessoal", or through the assistant). The permissions screen says so under "Relatórios financeiros" (`finance_report`), with the text: **"Inclui o Resumo por categoria e o Relatório de gastos, com os totais das categorias da folha (salários e encargos). O que cada funcionário recebe só aparece com a permissão Folha."** **Small groups (Q-11 = (a) [confirmed]):** with free periods, a member with only `payroll_summary:read` may see one person's pay in a company with one or two employees; the user accepts it, as R-3 (ADR 0017 U-2a). No minimum window. Employee payments with `origin=employee_payment` in a non-payroll category also show there under their category.
- **AC-10. Funrural is not personnel.** The Funrural part of a payroll guide stays in its own non-payroll category and shows as any category (ADR 0017).
- **AC-11. Suppliers (Q-4 = (a) [confirmed]).** The report lists the **top 10 payees** by amount on the headline basis, each with amount and share; the rest as "Outros". Manual payables with no payee (#73) show as "Sem favorecido"; manual `Out` transactions have no payee (only a description), so they are summed in "Sem favorecido" *(PO, 2026-11-07, ADR 0020 P-2)*. Payroll payees are never listed (they are inside "Pessoal").
- **AC-12. Suppliers for whom.** The supplier list shows only to a member who also may read payables (`title:read`) or the owner (Q-7 = (a) [confirmed]); the category totals do not need it.
- **AC-13. Period (Q-5).** The member chooses month, quarter, year (calendar) or a date range; dates are inclusive. The default is the last closed month. The chosen period stays in the address, so a link reopens the same report.
- **AC-14. Comparisons (Q-5).** The previous period has the same length and ends the day before the period starts (for a month, the previous month); the year-before period is the same dates one year earlier. A 29 February with no match a year before uses 28 February. **A period not yet ended (Q-9 = (a) [confirmed]):** when the period includes today, each comparison period is cut to the same number of days (1 to 7 November against 1 to 7 October and 1 to 7 November of the year before), and the summary says "Comparado até o mesmo dia: {data}". A period that has ended compares with whole periods.
- **AC-15. The numbers agree.** For the same company, period and basis, each category's amount equals "Resumo por categoria" (`due` or `done`), except the lines that AC-7 and AC-8 move. Sum of categories + "Pessoal" = the total; QA checks this on fixtures.
- **AC-16. Drill down.** Each category and supplier line links to the titles or transactions behind it (the existing lists, filtered by period and category or payee), for whoever may read them.
- **AC-17. Empty.** A period with no expense shows "Nenhum gasto neste período." and still shows the comparisons.
- **AC-26. The sócios as readers (Q-7 [confirmed]).** A sócio sees the report by logging in with their own login, as a member of each company whose report they see, with the same permissions as anyone else (AC-1, AC-9, AC-12): "Relatórios financeiros" to see it, "Contas a pagar e a receber" (`title:read`) for the suppliers, and "Custos de pessoal (totais)" or "Folha" for the "Pessoal" line. The owner adds them and chooses those permissions with the existing members and permissions screens; this feature adds no "sócio" role and no new permission. Like any holder of "Relatórios financeiros", a sócio also sees "Resumo por categoria" and, through it, the payroll categories' totals (Q-10 (a)).
- **AC-18. Assistant [proposal].** The assistant reads the same report under the same permissions (the report's read is classified `read`, like `finance_category_report`), one company per read, and gets the "Pessoal" line only under `payroll_summary:read`. It never gets payroll payees.
- **AC-19. Audit.** Reading the report is not audited (as the category report). [assumption: the architect confirms reads are not audited in `finance`.]

### Slice 2: presenting (Q-6 = (a) [confirmed]: browser print)

- **AC-20.** An "Imprimir / salvar PDF" action opens the print layout: page 1 is the summary (company name, period, comparisons, total, top 5, chart, the apart lines, "Pessoal" as AC-9 says), then the categories and the suppliers.
- **AC-21.** Page 1 fits one A4 page in portrait. Every page carries the company name, the period, the basis ("Valores pagos" or "Valores com vencimento no período") and "Gerado em {data e hora} por {nome do membro}". **The member's name stays [proposal] (PO, 2026-11-07, design fd4ba464 point 6):** it is the name of whoever printed it, shown to the sócios they present to, and it tells which access (AC-9, AC-12) shaped the numbers when a printed copy circulates. The user may ask to remove it; it is not a question for now.
- **AC-22.** The print shows only what the member sees on screen (AC-9, AC-12 apply). Menus, filters and buttons are not printed. The chart prints legibly in black and white.
- **AC-23.** No file is generated or kept by the system; the browser saves the PDF.

### Slice 3: document indicators (after ADR 0016 is built)

- **AC-24.** The summary shows "Pago sem comprovante: {n} contas, {valor}" and "Pago sem nota fiscal: {n} contas, {valor}" for the period, from ADR 0016's indicators, with a link to the filtered list.
- **AC-25.** Payroll titles are counted only in the "Pessoal" sense (a number and value, no names) for a member without `payroll:read`, as AC-9.

## Out of scope (v1)

Income, result or DRE; consolidation of companies; cost centers outside payroll; safra as a period; budget vs actual; the owners' own cards and accounts (#47); sending the report by e-mail or WhatsApp; a scheduled report. Each can be a later backlog item if the user asks.

## Answered questions (user, 2026-11-07: all (a)) [confirmed]

Kept as asked, for the record. **Q-7 sub-part [confirmed] (user, 2026-11-07, relayed by the Maestro):** the sócios **log in with their own login** (option (ii) as written below; the question the user saw put it inside (a)). See AC-26.

> **Q-1. Os gastos do relatório são o que foi pago ou o que venceu no período?**
> - **(a) O que foi pago no período** (o dinheiro que saiu), com uma coluna ao lado do que venceu no período. **Recomendo esta**: é o que os sócios entendem por "quanto gastamos".
> - (b) O que venceu no período, pago ou não, com o pago ao lado.
> - (c) Os dois lado a lado, sem um principal.

> **Q-2. Compras de grão e impostos retidos dos produtores entram no total de gastos?** Na Cerealista a compra de grão é a mercadoria que ela revende, e os impostos retidos são do produtor, só repassados.
> - **(a) Ficam fora do total**, mostrados à parte logo abaixo ("Fora dos gastos"). **Recomendo esta**: senão a compra de grão esconde todos os outros gastos.
> - (b) Entram no total, como qualquer categoria.
> - (c) Compra de grão fica fora; impostos retidos entram.

> **Q-3. Como aparece o custo com pessoal?**
> - **(a) Uma linha "Pessoal" com o total**, sem nomes, só para quem tem "Custos de pessoal (totais)" ou "Folha"; para os outros aparece "sem permissão" e o total vira "Total sem pessoal". **Recomendo esta**: segue as permissões da folha que você já aprovou.
> - (b) Uma linha "Pessoal" para todos que veem o relatório (quem vê o relatório passa a ver o total da folha).
> - (c) O pessoal fica nas categorias em que foi lançado, como hoje no resumo por categoria.
>
> Lembrete: numa empresa com um ou dois funcionários, o total mostra quanto cada um ganha (risco R-3, que você já aceitou para "Custos de pessoal (totais)").

> **Q-4. Além das categorias, o relatório mostra os maiores fornecedores?**
> - **(a) Sim, os 10 maiores** e o resto em "Outros". **Recomendo esta.**
> - (b) Não, só categorias.
> - (c) Sim, e também por talhão na Fazenda (só para gastos lançados com talhão).

> **Q-5. Qual período e comparação?**
> - **(a) Mês, trimestre, ano ou datas livres; abre no último mês fechado; compara com o período anterior e com o mesmo período do ano passado.** **Recomendo esta.**
> - (b) Igual a (a), mais a safra como período (precisa definir as datas de cada safra, porque as contas não têm safra).
> - (c) Só o mês.

> **Q-6. Como você apresenta aos sócios?**
> - **(a) Pela tela ou impresso/salvo em PDF pelo navegador**, com a primeira página de resumo. **Recomendo esta**: sai mais rápido e não cria arquivos no sistema.
> - (b) Um PDF gerado pelo sistema (mais trabalho; leva mais tempo).
> - (c) (a) e também uma planilha Excel para quem quiser mexer nos números.

> **Q-7. Quem pode ver o relatório?**
> - **(a) Quem já vê o "Resumo por categoria"** (a mesma permissão); a lista de fornecedores só para quem também vê as contas a pagar. **Recomendo esta.**
> - (b) Uma permissão nova, "Relatório de gastos", separada.
> - (c) Só o dono.
>
> E os sócios: (i) só veem o que você apresenta, ou (ii) também entram no sistema para ver sozinhos? Se (ii), eles precisam ser membros com essa permissão.

> **Q-8. Cada companhia tem seu relatório. Você quer também um total do grupo (Fazenda + Cerealista)?**
> - **(a) Não, cada companhia separada.** **Recomendo esta**: foi o que você decidiu na comparação da folha.
> - (b) Sim, um total do grupo para quem é membro das duas.

> **Q-9. Se o período escolhido ainda não terminou (por exemplo, novembro no dia 7), com o que ele é comparado?**
> - **(a) Com os mesmos dias do período anterior:** 1 a 7 de novembro contra 1 a 7 de outubro (e 1 a 7 de novembro do ano passado), com o aviso "Comparado até o mesmo dia". **Recomendo esta**: comparar uma semana com um mês inteiro mostra sempre uma queda que não existe.
> - (b) Com o período anterior inteiro (1 a 7 de novembro contra outubro todo), com um aviso de que o período está em andamento.
>
> Isso só aparece quando se escolhe um período que inclui hoje; o relatório abre no último mês fechado (Q-5).

> **Q-10. Quem não tem permissão da folha consegue descobrir o total exato da folha?** Sim, hoje consegue. O "Resumo por categoria", que já existe, mostra o total de cada categoria, inclusive salários e encargos, para quem tem a permissão de relatórios financeiros (e o assistente lê o mesmo resumo). Somando as categorias do resumo e tirando o "Total sem pessoal" do relatório novo, sobra o total exato da folha do período. Então esconder a linha "Pessoal" no relatório novo (Q-3) é só **apresentação**: não impede ninguém com essa permissão de chegar ao número.
> - **(a) Aceitar e deixar isso escrito**: na especificação e na tela de permissões ("Relatórios financeiros" passa a dizer que inclui os totais das categorias da folha). O que continua protegido de verdade é o que cada funcionário recebe, que só aparece com a permissão "Folha". **Recomendo esta** (também a recomendação do Arquiteto): é o risco que você já aceitou na folha (ADR 0017) e não muda nenhuma tela que já funciona.
> - (b) Tirar as categorias da folha do "Resumo por categoria" e da leitura do assistente para quem não tem "Custos de pessoal (totais)" ou "Folha". Fecha a brecha, mas muda uma tela que já existe e dá mais trabalho no backend e no assistente.

> **Q-11. Numa empresa com 1 ou 2 funcionários, o total de pessoal mostra quanto uma pessoa recebeu.** Com o período livre, quem tem só "Custos de pessoal (totais)" pode escolher um único dia ou uma semana e ver, por exemplo, o adiantamento de um funcionário. Você já aceitou esse risco para os totais da folha (R-3).
> - **(a) Aceitar**, porque é o mesmo risco que você já aceitou. **Recomendo esta** (é também a recomendação da revisão de segurança), a menos que você escolha a Q-10 (b).
> - (b) Para quem tem só a permissão de totais, a linha "Pessoal" só aparece em períodos de pelo menos um mês (28 dias); em períodos menores aparece "Pessoal: escolha um período de pelo menos um mês para ver". O dono e quem tem "Folha" veem sempre.
>
> O que a (b) protege de verdade:
> - Só protege junto com a Q-10 (b). Com a Q-10 (a), o "Resumo por categoria" continua mostrando o total da folha de qualquer dia.
> - Mesmo assim, quem pode ver as contas a pagar ou o extrato continua vendo cada pagamento da folha, com data e valor.
> - Duas consultas de 28 dias, uma começando um dia depois da outra, mostram pela diferença o valor de um único dia.
> - Numa empresa com um funcionário, o total de um mês já é o salário dele.
>
> Ou seja: a (b) diminui a exposição por acaso, mas não é uma barreira.

## Hand-offs (for the Maestro)

- **Software Architect:** the read (one endpoint or the category report extended), how Offset settlements count (AC-4), the personnel split (AC-8, AC-9) without leaking payroll payees, the assistant classification (AC-18), the drill-down filters (AC-16).
- **Product Designer:** the screen and the print layout (AC-3, AC-20 to AC-22), the chart, the "sem permissão" states (AC-9, AC-12).
- **QA:** AC-15 (agreement with "Resumo por categoria"), AC-2 (isolation), AC-9/AC-12 (permissions), the assistant (AC-18).
