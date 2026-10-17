# Patterns: badges (section 6.9)

### 6.9 Badges

`Badge` with an icon (16 px) and a word. Never color alone.

| Variant | Look | Used for |
|---|---|---|
| `outline` neutral | `border`, `text-foreground` | partner types, the company kind, counts |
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
| Fora do estoque | `outline` neutral | `CircleSlash` | `skipped` | never goes to the stock: pesagem avulsa, no product, or a net weight of 0 |
| Aguardando vínculo | `warning` | `Link2Off` | `awaiting_links` | the product or the producer is not linked to the system yet; needs a person |
| Aguardando o estoque | `info` | `Hourglass` | `requested` | sent to the stock, waiting for its answer (transitional) |
| No estoque | `success` | `CheckCircle2` | `posted` | the stock recorded the entry or exit |
| Recusado pelo estoque | `destructive` | `XCircle` | `rejected` | the stock refused it; needs a person |
| Desfazendo no estoque | `info` | `Hourglass` | `reversal_requested` | the reversal was asked, waiting for the stock (transitional) |
| Lançamento desfeito | `secondary` | `Undo2` | `reverted` | the stock reversed it; the ticket no longer counts |

The two marks of a ticket are `outline` neutral badges that sit beside the situation and never replace it: **Corrigido** (`PencilLine`; the ticket has at least one correction) and **Avulsa** (`Truck`; pesagem avulsa). The icons of the transitional statuses are static (no spin), so nothing moves under reduced motion.

**Finance** (contas, operations, contracts). The words are the business's; every badge has an icon.

*Situation of a conta a pagar or a conta a receber* (computed from its parcelas; the API's filter values are `open`, `overdue`, `settled`). A parcela uses the same three situations.

| Situation | Variant | Icon | Meaning |
|---|---|---|---|
| Em aberto | `outline` neutral | `CircleDashed` | nothing settled yet |
| Parcial | `info` | `CircleDotDashed` | part of it settled |
| Paga (a pagar) or Recebida (a receber) | `success` | `CheckCircle2` | every parcela settled |

The mark **Vencida** (`destructive`, `CalendarX2`) sits beside the situation when a parcela that is not settled has a due date before today (Brasília time). It never replaces the situation, the same way "Corrigido" never replaces a ticket's. The API gives it as `overdue` (on the conta and on each parcela). A conta whose operation was undone but which kept a baixa (`origin_status` is `reverted`) carries the badge **Desfeita** (`secondary`, `Undo2`) beside its situation in the lists of contas, as the operations do.

*Situation of a purchase, a sale, or a withdrawal* (`CommercialStatus`). The word of "pending" and "priced" follows the record, because what is missing is different in each:

| API value | Compra | Venda | Retirada | Variant | Icon |
|---|---|---|---|---|---|
| `pending` | Sem preço | Pendente | Sem taxa | `warning` | `Clock` |
| `priced` | Precificada | Precificada | Taxa definida | `success` | `CheckCircle2` |
| `canceled` | Cancelada | Cancelada | Não cobrada | `outline` neutral | `Ban` |
| `reverted` | Desfeita | Desfeita | Desfeita | `secondary` | `Undo2` |

**Desfeita** means the stock undid the movement but the conta already had a baixa, so finance kept both for a person to settle by hand (`docs/stock-and-pricing.md`, step 5). A purchase of supplies (`InputPurchaseStatus`) is Registrada (`success`, `CheckCircle2`), Cancelada, or Desfeita, with the same variants.

*Contracts.* The kind is an `outline` neutral badge: **Compra** (`ShoppingCart`) or **Venda** (`BadgeDollarSign`); API values `purchase` and `sale`. The situation: **Aberto** (`success`, `CircleDot`) or **Encerrado** (`secondary`, `Lock`). The pricing: a fixed price is written as the price ("R$ 65,00 / sc"); **A fixar** is an `info` badge (`CircleHelp`). The margin has two marks: **Parcial** (`warning`, `TriangleAlert`) while a side is not fully priced, and **Preço a fixar** (`info`, `CircleHelp`) when a side has nothing priced and there is no margin to show.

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
| A brokerage with no payment date | **Sem data** | `warning` | `CalendarX2` | "a pagar, sem data": the commissions wait for a date, and no conta exists yet |
| A partner's payment account | **Principal** | `default` | `Star` | the account used by default |

**Corretor** is a partner type, an `outline` neutral badge like the others (6.9, the first table); its API value is `broker`.

*Freight.* **CIF** and **FOB** are `outline` neutral badges (`Truck`), with the meaning in `title`/`abbr`: "CIF: o vendedor paga o frete" and "FOB: o comprador paga o frete".

*Accounts and categories.* **Banco** (`Landmark`) and **Caixa** (`Wallet`) are `outline` neutral. **Despesa** (`ArrowUpFromLine`, money leaves) and **Receita** (`ArrowDownToLine`, money comes in) are `outline` neutral; they use the same two icons as Saída and Entrada because the direction of the money is the same. **Do sistema** (`secondary`, `Lock`) marks a category the system uses for its own contas.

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

*Purging a company and its export:* **Será apagada em {dd/mm/aaaa HH:mm}** (`warning`, `CalendarClock`) and **Preparando o arquivo** (`info`, `Hourglass`) for a removed company's request; an export is **Preparando** (`info`, `Hourglass`), **Pronto** (`success`, `CheckCircle2`), or **Expirado** (`secondary`, `FileX`).
