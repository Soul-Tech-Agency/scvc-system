# Retiradas de sócios sem taxa (#123)

**Routes:** `/financeiro/configuracoes#socios` (the switch), `/comercial/retiradas` (the badge and the filter "Sócio"), `/comercial/retiradas/{id}` (the badge, the status block, the fee dialog) · **Layout:** App · **Users:** the owner (turns the switch on or off, reads who was exempt), the office clerk (sets a fee by hand when there is a reason, works through the old sócio withdrawals that still carry a fee) · **Permissions:** the switch, owner only (every member reads it); the withdrawal screens as today (`withdrawal:read`, `withdrawal:update` for the fee) · **Company kinds:** grain merchant only, like the two screens it changes

Spec: `docs/product/features/shareholder-withdrawals-fee-free.md` (ready, Q-1..Q-6 answered 2026-12-02). ADR: `docs/adr/0039-shareholder-withdrawals-fee-free.md`. Rules: `backend/crates/finance/docs/purchases-sales-withdrawals.md` (Sócios fee-free), `board-price-and-settings.md` (Settings). Screens it extends: `settings.md`, `withdrawals.md`, `withdrawal.md`. Patterns: 6.9 (badges), 6.15 (status block), 6.16, 7.1, `components.md` (`Switch`).

This file holds only what #123 adds; everything else on those screens is unchanged.

## API it reads

| Where | Field or parameter | Meaning |
|---|---|---|
| `GET`/`PATCH /finance/settings` | `shareholder_withdrawals_fee_free: boolean` | the switch; `PATCH` owner only; absent = unchanged |
| `GET /withdrawals`, `GET /withdrawals/{id}` | `fee_exemption: "shareholder" \| null` | the withdrawal was exempt as a sócio at its creation; never changes afterwards |
| `GET /withdrawals` | `fee_exemption=shareholder` | only the exempt ones |
| `GET /withdrawals` | `shareholder_with_fee=true` | not canceled and not undone (Não cobrada and Desfeita are left out, Q26 (b), user 2026-12-02 16:02), the producer is a sócio **now**, fee value above 0 (the office's worklist) |

**Derived on screen, not sent by the API** (ADR 0039 D3):

| Case | Rule | Name used below |
|---|---|---|
| Exempt | `fee_exemption = "shareholder"` and `charge.fee_per_sack = 0` | **sem taxa** |
| Fee set by hand | `fee_exemption = "shareholder"` and `charge.fee_per_sack > 0` | **taxa manual** |

A canceled or undone exempt withdrawal keeps its situation badge (Não cobrada, Desfeita) and the sócio badge of its case.

## 1. Settings: the switch

In the section "Sócios" of `settings.md`, under the list and the combobox, after the section's "Salvar", separated by a `Separator` inside the section (it is not part of the list's form):

```
| Sócios                                                           |
| O grão guardado para os sócios é da casa, ...                    |
|   Marco Antonio Martins Ramos                       [ Remover ]  |
|   ...                                                            |
| Adicionar sócio                                                  |
| [ Buscar parceiro                                            v ] |
|                                                [ Salvar ]        |
|   - - - - - - - - - - - - - - - - - - - - - - - - - - - - - - -  |
| Retiradas de sócios sem taxa                              [==o]  |
| Quando ligado, as retiradas dos sócios não pagam a taxa de       |
| secagem e limpeza. Vale só para as retiradas registradas depois. |
+------------------------------------------------------------------+
```

| Label | Type | Default | API field |
|---|---|---|---|
| Retiradas de sócios sem taxa | `Switch` with the label on the left and the help text under it (`aria-describedby`) | the stored value (off for every company until the owner turns it on) | `shareholder_withdrawals_fee_free` |

- **Applies at once** (`components.md`: a `Switch` is never inside a form with "Salvar"). Changing it sends `PATCH /finance/settings` with only `shareholder_withdrawals_fee_free`; while it waits the switch is disabled with a `Spinner` beside it. No confirmation: it changes no existing withdrawal (AC-5), it is undone with one more click, and the audit keeps it.
- **Success:** toast "Retiradas de sócios sem taxa: ligado." or "Retiradas de sócios sem taxa: desligado.". **Error:** the switch goes back to the stored value and a toast says the API's message (403: "Você não tem permissão para esta ação."; network: the page's network text).
- **On with no sócio in the list:** a line in `text-muted-foreground` under the help text: "Nenhum sócio informado: por enquanto nenhuma retirada sai sem taxa." (it reads the stored list, not the unsaved one).
- **The unsaved list:** the switch reads the stored sócios; the help text already says only new withdrawals follow it, and the list's own "Mudanças ainda não salvas." keeps telling the owner to save.
- **Read-only** (not an owner): a `LabeledValue` "Retiradas de sócios sem taxa" with "Ligado" or "Desligado" and the same help text; the page's info `Alert` already explains who may change it.
- Loading and load error: the section's own (the switch is part of the settings answer).

## 2. The badge

Added to 6.9 (`patterns-badges.md`), finance, withdrawals:

| Badge | Variant | Icon | When |
|---|---|---|---|
| **Sócio · sem taxa** | `outline` neutral | `UserRound` | sem taxa (the table above) |
| **Sócio · taxa manual** | `outline` neutral | `PencilLine` | taxa manual |

Neutral on purpose, like **Isenta pelo contrato**: an exemption is company policy, neither good nor bad news. `UserRound` is the icon of **Contrato de sócio**, so "sócio" reads the same across the finance screens. The badge always sits **beside** the situation badge, never in its place (AC-10). Accessible text is the visible word; the middle dot is read as a pause.

## 3. Withdrawals list (`withdrawals.md`)

### Column "Situação"

The situation badge, then the sócio badge of section 2 when `fee_exemption` is set. "Taxa" shows "R$ 0,00 / sc" and "Valor" "R$ 0,00" for sem taxa, as for any zero fee. Phone: the sócio badge goes beside the situation badge at the top of the item and wraps under it when there is no room.

### Filter "Sócio"

A new control in the `FilterBar`, after "Situação" (inside the "Filtros" sheet on phones):

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Sócio | "Sócio: Todas" | Todas (no filter); **Sócios sem taxa** (`fee_exemption=shareholder`); **Sócios com taxa** (`shareholder_with_fee=true`) | `socio` = `sem-taxa` \| `com-taxa` | as in the options |

- It combines with the other filters (AND), goes back to page 1, and "Limpar filtros" clears it.
- **Choosing "Sócios com taxa" also sets the period to "Todo o período"** (the list is the old fees, from any date), the same way the strip's "Ver retiradas" does; the person may narrow it again.
- An unknown `socio` value in the URL is dropped without a message (like an unknown `safra`).

### "Sócios com taxa": the office's worklist (AC-9a)

With `socio=com-taxa` the list shows only withdrawals in Sem taxa or Taxa definida: Não cobrada and Desfeita never appear in it (Q26 (b)), so the "Situação" filter offers only Todas, Sem taxa and Taxa definida while it is on (a `situacao` of `canceled` or `reverted` in the URL is dropped without a message). The list changes in three ways and stays read-only (no checkbox, no bulk action):

```
| (i) Retiradas de sócios com taxa                                                                     |
|     Retiradas de quem é sócio hoje que foram registradas com taxa. Nada aqui muda sozinho: para tirar |
|     a taxa, abra a retirada e defina R$ 0,00 ou use Não cobrar.                                      |
|                                                                                                      |
| [ Período: Todo o período v ] ... [ Sócio: Sócios com taxa v ]                     Limpar filtros    |
| | Retirada          Produto · Safra     Quantidade   Taxa            Valor       Situação         Conta a receber  [..] |
| | Marco Antonio ... Milho · Milho 2025  600,00 sc    R$ 1,50 / sc    R$ 900,00   [Taxa definida]  [Em aberto]       |
| | 02/09/2026                                                                                        vence em 02/09/2026 |
| | Carlos Ribeiro... Soja · Soja 2025/26 120,00 sc    R$ 1,50 / sc    R$ 180,00   [Taxa definida]  [Recebida]        |
```

1. An `Alert` (`info`, `Info`) above the filters, title "Retiradas de sócios com taxa", text "Retiradas de quem é sócio hoje que foram registradas com taxa. Nada aqui muda sozinho: para tirar a taxa, abra a retirada e defina R$ 0,00 ou use Não cobrar." It replaces the attention strip while the filter is on.
2. An extra column **Conta a receber** after "Situação": the conta's situation badge (6.9: Em aberto, Parcial, Recebida, with **Vencida** beside it when `title_overdue`) and "vence em {title_next_due_on}" under it; "—" without a conta. Fields: `title_status`, `title_overdue`, `title_next_due_on`. Between 768 and 1023 px it replaces "Produto · Safra" (which goes under the producer's name); on phones it is the last line of the item.
3. The rows link to the withdrawal as always; the row menu is the usual one ("Definir taxa", "Não cobrar", disabled with "A cobrança já tem baixa." when the conta has a baixa).

Empty with this filter: `Empty` with icon `CheckCircle2`, title "Nenhuma retirada de sócio com taxa", text "Nenhum sócio atual tem retirada registrada com taxa." and the button "Limpar filtros". Empty with "Sócios sem taxa": the filtered empty of `withdrawals.md`.

A row leaves the worklist after its fee becomes R$ 0,00 or it is not charged; the list is read again after each row action, as today.

## 4. One withdrawal (`withdrawal.md`)

### Header

The situation badge, then the sócio badge of section 2.

### Status block

| Case | Variant and title | Sentence | Buttons |
|---|---|---|---|
| Sem taxa | `info`, title "Sócio · sem taxa" (hidden prefix "Situação: ") | "Retirada de sócio: a taxa de secagem e limpeza não é cobrada (política da empresa)." | "Definir taxa" (`outline`; owner or `withdrawal:update`) |
| Taxa manual | the "Taxa definida" block of `withdrawal.md` (value above zero), unchanged | its sentence, then a second line: "Retirada de sócio com taxa definida manualmente." | as there |
| Sem taxa or taxa manual, then Não cobrada or Desfeita | the block of that situation, unchanged | — | — |

### Rows

| Section | Label | Sem taxa | Taxa manual |
|---|---|---|---|
| A retirada | Taxa | "R$ 0,00 / sc" and under it, `text-muted-foreground`, "Retirada de sócio" | the fee, and under it "Definida manualmente" |
| No financeiro e no estoque | Conta a receber | "Não há: retirada de sócio sem taxa." | as today (the conta made by the fee) |

### Como corrigir

| Case | Text | Action |
|---|---|---|
| Sem taxa | "Esta retirada saiu sem taxa porque o produtor é sócio. Se houver motivo para cobrar, defina a taxa: ela gera a conta a receber e fica registrada no histórico." | "Definir taxa" (owner or `withdrawal:update`), "Ver histórico" (owner or `change_record:read`) |
| Taxa manual | the "Taxa definida" row of `withdrawal.md` | as there |

The ticket and manual-exit rows stay as they are.

### Dialog "Definir taxa" on a sócio's withdrawal

The dialog of `withdrawal.md`, with two differences:

- **Default:** the retirada's current fee (R$ 0,00 for sem taxa). The company's default fee is still named in the helper so the clerk can type it.
- **The audit note**, an `Alert` (`info`, no title) above the field, only while `fee_exemption` is set:
  "Retirada de sócio: saiu sem taxa pela política da empresa. Se definir uma taxa, ela é cobrada do sócio, gera uma conta a receber e a mudança fica registrada no histórico da retirada."
- With a fee above 0 the line under the field is the usual value and due date; with R$ 0,00 it is the usual "Com taxa de R$ 0,00 não há conta a receber."
- Success: the usual toast "Taxa definida."; the badge becomes **Sócio · taxa manual** (fee above 0) or stays/returns to **Sócio · sem taxa** (R$ 0,00). Errors as in `withdrawal.md`.
- Call: `PATCH /withdrawals/{id}` with `fee_per_sack`, unchanged (AC-6).

## States and texts (new only)

| Where | State | Text |
|---|---|---|
| Settings | switch on, toast | "Retiradas de sócios sem taxa: ligado." |
| Settings | switch off, toast | "Retiradas de sócios sem taxa: desligado." |
| Settings | on, no sócio | "Nenhum sócio informado: por enquanto nenhuma retirada sai sem taxa." |
| Settings | read-only value | "Ligado" / "Desligado" |
| List | empty, Sócios com taxa | "Nenhuma retirada de sócio com taxa" / "Nenhum sócio atual tem retirada registrada com taxa." |
| List | loading, error, no permission | as in `withdrawals.md` |

## Responsive

360 px: the switch row is the label with the switch on the right (44 px touch area), the help under them; the two badges wrap; the worklist's `Alert` is full width above the filters; "Conta a receber" is the item's last line.

## Accessibility

- The switch is a real `role="switch"` with the visible label as its name and the help text tied by `aria-describedby`; its state is read as "ligado/desligado"; while saving it is `aria-disabled` and the result is announced by the toast (polite).
- Badges carry a word and an icon (never color alone). The worklist `Alert` is plain text (not `role="alert"`); the result count is announced as in the list.
- The extra column has the header "Conta a receber"; "Vencida" is a word, not only red.

## Acceptance criteria covered

| AC | Where |
|---|---|
| AC-0, AC-11 | section 1 (owner only, read-only for others, off until turned on, help text) |
| AC-1, AC-3, AC-10 | sections 2, 3 and 4 (badge beside the situation, the page's sentence, R$ 0,00, no conta) |
| AC-5 | section 1's help text; the badge reads `fee_exemption`, never the Settings |
| AC-6 | section 4, the dialog and its audit note; "Sócio · taxa manual" and the second sentence |
| AC-7 | section 4, the Não cobrada and Desfeita rows (the usual blocks) |
| AC-9a | section 3, "Sócios com taxa" |
| AC-15 | nothing on screen: an exempt withdrawal has no conta, so it shows in no receivables screen |

AC-2, AC-4, AC-8, AC-9, AC-12, AC-13, AC-14 have no screen of their own (backend, export, audit, assistant).

## Open points

None. Decided by the user on 2026-12-02 16:02 (`docs/delivery/decisions.md`): the texts of this file approved as designed; the badge "Sócio · taxa manual" (Q27 yes); no attention-strip line with a count of sócio withdrawals with a fee, the filter covers it (Q28 no); "Sócios com taxa" leaves out undone withdrawals as well as canceled ones (Q26 (b)).
