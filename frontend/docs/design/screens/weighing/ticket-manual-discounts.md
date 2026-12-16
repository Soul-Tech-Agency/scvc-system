# Descontos do ticket manual de entrada

**Routes:** the section "Descontos" of `/balanca/tickets/novo` (step 2) and of `/balanca/tickets/{id}/corrigir`; the table "Descontos" of `/balanca/tickets/{id}` · **Layout:** App · **Users:** the office clerk (types and corrects), the owner, and anyone with `ticket:update` (corrects) · **Permission:** the same as the form and the correction (`ticket-manual-form.md`, `ticket-correction.md`); the kinds are read with the owner, `manual_ticket:create`, `ticket:read`, or `discount_alias:read` (ADR 0049 D6) · **Company kind:** grain merchant only

Rules: `docs/product/features/manual-ticket.md` (#132, slice S2: AC-12), ADR 0049 D6, D7, D12 (`docs/adr/0049-manual-tickets-storage-model.md`, proposed), `backend/crates/weighing/docs/tickets.md` (Discount). Patterns: `design-system.md` 6.3, 6.12, 7.2, 7.14, 8, 10. Siblings: `ticket-manual-form.md` (S1; this file fills the room it left), `ticket-manual.md` (the correction and the ticket), `ticket-correction.md` (the scale ticket's discounts, which this section copies), `manual-discount-kinds.md` (where the kinds are kept).

## Purpose

An inbound ticket of paper carries discounts: moisture, impurity, breakage, in kilograms. The clerk types **what the paper says**; the system never computes a discount (AC-12). Each discount has a **kind** chosen from the company's list, the kilograms, and, if the paper has them, the measured value and the percentage.

The final weight (net weight minus the discounts) is what the stock receives, so the screen shows it as the clerk types, in the same line that already shows the net weight, and the review says in words what the stock will receive.

Only an **inbound** ticket has discounts (an outbound one is refused by the API, ADR 0049 D6). Who registers the kinds is the owner or `discount_alias:update`; here everyone only **chooses** (Q-16 (a)).

## Where it is

| Place | What changes |
|---|---|
| Create, step 2 "As pesagens" | the block "Descontos" under the two weighing times, and the live line grows (below). The form stays at 5 steps |
| Create, step 5 "Conferir" | a group "Descontos" with "Editar"; the consequence line speaks of the final weight |
| Correction | the section "Descontos" of `ticket-correction.md` with the manual picker; locked while the ticket is in the stock |
| Ticket page | the table "Descontos" (already in `ticket.md`) shows the manual ticket's discounts |

## Step 2: layout

Desktop, an inbound ticket with two discounts:

```
| Etapa 2 de 5                                                    [ X Cancelar ]   |
| As pesagens                                                                      |
| ...peso bruto, tara, 2ª e 1ª pesagem as in ticket-manual-form.md...              |
| Peso líquido 18.000 kg · Descontos −540 kg · Peso final 17.460 kg (291,00 sc)    |
|                                                                                  |
| Descontos                                                                        |
| Digite os quilos descontados que estão no ticket de papel. O sistema só         |
| subtrai do peso líquido.                                                         |
|                                                                                  |
| Desconto 1                                                        [ Remover ]    |
| Tipo de desconto                       Peso descontado                           |
| [ Umidade                         v ]  [ 540 ] kg                                |
| Medido (opcional)                      Percentual (opcional)                     |
| [ 18,5 ]                               [ 3 ] %                                   |
|                                                                                  |
| Desconto 2                                                        [ Remover ]    |
| Tipo de desconto                       Peso descontado                           |
| [ Escolha o tipo de desconto      v ]  [ ________ ] kg                           |
|                                                                                  |
| [ + Adicionar desconto ]                                                         |
|                                              [ Voltar ] [ Continuar ]            |
```

With no discount the block is the heading, the helper and the button "Adicionar desconto" only. A discount is optional: `Continuar` works with the block empty.

An outbound ticket: the block is replaced by one plain line under the weighing times, "Ticket de saída não tem desconto.", and the live line stays "Peso líquido 18.000 kg (300,00 sc)".

Phone (360 px): each discount is a block under its heading ("Desconto 1" with "Remover desconto" as a `link` button at the right, 44 px): the picker full width, "Peso descontado" full width right under it (it is the only required number, so it comes before the optional ones), then "Medido" and "Percentual" side by side in a two-column grid. The live line sits right under the tare, as in S1, and its three parts wrap to three lines ("Peso líquido 18.000 kg" / "Descontos −540 kg" / "Peso final 17.460 kg (291,00 sc)"). "Adicionar desconto" is an `outline` button, 44 px, full width, at the end of the block; after it the new row's picker takes focus. The sticky bar is the form's.

## Components

`FieldSet` with `FieldLegend` (the block and each discount are `fieldset`s), `DiscountKindCombobox` (new, local to `features/weighing`, see below and `patterns-pickers.md`), `QuantityInput` (`base="kg"`, decimals), `Input` (decimal), `Button` (`outline` "Adicionar desconto"; `link` "Remover desconto"), `Alert`, `LabeledValue`, `Quantity`, `Empty`-style plain text, `Spinner`. The shared parts are the correction's own rows (`ticket-correction.md`, section "Descontos"): one discount row component serves both screens, with the picker as its only difference. The create form never uses `AliasCombobox` (scale codes).

### The picker `DiscountKindCombobox`

Chooses one kind of the company: `GET /manual-discount-kinds?search=` (the whole list is small, so it loads once when the block first shows and filters on the screen; the search still goes to the API above 50 kinds). It follows 6.12 (trigger, search, loading, error, keyboard, bottom sheet on phones) with these differences:

- Each option is the kind's name alone. A kind already used by another row of this ticket is disabled with "Já usado neste ticket" (one discount per kind).
- A kind marked moisture shows the word "Umidade" in `text-muted-foreground` on the second line, with the icon `Droplets`, so the clerk sees which choice counts for the dryer (word and icon, not color). The word is `moisture` from the API.
- The footer of the list, always shown, for who manages (`useCan('discount_alias:update')`): the link "Gerenciar tipos de desconto", which opens `/balanca/tipos-de-desconto` in a new tab (hidden text "abre em outra aba"), so the typed ticket is never lost; for who does not: plain text "Não achou o tipo? Peça a um dono da companhia ou a quem pode editar os descontos para cadastrar." The text names who can; there is no link to a page that would show nothing to change.
- Not clearable: a row is taken out with "Remover desconto".
- Placeholder "Escolha o tipo de desconto"; the search label "Buscar tipo de desconto"; nothing registered "Nenhum tipo de desconto cadastrado."; the search finds nothing "Nenhum tipo encontrado."; the count announced "1 tipo" / "{n} tipos"; on a phone the sheet's title is "Tipo de desconto".
- Without permission to read the list (a member with only `ticket:update`): the picker is replaced by "Você não tem permissão para ver os tipos de desconto." and "Adicionar desconto" is not drawn; rows already on the ticket stay readable as in the locked case.

## Fields

"Required" inside a row is per row. Messages that already exist in `ticket-correction.md` are reused as they are.

| Field | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Tipo de desconto | `DiscountKindCombobox` | yes, per row | empty | "Escolha o tipo de desconto." · the API's 404 `not_found` on `discounts` (the kind was removed meanwhile): see States | `discounts[].kind_id` |
| Peso descontado | `QuantityInput` `base="kg"` with decimals: decimal comma, up to 3 places, no minus sign, `inputMode="decimal"`, suffix "kg"; a pasted "857.5" or "857,5" is read as 857,5; kept as typed, never rounded | yes, per row | empty | "Informe o peso descontado." · "Use até 3 casas decimais." · "Use um número maior ou igual a zero." | `discounts[].weight_kg`, a decimal string with a point (`"857.5"`), never a float |
| Medido (opcional) | decimal with comma, up to 3 places; the unit is not shown (as `ticket-correction.md`, Q27) | no | empty | "Use um número maior ou igual a zero." · "Use até 3 casas decimais." | `discounts[].measured_value`, decimal string; absent when empty |
| Percentual (opcional) | decimal with comma and the suffix `%`, up to 3 places | no | empty | "Use um percentual de 0 a 100." · "Use até 3 casas decimais." | `discounts[].discount_percentage`, decimal string; absent when empty |
| (the group) | the sum of the weights against the net weight | | | "Os descontos somam {x} kg e passam do peso líquido ({y} kg). Confira os pesos." under the block | `discounts` (422 `invalid`) |

No field is computed from another: typing the percentage never fills the kilograms, and the kilograms never fill the percentage (AC-12). A row with a kind and no kilograms stops `Continuar` of step 2 with "Informe o peso descontado."; a row with nothing typed at all is dropped on saving, as a blank plate is.

**The live line (step 2).** "Peso líquido {x} kg · Descontos −{y} kg · Peso final {z} kg ({n} sc)", worked out from the form (display only, never sent). Without discounts it stays as S1: "Peso líquido 18.000 kg (300,00 sc)". The weights may have up to 3 decimals ("17.460,5 kg"), written by the app's quantity helper, right-aligned in the review and with tabular figures. When the final weight is 0 an `Alert` `info` (`role="status"`) says "O peso final fica em 0 kg: o ticket não vai para o estoque." (replacing the S1 text for net 0). When the discounts pass the net weight the group error above shows and `Continuar` does not move.

**Direction changes.** The block appears for Entrada and goes for Saída, announced politely as 6.3 says ("Campos dos descontos mostrados" / "Campos dos descontos ocultos"). Discounts typed before the person switched to Saída are **kept in the form but never sent and never shown in the review**, so switching back loses nothing; while the direction is Saída and there are kept discounts, step 1 shows under Sentido the line "Ticket de saída não tem desconto. Os descontos digitados não serão registrados." (`FieldDescription`, icon `Info`). The draft (6.20) keeps them with the rest.

**Registrar e adicionar outro** clears the discounts (they belong to the paper of that ticket).

## Step 5: the review

| Part | Content |
|---|---|
| Group "Descontos" (after "As pesagens", with "Editar", inbound only) | one line per discount, `tabular-nums`; the text of each line is D-43 (open): "{tipo} · {x} kg ({y}%)", the percentage and its parentheses left out when none was typed; with a measurement, D-43b (proposed): "{tipo} · {x} kg ({y}%) · Medido {m}", for example "Umidade · 540 kg (3%) · Medido 18,5". "Medido" is the label of the form's field; the value is the analysis result the paper shows (for moisture, the reading of the meter). The kilograms of the line are the same as the right-hand figure, so the line is the whole text and the right-hand figure is not repeated. With none: "Nenhum desconto" |
| "As pesagens" group | gains "Descontos −540 kg" and "Peso final 17.460 kg" beside "Peso líquido" |
| Consequence (`Alert` `info`, `role="status"`) | with discounts: "Ao registrar, o estoque lança a entrada de {peso final} kg de {produto} (o peso final, depois dos descontos). O ticket recebe o número na hora." (D-44, approved with this form; the weight and the product name are the form's values, and the sentence still names no partner) Without: S1's text. Final weight 0: "O peso final é 0 kg: o ticket é registrado, mas não vai para o estoque." (S1's net-0 text with "final") |
| The 60 t confirmation | unchanged: it is about the gross weight |

The sentence names no partner and no kind (it is a live region).

## Actions

| Action | What it does | Call |
|---|---|---|
| Adicionar desconto | adds an empty row, focus on its picker; at the count of kinds the button is disabled with "Todos os tipos já foram usados neste ticket." | none |
| Remover desconto | takes the row out and moves focus to the previous row's picker (or to "Adicionar desconto"); announced "Desconto {n} removido." | none |
| Open the picker | loads the kinds once | `GET /manual-discount-kinds` |
| Gerenciar tipos de desconto (managers) | new tab | none |
| Registrar ticket | as S1, with `discounts` in the body | `POST /manual-tickets` with `discounts: [{ kind_id, weight_kg, measured_value?, discount_percentage? }]` (`[]` or absent when none; absent for an outbound ticket) |
| Salvar correção | as `ticket-correction.md`; the manual body carries the whole `discounts` list (kind ids), sent whole | `PATCH /tickets/{id}` with `discounts[].kind_id` (ADR 0049 D12) |

## The correction

The section "Descontos" of `ticket-correction.md` with these differences for a manual ticket:

| Part | Manual ticket |
|---|---|
| Picker | `DiscountKindCombobox` in place of `AliasCombobox`; the rows read "Tipo de desconto", "Peso descontado", "Medido", "Percentual" as above (same order and messages as the form) |
| Existing rows | filled from the ticket: the kind, by its **current name**: a rename changes the name on every ticket, past ones included (decided 2026-12-16, D-19); the picker's trigger and the summary of "O que vai mudar" use that name |
| Locked | as for a scale ticket: free only while the ticket is out of the stock; in the stock each discount is a read-only `LabeledValue` with `Lock` and the hidden text "bloqueado: desfaça o lançamento para corrigir", and the line "Bloqueado enquanto o ticket está no estoque: Descontos." (both are the correction's own texts) |
| Outbound ticket | no section (a manual correction cannot change the direction to one that makes discounts invalid: if the person changes Entrada to Saída with discounts, the section behaves as in the form: kept, not sent, and the line "Ticket de saída não tem desconto. Os descontos digitados não serão registrados." under Sentido) |
| Summary | "Descontos: de 1 desconto para 2 descontos." and "Peso final: de 17.460 kg para 17.160 kg." as the scale ticket |
| Weight confirmation | unchanged (gross weight only) |

## The ticket page

The table "Descontos" of `ticket.md` for a manual ticket: the column "Desconto" is the kind's current name (never "Código 1": a kind always has a name); "Medido", "Percentual" and "Peso descontado" as there. The line under the table about the stock is `ticket.md`'s own. The table is shown only when the ticket has discounts.

## States and texts

| State | What the user sees |
|---|---|
| Kinds loading | the picker's own skeleton (6.12); the rest of the form works |
| No kind registered, who manages | in place of the rows, plain text "Ainda não há tipo de desconto cadastrado." and the link-button "Cadastrar tipo de desconto" (new tab, `/balanca/tipos-de-desconto`); the ticket can be registered without discounts |
| No kind registered, who only chooses | "Ainda não há tipo de desconto cadastrado. Peça a um dono da companhia ou a quem pode editar os descontos para cadastrar. Você pode registrar o ticket sem descontos." and no button |
| Kinds read failed | `Alert` destructive in the block with the API's message and "Tentar de novo"; the rest works |
| 422 `invalid` on `discounts` | the step 2 comes back (the form's rule), the group error under the block, focus on it; a row error goes under its field |
| 404 `not_found` on `discounts` (a kind was removed after it was chosen) | step 2, `Alert` destructive: "Algum tipo de desconto deixou de existir. Escolha de novo."; the list is read again; rows with a missing kind show "Escolha o tipo de desconto." and keep what was typed |
| 422 Saída with discounts (the screen never sends it) | if the API still answers it, the same line as the direction note, as a toast |
| Network failure, 403 | as the form |

## Responsive

360 px as above: one column, controls `h-11` and `text-base`, the picker as a bottom sheet, decimal fields with `inputMode="decimal"`, `enterkeyhint="next"`. From 768 px the two pairs share a row as the wireframe. Each row has `scroll-margin` so the sticky bar never hides the field in focus.

## Accessibility

- The block is a `fieldset` with the legend "Descontos"; each row is a `fieldset` with the legend "Desconto {n}"; the remove button is named "Remover desconto {n}" (on a phone it also shows the words).
- Every field has a visible label; errors tied with `aria-describedby`, an icon, and a word; the first invalid control takes focus.
- The kind's moisture mark is the word "Umidade" with an icon, never color alone.
- The live line is plain text under the tare, updated without announcing on each keystroke; the polite status says "Peso final {z} kg" only when a field loses focus.
- The link "Gerenciar tipos de desconto" says it opens in another tab.
- The disabled kind says why ("Já usado neste ticket"), as text.

## Acceptance criteria covered

`docs/product/features/manual-ticket.md`:

| AC | Where |
|---|---|
| AC-12 (inbound only; kind from the company's list; kilograms typed with up to 3 decimals, never computed; measured value and percentage optional; a moisture kind counts for drying and the fee) | the block, the fields, the live line, the picker's "Umidade" word, the review, the ticket table |
| AC-3 (discounts above the net weight are 422 `invalid`) | the group message |
| AC-14 (the correction, with the same rules) | "The correction" |
| AC-1 (the stock receives the final weight; final weight 0 is "Fora do estoque") | the live line, the consequence, the `Alert` of final weight 0 |

Q-16 (a): the owner or `discount_alias:update` registers the kinds (`manual-discount-kinds.md`); here the person only chooses, and the picker says who to ask.

## Proposed texts

D-33 to D-42 and D-44 to D-51 were **approved by the user on 2026-12-16** (D-33 and D-44 with his changes, shown below). **D-43 is open** and **D-43b is proposed**: they count as approved only when the user has seen that exact text. Numbers are those of the design report of 2026-12-16 (`D-n`; D-1 to D-32 are in `manual-discount-kinds.md`). Texts reused from `ticket-correction.md` and the other specs are not numbered.

| D | Where | Text |
|---|---|---|
| D-33 | helper of the block | Digite os quilos descontados que estão no ticket de papel. O sistema só subtrai do peso líquido. |
| D-34 | label, placeholder, row error, phone sheet title | Tipo de desconto · Escolha o tipo de desconto · Escolha o tipo de desconto. |
| D-35 | picker | Buscar tipo de desconto · Nenhum tipo de desconto cadastrado. · Nenhum tipo encontrado. · 1 tipo / {n} tipos |
| D-36 | option, second line | Umidade |
| D-37 | picker footer link, managers | Gerenciar tipos de desconto |
| D-38 | picker footer, others | Não achou o tipo? Peça a um dono da companhia ou a quem pode editar os descontos para cadastrar. |
| D-39 | live line | Peso líquido {x} kg · Descontos −{y} kg · Peso final {z} kg ({n} sc) |
| D-40 | outbound, in step 2 | Ticket de saída não tem desconto. |
| D-41 | outbound, under Sentido, with discounts kept | Ticket de saída não tem desconto. Os descontos digitados não serão registrados. |
| D-42 | polite status | Campos dos descontos mostrados · Campos dos descontos ocultos |
| D-43 (open) | review, a discount without a measurement | Nenhum desconto · {tipo} · {x} kg ({y}%) |
| D-43b (proposed) | review, a discount with a measurement | {tipo} · {x} kg ({y}%) · Medido {m} |
| D-44 | consequence, with discounts | Ao registrar, o estoque lança a entrada de {peso final} kg de {produto} (o peso final, depois dos descontos). O ticket recebe o número na hora. |
| D-45 | consequence, final weight 0 | O peso final é 0 kg: o ticket é registrado, mas não vai para o estoque. |
| D-46 | disabled "Adicionar desconto" | Todos os tipos já foram usados neste ticket. |
| D-47 | polite status | Desconto {n} removido. |
| D-48 | no kind, manager | Ainda não há tipo de desconto cadastrado. (and the button "Cadastrar tipo de desconto", D-10) |
| D-49 | no kind, sees only | Ainda não há tipo de desconto cadastrado. Peça a um dono da companhia ou a quem pode editar os descontos para cadastrar. Você pode registrar o ticket sem descontos. |
| D-50 | kind removed meanwhile | Algum tipo de desconto deixou de existir. Escolha de novo. |
| D-51 | closed safra, for everyone (S1 files too) | A safra {safra} está fechada. Um dono precisa reabrir a safra para lançar um ticket nela. |

## Open points

- **Q-S2-3.** Whether the ticket page marks a discount whose kind counts as moisture (a badge "Umidade" in the table). It needs the API to send the kind's mark with each discount; the screen does not draw it until it does.
- The moisture mark and the name of a kind now follow the user's texts D-2 and D-19; they contradict ADR 0049 D6 (see `manual-discount-kinds.md`, Open points).
- The names of the API fields are ADR 0049's (`kind_id` and the rest) and are confirmed against `schema.ts`.
