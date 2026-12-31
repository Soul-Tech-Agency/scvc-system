# Patterns: badges (section 6.9)

### 6.9 Badges

`Badge` with an icon (16 px) and a word. Never color alone.

| Variant | Look | Used for |
|---|---|---|
| `outline` neutral | `bg-secondary text-secondary-foreground`, no border | partner types, the company kind, counts |
| `secondary` | `bg-secondary` | the role "Restringido" |
| `default` (primary) | `bg-primary` | the role "Dono" (icon `ShieldCheck`) |
| `success` | `bg-success-soft text-success` | done, active, confirmed (icon `CheckCircle2`) |
| `warning` | `bg-warning-soft text-warning` | needs attention, pending (icon `Clock` or `TriangleAlert`) |
| `destructive` | `bg-destructive-soft text-destructive` | error, revoked, rejected (icon `XCircle`) |
| `info` | `bg-info-soft text-info` | neutral notices, "Este dispositivo" (icon `Info`) |

`StatusBadge` takes the variant, the label, and the icon; the label is the status in the business's words.

**Movement kinds** (stock ledger, used by the movements list and detail and by the reports that follow):

| Kind | Variant | Icon | API value |
|---|---|---|---|
| Entrada | `outline` neutral | `ArrowDownToLine` | `entry` |
| Saída | `outline` neutral | `ArrowUpFromLine` | `exit` |
| Transferência | `info` | `ArrowLeftRight` | `transfer` |
| Ajuste | `warning` | `SlidersHorizontal` | `adjustment` |
| Perda | `destructive` | `PackageX` | `loss` |
| Estorno | `secondary` | `Undo2` | `reversal` |

A record that was reversed carries the extra badge `Estornado` (`secondary`, `Undo2`), as 6.5 says. Entrada and Saída are neutral on purpose: neither is good or bad news, and green or red would suggest a verdict.

**Scale tickets** (weighing; used by the tickets list and detail). A ticket's direction uses the same two badges as the movement kinds (Entrada `ArrowDownToLine`, Saída `ArrowUpFromLine`, `outline` neutral; API values `inbound` and `outbound`). The situation in the stock:

| Situation | Variant | Icon | API value (`stock_status`) | Meaning |
|---|---|---|---|---|
| Fora do estoque | `outline` neutral | `CircleSlash` | `skipped` | never goes to the stock: pesagem avulsa, no product, or a final weight of 0 (the net weight minus the discounts) |
| Aguardando vínculo | `warning` | `Link2Off` | `awaiting_links` | the product or the producer is not linked to the system yet; needs a person |
| Aguardando o estoque | `info` | `Hourglass` | `requested` | sent to the stock, waiting for its answer (transitional) |
| No estoque | `success` | `CheckCircle2` | `posted` | the stock recorded the entry or exit |
| Recusado pelo estoque | `destructive` | `XCircle` | `rejected` | the stock refused it; needs a person |
| Conferir duplicado | `warning` | `Copy` | `rejected` with `possible_duplicate` | waits for a person (#150) |
| Esperando aprovação | `warning` | `UserCheck` | `rejected` with `awaiting_approval` | a manual ticket waits for someone responsible (#132) |
| Recusado na aprovação | `destructive` | `XCircle` | `rejected` with `approval_refused` | someone responsible refused the manual ticket (#132) |
| Não lançado | `outline` neutral | `Ban` | `skipped` with `do_not_post` | the load was already typed by hand (#150) |

**Partners** (#79, `screens/party/partner-incomplete.md`): **Cadastro incompleto** (`warning`, `TriangleAlert`) on a partner whose `incomplete` is `true` (no CPF/CNPJ or no phone), in the list's "Nome" cell. In `PartnerCombobox` it is an icon with the hidden text "Cadastro incompleto", not a badge.
| Desfazendo no estoque | `info` | `Hourglass` | `reversal_requested` | the reversal was asked, waiting for the stock (transitional) |
| Lançamento desfeito | `secondary` | `Undo2` | `reverted` | the stock reversed it; the ticket no longer counts |

**Scale status of a ticket** (what the scale did; `screens/weighing/ticket-scale-status.md`). Beside the stock situation, never replacing it. The long form is in the detail's header; in a list and below 640 px the badge says "Excluído na balança" and the second part goes to a `text-xs` line under it.

| Badge | Variant | Icon | API value (`scale_removal.status`) | When |
|---|---|---|---|---|
| Excluído na balança · aguardando | `info` | `Hourglass` | `open` | just detected, or waiting for a stock answer |
| Excluído na balança · estornando | `info` | `Hourglass` | `reverting` | the reversal was asked |
| Excluído na balança · para revisar | `warning` | `TriangleAlert` | `in_review` | waits for a person (`screens/weighing/scale-review.md`) |
| Excluído na balança · estoque estornado | `outline` neutral | `Trash2` | `excluded`, `outcome` `reversed_by_system` | the system reversed it |
| Excluído na balança · sem estoque a estornar | `outline` neutral | `Trash2` | `excluded`, `outcome` `not_in_stock` | nothing to reverse |
| Excluído na balança · já estava desfeito no sistema | `outline` neutral | `Trash2` | `excluded`, `outcome` `already_reversed` | the ticket was reverted before the deletion |
| Excluído na balança · estornado na revisão | `outline` neutral | `Trash2` | `excluded`, `outcome` `reversed_in_review` | decided in the review |
| Mantido no sistema | `secondary` | `Pin` | `kept` | a person kept it |
| Alteração para revisar | `warning` | `FileDiff` | `scale_change.status` `in_review` | a change of the scale waits for a person |
| Motivo pendente | `warning` | `CircleHelp` | `reason` is `null` | no deletion reason yet |
| Substitui {código} / Substituído por {código} | `outline` neutral | `Replace` | `scale_redos[]` | the ticket was deleted and redone at the scale (the code is part of the word) |

A ticket that came back at the scale (`returned`) shows no badge; its history says it.

The two marks of a ticket are `outline` neutral badges that sit beside the situation and never replace it: **Corrigido** (`PencilLine`; the ticket has at least one correction) and **Avulsa** (`Truck`; pesagem avulsa). A third mark, **Peso do estoque** (`outline` neutral, `Warehouse`), sits beside the label of the row of the weights table whose weight the stock uses ("Peso final", or "Peso líquido" for a ticket posted before the final-weight rule; `screens/weighing/ticket.md`). It is a word with an icon and never replaces a situation. The icons of the transitional statuses are static (no spin), so nothing moves under reduced motion.

**Finance** (contas, operations, contracts). The words are the business's; every badge has an icon.

*Situation of a conta a pagar or a conta a receber* (computed from its parcelas; the API's filter values are `open`, `overdue`, `settled`). A parcela uses the first three.

| Situation | Variant | Icon | Meaning |
|---|---|---|---|
| Em aberto | `outline` neutral | `CircleDashed` | nothing settled yet |
| Parcial | `info` | `CircleDotDashed` | part of it settled |
| Paga (a pagar) or Recebida (a receber) | `success` | `CheckCircle2` | every parcela settled |
| Estornada | `secondary` | `Undo2` | closed only by reversals: its operation was undone, or every purchase left the month's guide |

The mark **Vencida** (`destructive`, `CalendarX2`) sits beside the situation when a parcela that is not settled has a due date before today (Brasília time). It never replaces the situation, the same way "Corrigido" never replaces a ticket's. The API gives it as `overdue` (on the conta and on each parcela). A conta whose operation was undone but which kept a baixa (`origin_status` is `reverted`) carries the badge **Desfeita** (`secondary`, `Undo2`) beside its situation in the lists of contas, as the operations do.

The mark **R$ 163,00 a mais** (`outline`, `TriangleAlert`) sits beside the situation of a month's guide that kept, already paid, the tax of a purchase that left it (`difference_amount` above 0; `screens/finance/guides-history.md`).

**Não cobrado** (#140, `patterns-not-charged.md` section 5): (W-8 (a), decided) a conta closed only by "Não cobrar" shows the situation **Não cobrado** (`secondary`, `CircleSlash`) in place of Paga or Recebida; in every other case the **selo** "Não cobrado: {R$}" (a payable: "Perdoado pelo credor: {R$}"; `secondary`, `CircleSlash`) sits beside the situation, and the line of a reversed one carries **Estornado** (`secondary`, `Undo2`). It is not a baixa and never uses `success`.

A baixa of kind `offset` (barter) carries **Compensado na troca** (`secondary`, `ArrowLeftRight`) in place of the account's name. A sale contract's troca shows **Faltam {x} sc** (`warning`, `Clock`) while sacas of it are not offset, and **Troca quitada** (`success`, `CheckCircle2`) when none is left (`screens/finance/contract-barter.md`).

*Situation of a purchase, a sale, or a withdrawal* (`CommercialStatus`). The word of "pending" and "priced" follows the record, because what is missing is different in each:

| API value | Compra | Venda | Retirada | Variant | Icon |
|---|---|---|---|---|---|
| `pending` | Sem preço | Pendente | Sem taxa | `warning` | `Clock` |
| `priced` | Precificada | Precificada | Taxa definida | `success` | `CheckCircle2` |
| `canceled` | Cancelada | Cancelada | Não cobrada | `outline` neutral | `Ban` |
| `reverted` | Desfeita | Desfeita | Desfeita | `secondary` | `Undo2` |

*A sale split between contracts* (#121, `screens/finance/sale-split.md`; texts approved 2026-12-01 17:40). The sale's allocation status: **Alocada** (`success`, `CheckCircle2`), **Parcialmente alocada** (`warning`, `TriangleAlert`), **Não alocada** (`outline` neutral, `CircleDashed`); and **Acima do contrato** (`warning`, `TriangleAlert`) on an allocation, a delivery row, a sale, and a sale contract's header when an allocation was confirmed above the contract's quantity. A locked allocation is a `Lock` icon with hidden text, not a badge.

**Desfeita** means the stock undid the movement but the conta already had a baixa, so finance kept both for a person to settle by hand (`docs/stock-and-pricing.md`, step 5). A purchase of supplies (`InputPurchaseStatus`) is Registrada (`success`, `CheckCircle2`), Cancelada, or Desfeita, with the same variants.

*Contracts.* The kind is an `outline` neutral badge: **Compra** (`ShoppingCart`) or **Venda** (`BadgeDollarSign`); API values `purchase` and `sale`. A partner contract (a sócio's sale, `screens/finance/partner-contracts.md`) has no kind badge: it carries **Contrato de sócio** (`outline` neutral, `UserRound`) in its place, always beside its number, and **Entregue acima** (`warning`, `TriangleAlert`) when its loads pass the contract. The situation: **Aberto** (`success`, `CircleDot`) or **Encerrado** (`secondary`, `Lock`); on the page of a removed one, in their place, **Removido** (`outline` neutral, `Trash2`). The pricing: a fixed price is written as the price ("R$ 65,00 / sc"); **A fixar** is an `info` badge (`CircleHelp`). The margin has two marks: **Parcial** (`warning`, `TriangleAlert`) while a side is not fully priced, and **Preço a fixar** (`info`, `CircleHelp`) when a side has nothing priced and there is no margin to show.

*Service contracts* (#84, `screens/finance/service-contracts.md`; provisional). A service contract has no kind badge: it carries **Serviço** (`outline` neutral, `Wrench`) beside its number, in every place that names it outside its own tab, and the situation **Aberto** / **Encerrado** and the signed mark **Assinado** / **Sem via assinada** of a contract. Its statement: **Confirmada** (`success`, `CheckCircle2`) or **Estornada** (`secondary`, `Undo2`). A linked ticket: **Cobrado** (`success`, `Receipt`) or **Não cobrado** (`outline` neutral, `CircleDashed`), and the mark **Ticket alterado depois da medição** (`warning`, `TriangleAlert`, AC-17) beside it; a ticket that cannot be billed for its moisture (two marked moisture discounts or above 100%, AC-12, final): **Não cobrável** (`warning`, `Ban`) in place of "Não cobrado", with the reason in words under the moisture; the warning for a contract with a drying line and no moisture: **Sem umidade** (`warning`, `TriangleAlert`). The reasons a ticket stays out of a preview (`service-statement-form.md`): **Não pode ser cobrado** (`destructive`, `XCircle`), **Fora do contrato** (`warning`, `Link2Off`), **Já cobrado** (`outline` neutral, `Receipt`), **Sem umidade** (`warning`, `TriangleAlert`) and **Não cobrável** (`warning`, `Ban`). A preview that no longer matches the choice: **Desatualizada** (`warning`, `Clock`). A withdrawal whose fee a service contract waived: **Isenta pelo contrato** (`outline` neutral, `FileSignature`), or **Isenção parcial** (same look) when part of it paid. A withdrawal of a sócio (#123, `screens/finance/shareholder-withdrawal-exemption.md`): **Sócio · sem taxa** (`outline` neutral, `UserRound`), or **Sócio · taxa manual** (`outline` neutral, `PencilLine`) when a fee was set by hand afterwards; always beside the situation. A waiver shortfall charge: **Pendente** (`warning`, `Clock`), **Aprovada** (`success`, `CheckCircle2`), **Dispensada** (`outline` neutral, `Ban`), **Cancelada** (`secondary`, `Undo2`) (`screens/finance/service-contract-waiver.md`, W1).

*Harvest position and closing* (`screens/finance/harvest-position.md`, `harvest-closing.md`, `harvest-closing-form.md`). Every badge has an icon and a word.

| Where | Badge | Variant | Icon | Meaning |
|---|---|---|---|---|
| The coverage of a product | **Faltam {x} sc para cobrir as vendas** | `warning` | `TriangleAlert` | more to deliver than the company has and will receive; `secondary` and `Info` with a closing in force |
| | **{x} sc sem destino** | `info` | `Info` | more grain than sales |
| | **Coberto** | `success` | `CheckCircle2` | exactly enough |
| The result | **Prejuízo** | `destructive` | `TrendingDown` | the gross result is below zero (the minus sign is written too) |
| A closing | **Parcial** | `warning` | `TriangleAlert` | made with purchases or sales still without a price (the same badge as a contract's margin) |
| | **Reaberto** | `secondary` | `Undo2` | a closing taken out of force; it stays in the history |
| | **Em vigor** | `success` | `CheckCircle2` | the closing of the harvest now (in the history table) |
| The sobra técnica of a closing | **Aguardando o estoque** | `info` | `Hourglass` | `Requested`, waiting for the stock (static icon) |
| | **Lançada no estoque** | `success` | `CheckCircle2` | `Recorded` |
| | **Não lançada no estoque** | `destructive` | `XCircle` | `Rejected`, with the cause written beside it |

*Taxes withheld, brokers, and payment accounts* (batch 1). Every badge has an icon and a word.

| Where | Badge | Variant | Icon | Meaning |
|---|---|---|---|---|
| A tax withheld on a purchase (`PurchaseWithholding`) | **Retido** | `success` | `CheckCircle2` | it counts in its month's conta to the government |
| | **Cancelado** | `outline` neutral | `Ban` | its purchase was undone before the month was paid; it left the conta |
| | **Revertido** | `secondary` | `Undo2` | its purchase was undone after the month was paid with it; the amount stays in the conta for the accountant to compensate |
| The default of a tax (registry) | **Retido** / **Não retido** | `outline` neutral | `CheckCircle2` / `CircleSlash` | how a new purchase starts |
| A tax or a standard in use | **Ativo** / **Inativo** | `success` / `secondary` | `CheckCircle2` / `CircleSlash` | an inactive tax is not withheld in new purchases |
| A commission | **Aguardando preço** | `warning` | `Clock` | a percentage commission waits for its delivery's price |
| | **Ganha** | `success` | `CheckCircle2` | earned by a delivery (or by the fixed amount) |
| | **Cancelada** | `outline` neutral | `Ban` | its delivery was undone; it left the broker's conta |
| | **Revertida** | `secondary` | `Undo2` | its delivery was undone after the commission was paid; it stays for the clerk to settle by hand |
| A broker's returned commission (`broker-debits.md`) | **Para decidir** | `warning` | `Clock` | a paid commission of an undone load; nothing is charged yet |
| | **Confirmada** | `success` | `CircleCheck` | it has a receivable |
| | **A conferir** | `warning` | `TriangleAlert` | beside Confirmada: the load came back, or the payment was undone, after he gave the money back |
| | **Recusada** | `secondary` | `CircleSlash` | an owner gave it up |
| | **Cancelada** | `outline` | `Ban` | it left by itself: the load came back, or the payment was undone |
| A brokerage with no payment date | **Sem data** | `warning` | `CalendarX2` | "a pagar, sem data": the commissions wait for a date, and no conta exists yet |
| A partner's payment account | **Principal** | `default` | `Star` | the account used by default |

**Corretor** is a partner type, an `outline` neutral badge like the others (6.9, the first table); its API value is `broker`.

*Freight.* **CIF** and **FOB** are `outline` neutral badges (`Truck`), with the meaning in `title`/`abbr`: "CIF: o vendedor paga o frete" and "FOB: o comprador paga o frete".

*Accounts and categories.* **Banco** (`Landmark`), **Caixa** (`Wallet`), and **Cartão** (`CreditCard`, #78 S2) are `outline` neutral. **Despesa** (`ArrowUpFromLine`, money leaves) and **Receita** (`ArrowDownToLine`, money comes in) are `outline` neutral; they use the same two icons as Saída and Entrada because the direction of the money is the same. **Do sistema** (`secondary`, `Lock`) marks a category the system uses for its own contas.

The origin of a conta (Manual, Compra, Venda, Fixação, Retirada, Frete, Compra de insumos) is written as plain text, and as a link to the origin when the member may read it; it is not a badge.

**Fiscal** (notes, certificate, tax profiles, products). Every badge has an icon and a word.

*Situation of an issued note* (`IssueStatus`; the API's values in the filters are `processing`, `authorized`, `rejected`, `denied`, `canceled`):

| Situation | Variant | Icon | Meaning |
|---|---|---|---|
| Processando | `info` | `Hourglass` | sent; SEFAZ has not answered (transitional, static icon) |
| Autorizada | `success` | `CheckCircle2` | SEFAZ authorized it |
| Rejeitada | `destructive` | `XCircle` | SEFAZ refused it; it can be corrected and sent again with the same number |
| Denegada | `destructive` | `OctagonX` | SEFAZ denied its use; it cannot be sent again |
| Cancelada | `outline` neutral | `Ban` | canceled after being authorized |

Marks and kinds, all `outline` neutral unless said: **Homologação** (`warning`, `FlaskConical`; title "Nota de teste, sem valor fiscal") sits beside the situation of a note sent to the test environment and never replaces it; **Emitida** (`FileUp`) and **Recebida** (`FileDown`) are the direction; **NF-e** (`FileText`), **CT-e** (`Truck`), and **Outra** (`File`) are the species. The environment of the company is **Homologação** (`warning`, `FlaskConical`) or **Produção** (`success`, `BadgeCheck`).

*The A1 certificate:* **Válido** (`success`, `CheckCircle2`) with more than 30 days left; **Vence em {n} dias**, **Vence amanhã**, and **Vence hoje** (`warning`, `CalendarClock`); **Vencido** (`destructive`, `CalendarX2`).

*Tax profiles and products:* **Do sistema** is the badge of 6.9 (finance, `secondary`, `Lock`); **Automático** (`outline` neutral, `Wand2`) and **Definido** (`outline` neutral, `PencilLine`) tell whether a partner's profile was derived or chosen; **Sem NCM** (`warning`, `TriangleAlert`) marks a product with no fiscal data; **Sem regra** is text with `AlertCircle` in `text-warning`, not a badge (it sits in a grid cell).

*Purging a company and its export:* **Será apagada em {dd/mm/aaaa HH:mm}** (`warning`, `CalendarClock`) and **Preparando o arquivo** (`info`, `Hourglass`) for a removed company's request; an export is **Preparando** (`info`, `Hourglass`), **Não montado** (`destructive`, `CircleAlert`) when it has a `refusal`, **Pronto** (`success`, `CheckCircle2`), or **Expirado** (`secondary`, `FileX`).

**Safras and shifts.** **Em andamento** (`success`, `CircleDot`) marks a safra whose period contains today (`screens/inventory/harvests.md`) and a drying shift whose window contains now (`screens/drying/`); it is only a reading of the dates, and neither has a "closed" state. The same word is also a task's status and an open punch, in `info` (below): each family has its own variant, and the screens of two families never share a row.

**Tasks** (tasks, observations, routines). Every badge has an icon and a word.

*Status of a task* (`TaskStatus`; filter values `to_do`, `in_progress`, `done`, `canceled`):

| Status | Variant | Icon |
|---|---|---|
| A fazer | `outline` neutral | `CircleDashed` |
| Em andamento | `info` | `CirclePlay` |
| Concluída | `success` | `CheckCircle2` |
| Cancelada | `outline` neutral | `Ban` |

*Situation of a task* (`TaskSituation`, computed from the deadline; `on_schedule`, `due_today`, `overdue`, `on_time`, `late`). The days are written beside the word when the API gives them: "Atrasada · 2 dias", "Com atraso · 1 dia". A canceled task and one without a deadline have no situation badge.

| Situation | Variant | Icon | Meaning |
|---|---|---|---|
| Em dia | `outline` neutral | `CalendarClock` | open, deadline after today |
| Vence hoje | `warning` | `AlarmClock` | open, deadline today |
| Atrasada | `destructive` | `CalendarX2` | open, deadline before today |
| No prazo | `success` | `CalendarCheck` | concluded on or before the deadline |
| Com atraso | `warning` | `Clock` | concluded after the deadline |

*Priority* (`high`, `medium`, `low`): `outline` neutral with `ArrowUp` (**Alta**), `Equal` (**Média**), `ArrowDown` (**Baixa**). On the phone cards only Alta is drawn.

*Situation of an observation* (`ObservationSituation`; `ok`, `done`, `minor`, `moderate`, `severe`):

| Situation | Variant | Icon | Means |
|---|---|---|---|
| OK | `success` | `CheckCircle2` | what is good |
| Feito | `secondary` | `CheckCheck` | something done, not a problem |
| Leve | `info` | `CircleAlert` | tidying, weeding |
| Média | `warning` | `TriangleAlert` | dirt, breakage, a leak |
| Grave | `destructive` | `OctagonAlert` | risk of accident, grain loss, a machine stopped |

*A sector in the round:* **Falta visitar** (`warning`, `Footprints`), **Visitado hoje** (`success`, `CheckCircle2`), **Não precisa hoje** (`outline` neutral, `CalendarCheck`).

*The sector's score:* "Nota 3,5 de 5" is an `outline` neutral badge with `Star` and the number with one decimal and a comma ("5,0" for no deduction). It has no color band: the module defines none (Q127).

*Run of a routine:* **Pendente** (`outline` neutral, `CircleDashed`: today, not done), **Não feita** (`destructive`, `XCircle`: a past day, not done), **Feita** (`success`, `CheckCircle2`), **Feita em {dd/mm/aaaa} (atrasada)** (`warning`, `Clock`: concluded after its day).

**Staff** (employees, time clock, employee pay). Every badge has an icon and a word.

*Kind of an employee* (`EmploymentKind`; filter values `registered`, `day_laborer`): `outline` neutral, **Registrado** (`BadgeCheck`) and **Diarista** (`Sun`).

*Situation of an employee* (computed): **Ativo** (`success`, `CheckCircle2`) and **Desligado em {dd/mm/aaaa}** (`secondary`, `CircleSlash`), the same words for a diarista. While the last day is today or later the status is Ativo, and a line beside it says "Último dia: {data}" ("Fim: {data}" for a diarista).

*Marks of a punch, a day, and a sheet:*

| Mark | Variant | Icon | Meaning |
|---|---|---|---|
| Ajustado | `info` | `PencilLine` | a punch a manager added or changed |
| Desconsiderado | `secondary` | `EyeOff` | a punch a manager disregarded; it leaves the pairs and the hours |
| Jornada com mais de 12 horas | `warning` | `ClockAlert` | a pair over 12 hours; it counts in full and asks the manager to check (a forgotten Saída shows up this way) |
| Marcação incompleta | `warning` | `TriangleAlert` | an Entrada open for more than 24 hours; it counts nothing |
| Em andamento | `info` | `Timer` | an Entrada open for less than 24 hours |
| Mês fechado | `secondary` | `Lock` | the month was signed and closed |

A day with no punch is the text "Sem marcação" in `text-muted-foreground`, not a badge: without a schedule the system does not know whether he should come, and a diarista does not come every day. **The day's word**, which the server sends for a Registrado (`situation`), is an `outline` badge, on the sheet, on "Meu ponto", and, for who has no punch, on "Ponto do dia", where "Sem marcação" stays a text: Feriado (`Flag`), Folga (`Coffee`), Férias (`Plane`), Falta justificada (`CalendarCheck`), Falta (`CalendarX2`), and Sem marcação (`CircleDashed`; a day over that expected hours). No colour judges anyone, and only a person registers a "Falta". **Entrada** and **Saída** reuse the badges of the stock (`ArrowDownToLine`, `ArrowUpFromLine`, `outline` neutral). The icons may be aliases in the installed `lucide-react`.

*A payment to an employee:* **Registrado** (`success`, `CheckCircle2`) and **Cancelado** (`outline` neutral, `Ban`). Its conta uses the situations of the finance block (Em aberto, Parcial, Paga, and the mark Vencida). The type of a payment (Salário, Diária, Adiantamento (vale), Hora extra, Férias, 13º salário, Rescisão, Prêmio, Outros) is plain text, not a badge. The kind "Registrado" and the payment's "Registrado" are two families, in two lists that never share a row.

**Purchase requests** (procurement). Every badge has an icon and a word.

*Situation of a request* (`PurchaseRequestStatus`; the API's values in the filter are `waiting`, `quoting`, `awaiting_approval`, `approved`, `rejected`, `bought`, `canceled`):

| Situation | Variant | Icon | Meaning |
|---|---|---|---|
| Aguardando | `outline` neutral | `CircleDashed` | nothing quoted or decided yet |
| Em cotação | `info` | `Store` | at least one store quoted |
| Aguardando aprovação | `warning` | `Clock` | a store was chosen and the approver has not decided |
| Aprovado | `success` | `ThumbsUp` | approved; the purchase can be marked |
| Não aprovado | `destructive` | `XCircle` | the approver refused the choice; the buyer chooses again |
| Comprado | `success` | `CheckCircle2` | the purchase was marked |
| Cancelado | `outline` neutral | `Ban` | canceled with a reason; final |

*Marks that sit beside the situation and never replace it:* **Falta lançar** (`warning`, `FilePlus2`: bought, and the expense is not recorded in finance) and **Despesa desfeita** (`secondary`, `Undo2`: the expense was removed or canceled in finance; it also falls under "Falta lançar", so only this one is drawn). Both are drawn only for who deals with money (owner, or `quote:read`, `title:create`, or `input_purchase:create`).

*Marks on a quote in the comparison table:* **Menor preço** (`success`, `TrendingDown`: the store with the lowest total, a tie marks each; drawn only with two quotes or more), and, on the store of the choice, **Escolhida** (`info`, `CircleDot`: waiting for approval), **Aprovada** (`success`, `ThumbsUp`), or **Comprada** (`success`, `CheckCircle2`).

**Farming** (applications). Every badge has an icon and a word. The situation of an application in the stock (`StockStatus`; the API's filter values are `requested`, `posted`, `rejected`, `reversal_requested`, `canceled`), shown by the list, the application's page, and the filters. The stock's answer has the same variants and icons for every record that waits for it (a ticket, an application, a closing's sobra); the words follow the record ("No estoque" for a ticket, "Lançada no estoque" for an application and a sobra):

| Situation | Variant | Icon | Meaning |
|---|---|---|---|
| Aguardando o estoque | `info` | `Hourglass` | sent to the stock, waiting for its answer (transitional, static icon) |
| Lançada no estoque | `success` | `CheckCircle2` | the stock took the products out |
| Recusada pelo estoque | `destructive` | `XCircle` | the stock refused it; nothing left; needs a person ("Lançar de novo" or cancel) |
| Cancelando no estoque | `info` | `Hourglass` | the cancelation was asked, waiting for the stock (transitional, static icon) |
| Cancelada | `outline` neutral | `Ban` | canceled; the products are back; it does not count in the cost |

**Platform** (the admin area, `screens/admin/`). A company in the directory: **Ativa** (`success`, `CheckCircle2`), **Exclusão agendada** (`warning`, `CalendarClock`), **Removida** (`secondary`, `Archive`); API `active`, `purge_scheduled`, `removed`. Its kind is the `outline` neutral **Fazenda** or **Cerealista** of the company switcher. A backup: **Em dia** (`success`, `CheckCircle2`), **Atrasado** (`destructive`, `TriangleAlert`), **Sem consulta** (`destructive`, `CloudOff`: the bucket could not be listed); API `on_time`, `late`, `unreachable`. A restore test: **Funcionou** (`success`, `CheckCircle2`) or **Falhou** (`destructive`, `XCircle`); API `worked`, `failed`.


**Cameras** (`screens/monitoring/`, #85; texts provisional until the user approves). A camera's status, derived by the API (`status.state`): **Online** (`success`, `Wifi`) and **Offline** (`destructive`, `WifiOff`); a value the screen does not know is **Status desconhecido** (`outline` neutral, `CircleHelp`). A camera that never connected is Offline, with the line "Ainda não conectou." (no badge of its own). The player's own badges sit on the video: **Ao vivo** (`success`, `Radio`) over WebRTC and **Ao vivo · modo compatível** (`info`, `Radio`) over HLS (`screens/monitoring/live-player.md`). In the permissions matrix, the camera permissions carry **Ainda não ligadas** (`info`, `VideoOff`) while the video server is not configured (6.10, Q164).
