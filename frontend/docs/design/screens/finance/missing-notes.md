# Purchases waiting for the producer's note

**Where:** a block on `/financeiro/impostos-retidos`, one notice on `/financeiro/contas-a-pagar/{id}`, and one on `/comercial/compras/{id}`; no page and no menu entry of its own · **Users:** financial clerk, purchasing clerk, owner · **Permission:** `purchase:read`, which the page already needs; "Anexar nota" needs `invoice:create`, "Abrir a guia" needs `title:read`; "Reter o imposto" needs `purchase:update` and `withholding_tax:read` · **Company kinds:** grain merchant only

Rules: `docs/product/features/withholding-guides-history.md` (AC-1 to AC-11, AC-40). Extends `withholdings.md`, `title.md`, `purchase.md`, and `purchase-withholding-form.md`. The screen computes no money: it shows what the API sends. A **guide** is a month's withheld-tax conta.

## 1. Impostos retidos: block "Compras à espera de nota"

On the "Retenções" tab, between `SectionNav` and the page's filters. It is above them because they don't apply to it: it is by guide, not by period.

```
| Compras à espera de nota                                                      |
| 14 compras · R$ 2.412,30 de imposto · 2 guias                                 |
| Confira se a nota do produtor já existe e ainda não foi anexada. Uma compra   |
| respondida “Tem nota” fica aqui até a nota ser anexada.                       |
| [ Guias: A pagar v ]  [ Mês: Todos v ]                                        |
| v Funrural retido em 11/2026 · vence 18/12/2026 · 3 compras · R$ 586,80       |
|   Ainda dá tempo de conferir: vence em 8 dias.              Abrir a guia      |
|   Compra          Produto  Valor da compra  Imposto          Resposta         |
|   Pedro           Soja     R$ 20.000,00     Funrural · 1,63% Tem nota         |
|   03/11/2026                                R$ 326,00            [Anexar nota]|
| > Funrural retido em 12/2026 · vence 20/01/2027 · 11 compras · R$ 1.825,50    |
| Há também 27 compras sem nota em guias já pagas.  Ver essas compras           |
```

- Summary line: distinct purchases, tax amount and number of guides of what the two filters select. A purchase with two taxes counts once here and is in each tax's guide (AC-4).
- One `Collapsible` per guide, earliest due date first. The first starts open, also after a filter changes. Its rows are read when it opens, 20 at a time, oldest first, with "Mostrar mais (mais 11)".
- "Anexar nota" is the one of the purchase's page (`attachHref`), and comes back to this block with that guide open.
- The list writes nothing and blocks no payment. It is read again on each visit: attaching a note takes the purchase out of it.

| Control | Options (default first) | URL | API |
|---|---|---|---|
| "Guias: A pagar" | A pagar; Já pagas | `nota_guias=pagas` | `guides=open\|paid` |
| "Mês: Todos" | "Todos os meses", then the months of `meta.months` ("11/2026") | `nota_mes=2026-11` | `competence=2026-11-01` |
| (the link of the conta) | opens that guide and focuses its header; a filter change clears it | `nota_guia={conta's id}` | none |

"Limpar filtros" of the page doesn't touch these, and these don't touch the list below.

### Under the guide's header, outside the trigger

| Guide | Line |
|---|---|
| to pay, due in 2 days or more | "Ainda dá tempo de conferir: vence em {n} dias." |
| due tomorrow / today | "Ainda dá tempo de conferir: vence amanhã." / "…: vence hoje." |
| overdue | badge "Vencida" |
| paid | badge "Guia paga" |

### States

| State | What the user sees |
|---|---|
| Loading | the heading at once and a `Skeleton`; the rest of the page loads on its own |
| Loading a guide's rows | 3 skeleton rows inside it |
| Loading again | `opacity-60`, `aria-busy` |
| Empty, "A pagar" | "Nenhuma compra à espera de nota nas guias a pagar.", one line, no filters. With paid ones waiting, the line "Há também…" stays |
| Empty, "Já pagas" | "Nenhuma compra à espera de nota nas guias já pagas." and "Ver guias a pagar" |
| Empty by month | "Nenhuma compra à espera de nota em {mm/aaaa}." and "Ver todos os meses" |
| Error of the block, or of one guide's rows | `Alert` with the API's message and "Tentar de novo" in its place; the rest still works |
| Error on "Mostrar mais" | the rows already shown stay; the `Alert` is under them |
| 404 | the block isn't drawn |

"Há também {n} compras sem nota em guias já pagas." ("1 compra") and "Ver essas compras" show only in "A pagar". In "Já pagas" the text under the summary starts with "Estas guias já foram pagas. Anexar a nota não muda o valor pago." (question M-1).

## 2. The conta of a guide (AC-5)

A second `Alert` (`warning`, `role="status"`) right after the notice of a month's tax, only when `waiting_for_note.purchases_count` is above zero:

| Case | Text |
|---|---|
| something to pay | "1 compra desta guia está à espera de nota ({R$}). Confira antes de pagar." / "{n} compras desta guia estão à espera de nota ({R$}). Confira antes de pagar." |
| paid (question M-2) | the first sentence only |

Link "Ver as compras" (with `purchase:read`): `/financeiro/impostos-retidos?nota_guia={id}#compras-a-espera-de-nota`, plus `nota_guias=pagas` when paid. It never disables "Dar baixa". No bell, e-mail or WhatsApp (AC-40).

## 3. The purchase: a note that arrived late (AC-7 to AC-11)

One `Alert` (`role="status"`) right under the status block, before "A compra", from `late_note` of `GET /purchases/{id}`. Without the field the page is as before. It can't be dismissed, and linking the note changes nothing by itself. The page reads the purchase again each time it opens, so the alert is there on the way back from "Anexar nota"; while the link is still being processed, it comes on the next read.

**`offer`: the producer isn't paid** (`info`; the sentence starts with the title, so its `h2` "A nota desta compra chegou" is hidden):

| Case | Text | Action |
|---|---|---|
| one tax | "A nota desta compra chegou. Com ela, o Funrural (1,63%) seria de R$ 163,00, e o produtor receberia R$ 9.837,00 em vez de R$ 10.000,00." | "Reter o imposto" |
| two or more | "A nota desta compra chegou. Com ela, os impostos (Funrural 1,63%, PIS 0,20%) seriam de R$ 183,00, e o produtor receberia R$ 9.817,00 em vez de R$ 10.000,00." | "Reter os impostos" |
| no price yet (`withheld_total` is `null`) | "A nota desta compra chegou. O valor é calculado quando a compra tiver preço." | the same button |
| the month is closed (`closed_month`) | the text above, then "O mês 11/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês." | none |
| without `purchase:update` or `withholding_tax:read` | the text above | none |

The button opens the purchase's taxes page with `?nota=sim` (`purchase-withholding-form.md`): "Sim, tem nota" and the producer's taxes start chosen, as if by hand, and nothing is saved before "Salvar". Without the offer the page ignores `nota`; with a baixa registered meanwhile it is locked, as today.

**`paid`: after any baixa or compensation on the producer's conta** (`warning`, title "A nota chegou depois do pagamento", no action):

- "O Funrural (1,63%) desta compra, R$ 163,00, não foi retido. O sistema não cobra, não credita e não muda nada sozinho: confira com o contador."
- two or more: "Os impostos (Funrural 1,63%, PIS 0,20%) desta compra, R$ 183,00, não foram retidos. O sistema não cobra, não credita e não muda nada sozinho: confira com o contador."

## Phone and accessibility

- 320 px: the filters are stacked, full width. The guide's header has the description, "vence…" and the counts on a line each. Each purchase is a card that ends with "Anexar nota", full width, 44 px. "Reter o imposto" is full width.
- Section with `h2` (id `compras-a-espera-de-nota`); each trigger is a `button` inside an `h3`. Each table has a hidden `caption` "Compras à espera de nota da guia {descrição}"; "Anexar nota" has the hidden suffix " da compra de {produtor} em {data}".
- After a filter changes, "{n} compras à espera de nota" is announced. The buttons that leave the screen when used ("Ver essas compras", "Ver guias a pagar", "Ver todos os meses") hand the focus to the `h2`; "Mostrar mais" hands it to the first new row's link.

## Defaults waiting for the user

| # | Question (pt-BR) | Built |
|---|---|---|
| M-1 | Numa guia já paga, a lista deve dizer que anexar a nota não muda o valor pago? | sim |
| M-2 | Na conta de uma guia já paga, o aviso ainda diz "Confira antes de pagar"? | não: já foi paga |
| Q-2 | Aviso no sino antes do vencimento? | não |
