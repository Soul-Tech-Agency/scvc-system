# Uma retirada

**Route:** `/comercial/retiradas/{id}` · **Layout:** App · **Users:** the office clerk and the grain buyer (set the fee, say a retirada is not charged), the owner or manager · **Permission to open:** owner or `withdrawal:read`; the actions need `withdrawal:update` · **Company kinds:** both; a farm sees it read-only, without the fee ("On a farm" below; company-kinds.md)

Rules: `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Withdrawal, Purchase and Sale usecases, The stock and the money), `backend/crates/finance/docs/board-price-and-settings.md` (Settings), `backend/crates/finance/docs/stock-and-pricing.md` (Applying a movement step 4 and 5, Titles), `backend/crates/inventory/docs/transfers-and-reversals.md` (Reversing a movement). Contract: `src/infra/http/withdrawal.rs` (`finance_withdrawal_get`, `finance_withdrawal_update`, `finance_withdrawal_cancel`). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9 (finance), 6.15 (operations that follow the stock), 7.1, 7.2, 8, 9.

## Purpose

Show one retirada completely and say, in one block at the top, whether the fee was charged and what conta it made. A retirada is a producer taking his own grain out; the fee is the drying and cleaning fee per saca. The page does two things while the conta has no baixa: **define the fee** (when the company had none, or when this retirada needs another) and **not charge it**.

It follows the anatomy of 6.15.

## Layout

Desktop, a retirada with the fee defined:

```
+------------------------------------------------------------------------------+
| Retiradas / Retirada de Milho                                                |
|                                                                              |
| Retirada de Milho  [Taxa definida]                       [Mais ações v]      |
| João da Silva · 14/10/2026                                                   |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (v) Taxa definida                                                        | |
| |     A retirada está registrada: R$ 900,00 a receber de João da Silva,    | |
| |     com a taxa de R$ 3,00 por saca.                                      | |
| |     Ver a conta a receber                         [ Definir taxa ]       | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| A retirada                                                                   |
|   Produtor     João da Silva                                                 |
|   Produto      Milho                                                         |
|   Safra        Milho 2025                                                    |
|   Quantidade   300,00 sc  (18.000 kg)                                        |
|   Data         14/10/2026                                                    |
|   Taxa         R$ 3,00 / sc                                                  |
|   Valor        R$ 900,00                                                     |
|   Origem       Ticket 48213                                                  |
|                                                                              |
| No financeiro e no estoque                                                   |
|   Conta a receber  Taxa de secagem e limpeza de Milho em 14/10/2026 · vence em 14/10/2026 [Em aberto] |
|   Movimento        Ver o movimento                                           |
|   Ticket           Ver o ticket 48213                                        |
|                                                                              |
| Como corrigir                                                                |
|   Esta retirada veio de um ticket da balança. Para desfazer, desfaça o       |
|   lançamento no ticket.                                  [ Ver o ticket ]    |
|                                                                              |
| Ver o histórico desta retirada                                               |
+------------------------------------------------------------------------------+
```

`max-w-3xl`. The title is "Retirada de {produto}". Phone (360 px): the status block first (`text-base`, buttons full width), the pairs stack.

**Sócios sem taxa (#123):** the sócio badge in the header, the status block "Sócio · sem taxa", the second sentence of a fee set by hand, the rows, "Como corrigir" and the audit note of "Definir taxa" on a sócio's withdrawal are in `shareholder-withdrawal-exemption.md`, section 4.

**Contrato de sócio (#75):** the row "Contrato de sócio" in "A retirada", the menu items "Ligar a contrato de sócio", "Trocar" and "Desligar", and their dialog are in `partner-contract-link.md`.

**On a farm** (user, 2026-12-29): the same page, read-only, with nothing about the fee.

| Part | What a farm sees |
|---|---|
| Badge and status block | **Registrada** (`success`, `CircleCheck`): "O grão deste produtor saiu do estoque da fazenda." and, when `uncovered_quantity` is above 0, "Na hora da saída, {x} sc passaram do saldo do produtor. Se ele ainda dever, a dívida está em Dívidas de grão." **Cancelada** (`default`, `Ban`): "Esta retirada foi cancelada. O movimento dela mostra se o grão voltou ao estoque." and the link "Ver o movimento". **Desfeita**: as below |
| A retirada | without "Cobrada", "Taxa" and "Valor", and without the actions of "Contrato de sócio"; "Grão a comprar", here and in the badge, is "Além do saldo" (a farm buys no grain) |
| No financeiro e no estoque | only when the retirada has a conta (`title_id`) |
| Como corrigir | only the row of its origin (the way to the movement), "Nada a corrigir." or the one of Desfeita |
| Actions | none; the menu has only the links |

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the status block, with `AlertTitle` as an `h2`), `Badge` (6.9), `LabeledValue` (`dl`), `Quantity`, `Money`, `DateTime`, `Button`, `DropdownMenu`, `Dialog` (the fee), `ConfirmDialog` (`simple`: não cobrar), `MoneyInput`, `Skeleton`, `RequirePermission`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Retiradas / Retirada de {produto}"; below 640 px a single link "Retiradas" |
| Title | "Retirada de {produto}" |
| Badge | the situation (6.9: Sem taxa, Taxa definida, Não cobrada, Desfeita); beside it **Grão a comprar** (`outline`, `Info`) when none of the grain was his and the retirada is Sem taxa or Taxa definida |
| Description | "{produtor} · {data}" |
| Menu "Mais ações" | "Definir taxa" (owner or `withdrawal:update`; Sem taxa or Taxa definida, with something to charge or a conta; disabled with "A cobrança já tem baixa." when it has one); "Ver o ticket" (owner or `ticket:read`); "Ver o movimento" (owner or `movement:read`); "Ver conta a receber" (owner or `title:read`); "Ver histórico" (owner or `change_record:read`); a `Separator`; "Não cobrar" (owner or `withdrawal:update`, `text-destructive`; Sem taxa or Taxa definida; disabled with "A cobrança já tem baixa." when it has one) |

The header has no button of its own: "Definir taxa" is the status block's button (and an item of the menu), so the page has one primary button at every width.

## The status block

One block, always first; its title is the situation's word with the hidden prefix "Situação: ". The variant follows 6.15.

| Situation | Sentence | Buttons |
|---|---|---|
| Sem taxa | "A retirada ainda não tem taxa, então não gerou conta a receber." then "O que falta:" and the list "A taxa de secagem e limpeza por saca." When the company has no default fee, a line adds "A taxa padrão ainda não foi definida em Configurações." with the link "Definir a taxa padrão" for an owner (to `/financeiro/configuracoes`), or "Peça a um dono da companhia para definir a taxa padrão." for the others | "Definir taxa" (`default`; owner or `withdrawal:update`) |
| Taxa definida, value above zero | "A retirada está registrada: {valor} a receber de {produtor}, com a taxa de {taxa} por saca." and the link "Ver a conta a receber" | "Definir taxa" (`outline`; unless the conta has a baixa) |
| Taxa definida, value zero | "A taxa é R$ 0,00, então não há cobrança." | "Definir taxa" (`outline`) |
| Não cobrada | "Esta retirada não é cobrada. A conta a receber foi desfeita." | none |
| Isenta pelo contrato de serviço (`charged_quantity` 0 with `waived_quantity` above 0, #84 W1) | "A taxa de secagem e limpeza não foi cobrada: as {x} sc saíram dentro do saldo de isenção do contrato de serviço {número}." ("…de um contrato de serviço." without `service_contract:read`) and the link "Ver o contrato". A partly waived retirada keeps its Sem taxa or Taxa definida sentence, on the charged sacas, plus "{isenta} sc saíram com isenção do contrato de serviço {número}." (`service-contract-waiver.md`, section 4) | none (the allocations never change) |
| Larger than the producer's balance (`uncovered_quantity` above 0, EST-18, user 2026-12-30) | the sentence of its situation, the fee "sobre {cobrada} sc", then "Na hora da saída, {x} sc passaram do saldo do produtor e não pagam a taxa. Se ele ainda dever, a dívida está em Dívidas de grão." (what happened then: the debt may be paid by now) | as its situation |
| Grão a comprar (none of the grain was his) | `info`, title "Grão a comprar", with the sentence above only | none |
| Desfeita | `warning`: "O estoque desfez o movimento desta retirada, mas a conta a receber já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la." and the link "Ver a conta a receber" | none |

## Content below the block

### A retirada

| Label | Content | API field |
|---|---|---|
| Produtor | the name as a link to `/parceiros/{producer_id}` (with `partner:read`); "Produtor removido" when `producer_name` is `null` | `producer_id`, `producer_name` |
| Produto | the name as a link to `/estoque/produtos/{product_id}` (with `product:read`); "Produto removido" when `product_name` is `null` | `product_id`, `product_name` |
| Safra | the name as a link to `/estoque/safras/{harvest_id}` (with `harvest:read`), "Sem safra" (`harvest_id` is `null`), or "Safra removida" (`harvest_id` is set and `harvest_name` is `null`) | `harvest_id`, `harvest_name` |
| Quantidade | `Quantity` in sacas with the kilos beside it | `quantity` |
| Isenta (#84 W1) | only when `waived_quantity` is above 0: the sacas that left within a service contract's waiver balance, with " · contrato de serviço {número}" (a link) per allocation for a caller with `service_contract:read` (one line per contract, in `position` order); "por contrato de serviço" without it. Details in `service-contract-waiver.md`, section 4 | `waived_quantity`, `waiver_allocations[]`, `waived_by_service_contract` |
| Grão a comprar (EST-18) | only while Sem taxa or Taxa definida and `uncovered_quantity` is above 0: the sacas that passed his balance | `uncovered_quantity` |
| Cobrada (#84 W1) | only when "Isenta" or "Grão a comprar" shows: the sacas the fee applies to ("0,00 sc" when there are none) | `charged_quantity` |
| Data | `withdrawn_on` | `withdrawn_on` |
| Taxa | `Money` with `per="sc"`; "—" while Sem taxa | `charge.fee_per_sack` |
| Valor | `Money` | `charge.value` |
| Origem | "Ticket {ticket_scale_code}" (a link with `ticket:read`) or "Saída manual" (no `ticket_id`) | `ticket_id`, `ticket_scale_code` |

### No financeiro e no estoque

| Label | Content | API field |
|---|---|---|
| Conta a receber | the description as a link to `/financeiro/contas-a-receber/{title_id}`, "vence em {title_next_due_on}", and the situation badge. "Ainda não há: ela nasce quando a taxa for definida." while Sem taxa; "Não há: a taxa é R$ 0,00." for a zero fee; "Não há: o grão a comprar não paga a taxa." when none of the grain was his; when Não cobrada, the reversed conta with the badge "Estornada", or "Nada a receber: a retirada não é cobrada." when the API sends no `title_id` | `title_id`, `title_description`, `title_amount`, `title_status`, `title_overdue`, `title_next_due_on`, `title_has_settlements` |
| Movimento | "Ver o movimento" (a link to `/estoque/movimentos/{movement_id}` with `movement:read`) | `movement_id` |
| Ticket | "Ver o ticket {ticket_scale_code}" (a link to `/balanca/tickets/{ticket_id}` with `ticket:read`; a grain merchant only) | `ticket_id`, `ticket_scale_code` |

### Como corrigir

| The retirada | Text | Action |
|---|---|---|
| Sem taxa | "Defina a taxa para gerar a conta a receber, ou diga que esta retirada não é cobrada." | "Definir taxa", "Não cobrar" |
| Taxa definida | "Você pode mudar a taxa ou deixar de cobrar enquanto a conta não tem baixa." | "Definir taxa", "Não cobrar" |
| Taxa definida, and the conta has a baixa | "A conta a receber já tem baixa. Para mudar a taxa, estorne a baixa antes." | the link "Ver a conta a receber" |
| Nothing to charge (`charged_quantity` 0) and no conta (`title_id` `null`) | only the row of its origin, below | none: "Definir taxa" and "Não cobrar" are hidden, in the menus too |
| From a ticket | "Esta retirada veio de um ticket da balança. Para desfazer, desfaça o lançamento no ticket: o financeiro cancela a retirada e estorna a conta a receber." | the link "Ver o ticket" (with `ticket:read`; without it the text stays and there is no link) |
| From a manual exit | "Esta saída foi registrada à mão. Para desfazer, abra o movimento e use Estornar." | the link "Ver o movimento" (with `movement:read`) |
| Não cobrada | "Nada a corrigir." | none |
| Desfeita | "Estorne as baixas da conta a receber." | the link "Ver a conta a receber" |

## Dialog: Definir taxa

```
+--------------------------------------------------------------+
| Definir a taxa da retirada de Milho                     [x]  |
| João da Silva · 300,00 sc · 14/10/2026                       |
|                                                              |
| Taxa de secagem e limpeza                                    |
| [ R$ 3,00 ] por saca                                         |
| A taxa padrão da companhia é R$ 3,00 por saca. Mude só       |
| nesta retirada, por exemplo para não cobrar o grão que o     |
| produtor comprou para retirar.                               |
|                                                              |
| Valor: R$ 900,00. A conta a receber vence em 14/10/2026.     |
|                                                              |
|                         [ Cancelar ] [ Definir taxa ]        |
+--------------------------------------------------------------+
```

`sm:max-w-md`. Below 640 px it is full width at the bottom, with rounded top corners and a stacked footer, the confirm on top (6.4).

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Taxa de secagem e limpeza | `MoneyInput` with the addon "por saca", zero allowed | yes | the retirada's current fee, else the company's default, else empty | "Informe a taxa. Use R$ 0,00 para não cobrar." | `fee_per_sack` (cents) |

- **The line under the field** is the value (`valueOf`, 7.1) and the due date, which is the retirada's date. When only part is charged: "Valor: {cobrada} sc × {taxa} = {valor}.", then "{x} sc são grão a comprar e não entram no valor." for the part that passed his balance (the waived part: `service-contract-waiver.md`, section 4). With R$ 0,00: "Com taxa de R$ 0,00 não há conta a receber." (the module makes no conta for a value of zero). When the retirada already has a conta and saving gives it another value, a second line says it, also in the polite status: "A conta a receber muda de R$ 900,00 para R$ 750,00.", or "A conta a receber de R$ 900,00 será removida." when nothing is left to charge. **A load that left two harvests** is valued whole by the API and its last part takes what is left, so its conta can be one cent away from the sum of the screen: with the fee it already has, that cent shows the value of the conta and no second line, and with another fee a retirada of a ticket says "cerca de" when the charged sacas times the fee do not end in whole cents ("Valor: cerca de R$ 4,33.", "…para cerca de R$ 4,33."); a value in whole cents is said as it is. It is a preview; the API values the retirada and makes or updates the conta.
- **The default** is read from the settings (any member can read them). The filled fee is selected when the dialog opens, when the default arrives and on the first click or tap, so what is typed replaces it (2026-12-24); a fee typed, or cleared, before the default arrives stays. When the company has none, the helper says "A companhia ainda não definiu a taxa padrão. Você pode defini-la em Configurações." (a link for an owner).
- **Zero and "Não cobrar" both end with no conta,** but they read differently in the list: a fee of R$ 0,00 keeps the retirada as "Taxa definida", and "Não cobrar" marks it "Não cobrada".
- Autofocus: the fee. Enter submits.

| Action | What it does | Call |
|---|---|---|
| Definir taxa (submit; pending "Salvando…") | on 200 the dialog closes, toast "Taxa definida.", the page asks for the retirada again; the conta is made or updated by the API, and removed when the fee is 0. The fee the retirada already has is sent too: the API puts a conta that is out of step right, and changes nothing otherwise | `PATCH /withdrawals/{id}` with `fee_per_sack` (cents, 0 or more; the only field, any other is a 400) (`finance_withdrawal_update`) |
| Cancelar, `X`, Esc | closes with no question | none |

**A withdrawal reread with the dialog open** ("Atualizar" after a `conflict`, or a reread behind, 2026-12-24): a fee the person did not type takes the reread one; a typed fee stays, with "Hoje: R$ 3,00 por saca" under the field when it differs. When the withdrawal cannot be read the alert stays.

Errors: `title_has_settlements` ("A conta já tem baixas. Estorne as baixas antes.") as an `Alert` destructive inside the dialog: the API's message and the line "Estorne a baixa da conta a receber antes de mudar a taxa." with the link "Ver a conta a receber"; `withdrawal_undone` ("Esta retirada foi cancelada ou desfeita.") as an `Alert` with "Atualizar", which reads the retirada again; 409 `conflict` as an `Alert` with "Atualizar"; the rest as in section 9.

## Não cobrar (`ConfirmDialog`, `simple`)

```
+--------------------------------------------------------------+
| Não cobrar esta retirada?                                    |
| A retirada fica marcada como não cobrada e a conta a receber |
| dela é estornada. O estoque não muda. Só é possível enquanto |
| a conta não tem baixa.                                       |
| Esta ação não pode ser desfeita. Se você pode precisar       |
| cobrar depois, use Definir taxa com R$ 0,00.                 |
|                                                              |
|                     [ Cancelar ] [ Não cobrar ]              |
+--------------------------------------------------------------+
```

- **No way back** (2026-12-30): the API refuses any later change of a retirada marked so (`withdrawal_undone`), while a fee of R$ 0,00 can still be changed, so the window points to it. The conta is not deleted: it stays in the list as Estornada.
- The confirm is `destructive`: "Não cobrar"; pending "Salvando…", both buttons disabled.
- **Success:** toast "Retirada não cobrada."; the badge becomes Não cobrada. The answer of a cancel carries every name as `null`, so the page reads the retirada again. **Error:** `title_has_settlements` and `withdrawal_undone` as an `Alert` inside the dialog, as above; the rest as in section 9.
- Call: `POST /withdrawals/{id}/cancel` (`finance_withdrawal_cancel`; needs `withdrawal:update`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the retirada with its charge, conta, and movement | `GET /withdrawals/{id}` (`finance_withdrawal_get`) |
| Definir taxa | the dialog above | `PATCH /withdrawals/{id}` |
| Não cobrar | the confirmation above | `POST /withdrawals/{id}/cancel` |
| Ver o ticket; Ver o movimento; Ver a conta; Ver histórico | navigate | none |

## What the response carries

As built (flat names; Q34 answered):

| Part | Fields |
|---|---|
| Retirada | `id`, `movement_id`, `ticket_id`, `ticket_scale_code`, `producer_id`, `producer_name`, `product_id`, `product_name`, `harvest_id`, `harvest_name`, `quantity`, `waived_quantity`, `uncovered_quantity`, `charged_quantity`, `withdrawn_on`, `status`, `charge: { fee_per_sack, value }` or `null`, `created_at` |
| Conta | `title_id`, `title_description`, `title_amount`, `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count`, `title_has_settlements` (all `null` without one) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; then the skeleton of the status block and of a `dl` |
| Loaded | as in the layout |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para retiradas" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A name the member may not open | plain text instead of the link |
| Success | the toasts of the actions and the new state of the page |

## Responsive

360 px as above. Dialogs are full width at the bottom, with rounded top corners and stacked footers. The menu opens as a normal dropdown with items at least 44 px high.

## Accessibility

- `h1` "Retirada de Milho" (`<title>` "Retirada de Milho · {APP_NAME}"); the status block title and the sections are `h2`; the pairs are `dl`.
- The situation is a word with an icon in the block and in the header; the block's variant color is a second signal. The list "O que falta" is a real list.
- Disabled items keep their reason as visible text. Dialogs return focus to the button that opened them, or to the status block's heading when that button is gone.

## Acceptance criteria covered

None (no feature spec). Derived from `Withdrawal`: `charge` starts as the default fee and can change while the conta has no baixa; without a fee it is Pending; a retirada valued at 0 makes no conta; `cancel` removes the conta when it has no baixa; a retirada is undone by reversing its movement, and the conta is removed, or kept with the retirada marked Reverted when it has a baixa.

## Open points

- Names, the charge, and the conta (Q34) are answered by the API as built. A conta kept by an undone retirada (Q38) is open in `design-system.md`, 14.2.

## Warnings before saving (AV-11)

Inline, warning color with the `TriangleAlert` icon and text (`components/shared/warning-note.tsx`); never blocks saving and takes no focus.

- "Não cobrar esta retirada?": "Se o grão não saiu de fato, é preciso desfazer a saída ou registrar um ajuste.", part of the dialog's description.

With `movement:create`, the cancel dialog links the exit to undo: "Ir para o ticket da saída" (`ticket:read`), or "Ir para o movimento da saída" (`movement:read`) when there is no ticket.
