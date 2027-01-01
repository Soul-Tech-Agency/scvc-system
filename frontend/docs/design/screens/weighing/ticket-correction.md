# Corrigir ticket

**Route:** `/balanca/tickets/{id}/corrigir` · **Layout:** App · **Users:** the office clerk and the scale operator who fixes what the scale got wrong (a weight, a time, a plate, the code the operator picked), the owner · **Permission to open:** owner or `ticket:update`, and `ticket:read` to see the ticket; only a person, never an integration key · **Company kind:** grain merchant only

Rules: `backend/crates/weighing/docs/tickets.md` (Ticket, TicketProduct, Participant, Discount, Ticket usecases: update), `backend/crates/weighing/docs/corrections.md` (TicketCorrection, Correcting a ticket), `backend/crates/weighing/docs/linking.md` (ParticipantAlias, ProductAlias, DiscountAlias, Linking), `backend/crates/weighing/docs/stock.md` (Stock), `backend/crates/inventory/docs/tickets-and-purchases.md` (Tickets). Routes: the module's `utoipa` annotations (`backend/crates/weighing/src/infra/http/ticket.rs`) and its Routes and Errors sections. Features: `docs/product/features/ticket-correction.md` (#7) and `docs/product/features/third-party-weighing.md` (#8, the manual flag), and `docs/product/features/stock-final-weight.md` (the discounts move the stock). Patterns: `design-system.md` 6.3, 6.4, 6.9, 6.12 (`AliasCombobox`), 6.13, 7.2, 7.4, 7.10, 8, 9.

## Purpose

Fix a ticket the scale sent wrong, and leave a trace: every correction needs a reason, adds an entry to the ticket (who, when, why, which fields), and gives the ticket the "Corrigido" mark. The values before and after stay in the audit.

One job, one page. It is long because a ticket has many parts, but the person comes with one thing to fix, so the page makes three things easy:

1. **Everything is already filled in** with what the ticket says. Only what changes is sent.
2. **What cannot be changed now says why,** and the way out is one button: some fields move the stock, so while the ticket is in the stock they are locked until its launch is undone (an explicit step, never silent).
3. **The page says what is about to change** before it is saved ("O que vai mudar"), in words, so the person is sure of what they are signing with their reason.

The scale never corrects a ticket (a resend never changes one): this page is the only way.

## A manual ticket (extension, #132 S1)

A manual ticket (number `M-{n}`) is corrected on this same page, with the same reason, locking, and "Corrigido" mark. The product and the participants are chosen from the company's records, not from scale codes; there is no code field, no "Pesagem avulsa", and the discounts are five percentages; the tractor plate of a ticket that has one can be changed, never taken off (BAL-43); and the weight limits (refused above 100.000 kg, confirmed from 60.000 kg) apply. All of it is in `ticket-manual.md`, section 3, which wins over the text below for a manual ticket.

## Flow

The path depends on where the ticket stands in the stock:

```mermaid
flowchart TD
    A["Ticket: Corrigir"] --> B{"Situação do ticket"}
    B -->|"Fora do estoque, Aguardando vínculo, Recusado, Lançamento desfeito"| C["Todos os campos livres"]
    B -->|"No estoque"| D["Livres: código, 1ª pesagem, placas, transportadora, motorista, cerealista. Bloqueados: sentido, pesos, descontos, 2ª pesagem, produto, produtor, cliente, avulsa"]
    B -->|"Aguardando o estoque, Desfazendo no estoque"| E["Mesmos bloqueios; a página espera a resposta (6.13)"]
    D -->|"Desfazer lançamento"| F["POST /tickets/{id}/revert"]
    F --> G["Desfazendo no estoque"]
    G -->|"o estoque desfez"| H["Lançamento desfeito: campos liberados"]
    G -->|"o estoque recusou"| D
    H --> C
    E -->|"o estoque respondeu"| B
    C -->|"Salvar correção"| I["PATCH /tickets/{id}"]
    C -->|"Salvar e relançar (só Recusado ou Lançamento desfeito)"| J["PATCH /tickets/{id} e depois POST /tickets/{id}/repost"]
    I --> K["Volta ao ticket: toast e situação nova"]
    J --> K
    I -->|"422 ticket_in_stock"| L["Aviso: o ticket entrou no estoque enquanto você corrigia"]
    L --> B
```

A correction of a field that moves the stock changes the situation by itself in some cases (the API does it in the same request): an avulsa mark makes the ticket "Fora do estoque"; a correction on a ticket "Fora do estoque" or "Aguardando vínculo" sends it through the check of a new ticket, so it may become "Aguardando o estoque" at once (a right producer picked, links complete). A ticket "Recusado" or "Lançamento desfeito" keeps its situation, and the person relaunches it.

## Layout

Desktop, a ticket in the stock (the wireframe shows the page from the top; the sections below the first two continue the same way):

```
+------------------------------------------------------------------------------+
| Tickets / Ticket 48213 / Corrigir                                            |
|                                                                              |
| Corrigir ticket 48213  [Entrada] [No estoque]                                |
|                                                                              |
| (!) Este ticket está no estoque                                              |
|     Código, 1ª pesagem, placas, transportadora, motorista e cerealista       |
|     podem ser corrigidos agora. Para mudar pesos, descontos, 2ª pesagem,     |
|     sentido, produto, produtor, cliente ou pesagem avulsa, primeiro desfaça  |
|     o lançamento no estoque.                  [ Desfazer lançamento ]        |
|                                                                              |
| Ticket                                                                       |
| Bloqueado enquanto o ticket está no estoque: Sentido.                        |
| Código do ticket                                                             |
| [ 48213______ ]                                                              |
| Sentido                                                                      |
| (lock) Entrada                                                               |
|                                                                              |
| Pesagens                                                                     |
| Peso bruto                      Tara                                         |
| (lock) 32.500 kg                (lock) 14.500 kg                             |
| Peso líquido 18.000 kg · Peso final 17.460 kg (o que o estoque recebe)       |
| 1ª pesagem                      2ª pesagem                                   |
| [14/10/2026][cal] [08:41]       (lock) 14/10/2026 09:12                      |
|                                                                              |
| Placas                                                                       |
| Placa do cavalo (opcional)                                                   |
| [ ABC1D23___ ]    Letras e números, sem espaço ou hífen.                     |
| Placas da carreta                                                            |
| [ DEF2G34___ ] [x]  [ HIJ3K45___ ] [x]       + Adicionar placa da carreta    |
|                                                                              |
| Produto e participantes                                                      |
| Bloqueado enquanto o ticket está no estoque: Produto, Produtor, Cliente.     |
| Produto            (lock) MILHO EM GRAO · código 3                           |
| Produtor           (lock) João da Silva · código 15                          |
| Cliente            (lock) —                                                  |
| Transportadora     [ Transp. Alfa · código 7 · Sem vínculo      v ] [x]      |
| Motorista          [ Pedro · código 41 · Sem vínculo            v ] [x]      |
| Cerealista         [ Escolha a cerealista                       v ]          |
|                                                                              |
| Descontos                                                                    |
| Bloqueado enquanto o ticket está no estoque: Descontos.                      |
| (lock) Umidade · cód. 1 · medido 18,5 · 3% · −540 kg                         |
|        Total dos descontos: 540 kg                                           |
|                                                                              |
| Pesagem avulsa                                                               |
| (lock) [ ] Esta é uma pesagem avulsa                                         |
|                                                                              |
| Confirmar a correção                                                         |
| O que vai mudar                                                              |
|   Placa do cavalo: de ABC1D23 para ABC1D24.                                  |
| Motivo da correção                                                           |
| [ Placa digitada errada pelo operador______________________ ]                |
| Fica registrado com o seu nome, a data e os campos que você mudou.           |
|                                                                              |
|                                   [ Cancelar ] [ Salvar correção ]           |
+------------------------------------------------------------------------------+
```

`max-w-3xl`. Pairs share a row from 768 px: "Peso bruto" and "Tara", "1ª pesagem" and "2ª pesagem", the three numbers of a discount. A locked field shows as a `LabeledValue` with the `Lock` icon and the hidden text "bloqueado: desfaça o lançamento para corrigir", in the place the control would be; each section that has a locked field says so in one line under its heading ("Bloqueado enquanto o ticket está no estoque: Sentido.").

Phone (360 px): one column at 44 px; the discount rows become blocks (the picker, then the three numbers in a two-column grid, then "Remover desconto"); the plates are one per line; `FormActions` is the sticky bottom bar with "Cancelar" and "Salvar correção" side by side ("Salvar e relançar" moves up under the title as an `outline` button, 44 px, only for the tickets that can be relaunched). The reason and the summary are at the end, just above the bar, so nobody scrolls back to write it.

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the situation notice), `FieldGroup`, `FieldSet`, `Field`, `Input` (code, plates, numbers), `QuantityInput` (`base="kg"`, 7.2: whole kilos for the weights, up to 3 decimal places for a discount's weight), `DateInput` with the time `Input`, `RadioGroup` (direction), `Checkbox` (avulsa), `AliasCombobox` (6.12; product, participants, discounts), `LabeledValue`, `Textarea`, `Button`, `FormActions`, `ConfirmDialog` (the undo of `ticket.md`), `Skeleton`, `Spinner`, `RequirePermission`.

## Which fields are free

The rule is the API's (`weighing` Correcting a ticket); the page follows it so the person is never sent to an error.

| Group | Fields | When free |
|---|---|---|
| Do not move the stock | Código do ticket, 1ª pesagem, Placa do cavalo, Placas da carreta, Transportadora, Motorista, Cerealista | always |
| Move the stock | Sentido, Peso bruto, Tara, **Descontos**, 2ª pesagem, Produto, Produtor, Cliente, Pesagem avulsa | only while the ticket is Fora do estoque, Aguardando vínculo, Recusado pelo estoque, or Lançamento desfeito |

**The discounts moved to the second group** with "Stock by the final weight" (`docs/product/features/stock-final-weight.md`, AC-6): the stock takes the final weight, the net weight minus the discounts, exact to the gram, so a discount changes what the stock holds, and a correction takes a discount's weight with up to 3 decimal places, as the import does. Before, a posted ticket's discounts were free; now they are corrected like the weights, after the launch is undone, and `repost` posts the new final weight. A discount changed on a ticket sent before the rule is not a special case: the ticket must be undone first all the same.

What the page shows by situation:

| Situation | The `Alert` at the top | The fields that move the stock |
|---|---|---|
| Fora do estoque, Aguardando vínculo | none | free |
| Recusado pelo estoque | `info`, "O estoque recusou este ticket. Corrija o que estiver errado e relance o ticket." plus the cause in words (as in `ticket.md`, from `stock_rejection`); for `ticket_note_has_purchase`, only the cause, because no correction solves it | free |
| Lançamento desfeito | `info`, "O lançamento foi desfeito. Corrija o que estiver errado e relance o ticket." No cause: `stock_rejection` may still hold the code of an older refused reversal, and it is ignored here as in `ticket.md` | free |
| No estoque | `warning`, title "Este ticket está no estoque", the sentence of the wireframe, and the button "Desfazer lançamento" (`outline`) that opens the confirmation of `ticket.md` | locked |
| Aguardando o estoque, Desfazendo no estoque | `info`, title "O estoque está respondendo", "Os campos que mexem no estoque abrem quando ele responder. Costuma levar poucos segundos." plus 6.13 | locked |

While the ticket waits (the last row, or right after "Desfazer lançamento"), the page asks for it again (6.13). When it becomes Lançamento desfeito the locked fields turn into controls with their current values, what the person already typed in the free fields stays, focus does not move, and a polite status says "Situação do ticket: Lançamento desfeito. Os campos que mexem no estoque estão liberados." If the stock refuses to undo, the ticket goes back to No estoque and the notice shows the cause (`ticket.md`).

## Fields

All fields start with the ticket's current value; "free" means by the table above. A field is sent only if the person changed it. The labels are the words of the business (`tara`, `peso bruto`, `1ª pesagem`).

| Field | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Código do ticket | text, `autocomplete="off"` | yes | `scale_code` | "Informe o código do ticket." | `scale_code` |
| Sentido | `RadioGroup`: Entrada, Saída | yes | `direction` | "Escolha o sentido." | `direction` (`inbound`, `outbound`) |
| Peso bruto | `QuantityInput` `base="kg"`, whole kilos, `inputMode="numeric"` | yes | `gross_weight_kg` | "Informe o peso bruto." · "Use um número inteiro de quilos." · "O peso bruto não pode ser menor que a tara." · when the person changed it, above 100.000 kg: "O peso bruto não pode passar de 100.000 kg."; from 60.000 kg, the `ConfirmDialog` of `ticket-manual.md` | `gross_weight_kg` |
| Tara | same | yes | `tare_weight_kg` | "Informe a tara." · "A tara deve ser maior que zero." | `tare_weight_kg` |
| 1ª pesagem | `DateInput` and a time `Input` (`00:00`), Brasília time | yes | `first_weighing_at` | "Informe a data e a hora da 1ª pesagem." · "Data inválida. Use dd/mm/aaaa." · "Hora inválida. Use hh:mm." | `first_weighing_at` (ISO 8601 with offset) |
| 2ª pesagem | same | yes | `second_weighing_at` | the same, and "A 2ª pesagem não pode ser antes da 1ª." | `second_weighing_at` |
| Placa do cavalo (opcional) | text, shown in uppercase; every character that is not a letter or a digit (spaces, hyphens, dots) is dropped as the person types or pastes, as the API does; `autocapitalize="characters"`, `autocomplete="off"`. Helper: "Letras e números, sem espaço ou hífen. Exemplo: ABC1D23." No country format check | no | `tractor_plate` | none (the API refuses only more than 200 characters) | `tractor_plate`; emptying the field sends `null`, which clears the plate |
| Placas da carreta | a list of the same input, one per plate, in the order they came, each with a remove button (`aria-label` "Remover a placa {n} da carreta") and a `link` button "Adicionar placa da carreta" | no | `trailer_plates` | none: the API drops a blank entry, so a slot left empty is dropped when saving and the summary shows the list that results (the field is never stricter than the API, 7) | `trailer_plates` (the whole list, in order) |
| Produto | `AliasCombobox` (product codes of the ticket's scale); clearable; the trigger shows the name as it is on the ticket and its code | no | `product` | none | `product` (an alias id, or `null` to remove) |
| Produtor | `AliasCombobox` (participant codes of the ticket's scale, `partner_type=producer`); clearable | no | the ticket's producer | none | `participants.producer` |
| Cliente | the same with `customer` | no | | none | `participants.customer` |
| Transportadora | the same with `carrier` | no | | none | `participants.carrier` |
| Motorista | the same with `driver` | no | | none | `participants.driver` |
| Cerealista | the same with `grain_merchant` | no | | none | `participants.grain_merchant` |
| Descontos | a list of rows, each with the four fields below; "Adicionar desconto" and a remove button per row; sent whole. **Free only while the ticket is out of the stock** (it moves the stock now, see "Which fields are free"): in the stock the list is a read-only `LabeledValue` per discount with the `Lock` icon, the hidden text "bloqueado: desfaça o lançamento para corrigir", and the line under the section heading "Bloqueado enquanto o ticket está no estoque: Descontos." | no | `discounts` | the group: "Os descontos somam {x} kg e passam do peso líquido ({y} kg). Confira os pesos." | `discounts` |
| — Desconto | `AliasCombobox` (discount codes of the scale); a code already used by another row is disabled | yes, per row | the row's code | "Escolha o desconto." | `discounts[].alias_id` |
| — Medido (opcional) | decimal with comma, up to 3 decimals; the saved value is selected on the first click or tap, so what is typed replaces it (2026-12-24) | no | `measured_value` (the API's string, comma for point) | "Use um número maior ou igual a zero." · "Use até 3 casas decimais." | `discounts[].measured_value`, sent as a decimal string with a point (`"18.5"`), never a float; absent or `null` when empty |
| — Percentual (opcional) | decimal with comma and the suffix `%`, up to 3 decimals; the saved value is selected on the first click or tap, so what is typed replaces it (2026-12-24) | no | `discount_percentage` (the API's string, comma for point) | "Use um percentual de 0 a 100." · "Use até 3 casas decimais." | `discounts[].discount_percentage`, sent the same way |
| — Peso descontado | `QuantityInput` `base="kg"` with **decimals**: decimal comma, up to 3 places, no minus sign, `inputMode="decimal"`, suffix "kg"; a pasted "857.5" or "857,5" is read as 857,5. The value is kept as typed and never rounded: a fourth place is refused with its message, not cut | yes, per row | `weight_kg` (the API's decimal string, comma for point) | "Informe o peso descontado." · "Use até 3 casas decimais." · "Use um número maior ou igual a zero." | `discounts[].weight_kg`, sent as a decimal string with a point (`"857.5"`), never a float; a whole number (`"857"`) is valid |
| Esta é uma pesagem avulsa | `Checkbox` (never a `Switch` inside a form with a Save button, 5.1). Helper: "Caminhão de terceiros pesado na balança. Não entra no estoque e não gera cobrança." | no | `third_party` | none | `third_party` |
| Motivo da correção | `Textarea`, 3 rows, no counter: the limit is never shown until it is reached | yes | empty | "Informe o motivo da correção." · "Use pelo menos 3 caracteres." · "Use no máximo 500 caracteres." (the length counts without the spaces at the ends) | `reason` |

- **Live lines.** Under the weights: "Peso líquido {x} kg · Peso final {y} kg (o que o estoque recebe)", calculated from the bruto, the tara, and the discounts (display only; the scale's discounts are stored as typed, the system never recalculates them). The sum is done in grams with integer math, so a discount of 857,5 kg gives "Peso final 33.442,5 kg", never a rounded 33.442 or 33.443; the figures are written with a comma and without trailing zeros (7.2). Under the discounts: "Total dos descontos: {z} kg" (also with its decimals). When the discounts equal the net weight (or the net weight is 0), the final weight is 0 and an `Alert` `info` (`role="status"`) under the discounts says "O peso final fica em 0 kg: o ticket não vai para o estoque." (AC-7 of "Stock by the final weight": the ticket becomes “Fora do estoque”). When the product is grain, the net and the final also show the sacas in parentheses ("18.000 kg (300 sc)"); whether it is grain comes from the ticket's own `product_category` (`grain`) while the product code is the one the ticket has, and from the `product_category` of the chosen code when the person picks another in the picker. It needs no `product:read` and no call to `GET /products/{id}` (Q69, answered in 14.1). A chosen code that is not linked has no category, so no sacas are shown until it is linked.
- **Avulsa explains itself.** The helper changes with the choice: checked on a ticket that was not avulsa, "Ao salvar, o ticket sai do estoque e fica como “Fora do estoque”."; unchecked on a ticket that was, "Ao salvar, o ticket passa pela mesma checagem de um ticket novo: entra no estoque se o produto e o produtor estiverem vinculados; senão, fica aguardando vínculo." (a ticket with no product, or with a final weight of 0, stays out).
- **Pickers without permission.** A picker whose list the member may not read is replaced by the current value as a `LabeledValue` and the text "Você não tem permissão para ver os códigos da balança." The rest of the form works.
- **The link is shown, not required.** The picker shows the link of each code (6.12), so the person sees whether the ticket will go to the stock after picking it; choosing a code "Sem vínculo" is allowed (the ticket then waits for the link).
- **Names after the correction.** A product or participant chosen in a picker takes the code's current name on the ticket (a code with no name leaves the ticket's name `null`, shown as "Código {código}", 7.10); a discount kept in the list keeps the name it had, and a new one takes its code's name. The summary says so only through the code it names.

## O que vai mudar (the summary)

After the last section, an `h2` "Confirmar a correção" opens the last section, with the summary first and the reason after it. The summary is built from the fields the person changed, in the order of the form, one sentence each, with the registry of field names of `ticket.md`:

- "Peso bruto: de 32.500 kg para 32.800 kg."
- "2ª pesagem: de 14/10/2026 09:12 para 14/10/2026 09:20."
- "Placa do cavalo: de ABC1D23 para ABC1D24." (the plates are personal data and appear here only on screen, never in a toast or a live message)
- "Produtor: de João da Silva (código 15) para Magno (código 87)."
- "Descontos: de 1 desconto para 2 descontos."
- "Peso final: de 17.460 kg para 17.160 kg." (shown whenever a weight or a discount changed the final weight, because the final weight is what the stock receives; display only, worked out from the form as the live line is)
- "Pesagem avulsa: de Não para Sim."
- "Placas da carreta: de DEF2G34, HIJ3K45 para DEF2G34." (an empty list reads "—": "Placa do cavalo: de ABC1D23 para —.")
- "Código do ticket: de 48213 para 48214." and, for a role cleared or filled, "Cliente: de — para Código 7." (a code the scale sent without a name is "Código 7").

The summary heading "O que vai mudar" is an `h3` inside the `h2` "Confirmar a correção". With nothing changed: "Nada foi alterado ainda. Mude o que está errado acima." The list itself is not a live region (it holds plates and names); a visually hidden polite status beside it says only the count, at most once per second ("2 campos para corrigir."). It is what the API will receive, and the same fields go into the correction's "O que mudou" (`ticket.md`); the line "Peso final" is the one exception, a consequence shown for the person's benefit that is not a field and is not sent.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the ticket and the codes the pickers need (the sacas come from the ticket's own `product_category`, Q69) | `GET /tickets/{id}` (`weighing_ticket_get`); the code lists of `AliasCombobox` (6.12) |
| Salvar correção (submit; Enter, except in the reason) | validates, sends `reason` and only the changed fields. With nothing changed it does not send: the summary's text turns into an `Alert` (info) "Você não mudou nenhum campo. Altere o que está errado e informe o motivo." and focus goes to the first field. On 200: toast "Ticket corrigido.", then back to `/balanca/tickets/{id}`, where the block shows the new situation | `PATCH /tickets/{id}` (`weighing_ticket_update`) → 200 with the ticket, with the new correction. The body is `{ reason, scale_code?, direction?, tare_weight_kg?, gross_weight_kg?, first_weighing_at?, second_weighing_at?, tractor_plate?, trailer_plates?, product?, participants?: { producer?, customer?, carrier?, driver?, grain_merchant? }, discounts?, third_party? }`: `product` and each role an alias id or `null` (remove), `discounts` the whole list of `{ alias_id, measured_value?, discount_percentage?, weight_kg }`, `trailer_plates` the whole list, times in ISO 8601 with offset. A field left out stays; a role left out of `participants` stays; any field or role outside this list is a 400 `bad_request`. Only a person can call it (an integration key gets 403) |
| Salvar e relançar (secondary; only for Recusado pelo estoque and Lançamento desfeito, with `ticket:update`) | the same `PATCH`, then, on 200, the relaunch keeping the harvest the ticket already has (`{}`). If both succeed: toast "Ticket corrigido e enviado ao estoque." If the correction is saved and the relaunch fails: the person still goes to the ticket, and an error toast says "Ticket corrigido, mas o estoque não recebeu: {mensagem da API}. Relance pelo ticket." (stays until dismissed). This page has no safra picker: to choose among safras of the same crop that overlap on the ticket's date, the relaunch dialog of `ticket.md` is the way (it shows the safra's type and the help text of the overlap, Q139, 14.1) | `PATCH /tickets/{id}` then `POST /tickets/{id}/repost` with `{}` (`weighing_ticket_repost`; Q30) |
| Desfazer lançamento (in the notice of a ticket No estoque) | the confirmation of `ticket.md`; the page then waits and unlocks the fields | `POST /tickets/{id}/revert` (`weighing_ticket_revert`) |
| Adicionar placa da carreta; Adicionar desconto; the remove buttons | change the lists; the focus goes to the new field, or to the previous one after a removal | none |
| Cancelar | back to the ticket; with unsaved changes asks "Descartar as alterações?" (6.3) | none |

The page does not offer "Salvar e cadastrar outro".

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title at once, then skeleton blocks for the notice and the sections |
| Ready | as in the layout, with the notice that fits the situation |
| Waiting for the stock | the notice with the transitional wording, the live refetch of 6.13, then the unlocked or re-locked fields |
| Submitting | "Salvando…" with `Spinner` on the primary button (on the secondary one, "Salvando e relançando…"); the form `disabled` |
| 422 `invalid` | the API's message under the field in `field` (`reason`, `gross_weight_kg`, `tare_weight_kg`, `first_weighing_at`, `second_weighing_at`, `discounts`, `trailer_plates`, `tractor_plate`); the first invalid control takes focus. A field that is not in the form goes to an `Alert` at the top |
| 422 `ticket_unchanged` | `Alert` (info) in the summary: the API's message ("A correção não altera nenhum campo do ticket."); nothing was recorded |
| 422 `ticket_note_has_purchase` (an entry whose note has a purchase of supplies) | `Alert` at the top with the API's message; what was typed stays |
| 422 `ticket_in_stock` | `Alert` (warning) at the top with the API's message ("Desfaça o lançamento do ticket no estoque antes de corrigir este campo.") and the button "Atualizar o ticket": it asks the ticket again, locks the fields that move the stock, and puts them back to the ticket's values; what was typed in the free fields stays. It happens when a job or the stock moved the ticket while the form was open |
| 404 `not_found` (no `field`) | the API answers 404 for a code that does not exist in the ticket's scale, for a code of another role, and for a ticket that was removed, and does not say which. The page does not guess (section 9): an `Alert` (destructive) at the top with the API's message and the line "Confira o produto, os participantes e os descontos: algum código pode ter deixado de existir.", the pickers are fetched again, and the ticket is read again; if the ticket itself is gone, the page shows the not-found state (6.7), "Voltar para tickets". What was typed stays |
| 409 `conflict` | `Alert` (destructive) at the top with the API's message (the ticket was changed at the same time) and the button "Atualizar o ticket", which reads it again like the `ticket_in_stock` row |
| 403 `forbidden` | toast with the API's message, and the member's permissions are refreshed (section 8) |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| No `ticket:update` | `Alert` (info) "Você pode ver este ticket, mas não pode corrigi-lo." and the button "Voltar ao ticket"; no form |
| No permission to read | `ForbiddenState` |
| Not available (farm) | `NotAvailableState` |
| Success | the toasts above and the ticket page with the "Corrigido" mark |

## Responsive

360 px as above: one column, inputs `h-11` and `text-base`, the pickers open as bottom sheets with the search at the top (6.12), the plate fields use `autocapitalize="characters"`, the weight fields `inputMode="numeric"`, the discounts as blocks. The sticky bar never hides the field in focus (`scroll-margin`). The notice at the top is not sticky.

## Accessibility

- One `h1` "Corrigir ticket 48213"; each section is an `h2`; the groups of plates, discounts, and the participants are `fieldset`s with legends.
- A locked field is text with the `Lock` icon and the hidden words "bloqueado: desfaça o lançamento para corrigir"; the reason it is locked is also written once per section, not only in a tooltip.
- The count of the summary ("2 campos para corrigir.") and the unlocking message are polite live regions; the summary list is not, because it holds plates and names. The notice about a ticket moved by the stock is `role="status"`; the `ticket_in_stock` error is `role="alert"`.
- Every picker, every number, and every date has a visible label. The time field shows the label "Hora" and its accessible name is "Hora da 1ª pesagem" (or "…2ª pesagem"), which contains the visible word (2.5.3). The remove buttons are named by what they remove ("Remover a placa {n} da carreta", "Remover desconto {n}"; on a phone the discount button also shows the words "Remover desconto") and the new field takes focus when one is added.
- The pickers are named by the field: placeholder "Escolha o produto", "Escolha o produtor", "Escolha o cliente", "Escolha a transportadora", "Escolha o motorista", "Escolha a cerealista", "Escolha o desconto"; the search inside is "Buscar {campo em minúsculas}" (the discount one "Buscar desconto"), and the clear button is "Limpar {campo em minúsculas}" (6.12). A picker the member may not read is replaced by the current value ("Nome (código 15)", or "—") and "Você não tem permissão para ver os códigos da balança."; for the discounts, "Adicionar desconto" is then disabled.
- Errors are tied to their field with `aria-describedby`, with an icon and a word; the first invalid field takes focus.
- Plates and names appear on the screen only; none goes into a toast, a live message, or the URL.

## Acceptance criteria covered

From `docs/product/features/ticket-correction.md`:

| AC | Where |
|---|---|
| AC-1 (a plate of a `Posted` ticket is corrected, the stock is not touched) | the free fields stay free in every situation; nothing in the form asks the stock to change |
| AC-2 (no reason, or under 3 characters, is 422) | "Motivo da correção", its messages, and the API's `invalid` on `reason` under the field |
| AC-3 (the ticket shows "Corrigido") | after saving, `ticket.md` shows the badge, the line under the title, and "Correções" |
| AC-4 (a weight of a `Posted` ticket is `ticket_in_stock`) | the weights (and, since the final-weight rule, the discounts) are locked with the reason and the button "Desfazer lançamento"; if it still reaches the API, the `ticket_in_stock` row of the states |
| AC-5 (a `Reverted` ticket is corrected, stays `Reverted`, and the relaunch uses the new weight) | the fields are free; "Salvar correção" keeps the situation; "Salvar e relançar" or the block's "Relançar no estoque" sends it |
| AC-6 (the right producer code of an `AwaitingLinks` ticket, linked, makes it `Requested` in the same request) | the Produtor picker shows the link of each code; after saving, the ticket page shows the new situation |
| AC-7 (a code of another scale is 404) | the pickers list only the ticket's scale; the 404 row of the states (an `Alert`, because the API does not say which code) |
| AC-8 (a broken rule of `register` is 422 `invalid`) | the same rules in the fields' messages (bruto not below tara, 2ª pesagem not before the 1ª, discounts, now with decimals, not above the net); the API's message under the field |
| AC-9 (a request that changes nothing is `ticket_unchanged`) | the summary's empty text, the `Alert` on submit, and the `ticket_unchanged` row |
| AC-10, AC-11 (what the scale resends) | no interface: it concerns the automation |
| AC-12 (a key gets 403) | no interface: the page is for people |
| AC-13 (a removed ticket is 404) | the not-found state |
| AC-14 (the audit holds the whole ticket before and after) | `ticket.md` links to the audit; personal data is anonymized there |
| AC-15 (finance cancels and recreates after revert, update, repost) | the financial paragraph of the undo confirmation (`ticket.md`, settled with the finance screens); the new sale is made from the new movement and does not carry the typed price of the old one (`screens/finance/sale.md`) |

From `docs/product/features/third-party-weighing.md`:

| AC | Where |
|---|---|
| AC-3 (marking a `Posted` ticket is `ticket_in_stock`) | the "Pesagem avulsa" checkbox is locked in the stock, with the same notice |
| AC-4 (marking a `Reverted` or `Rejected` ticket makes it `Skipped` and clears the rejection) | the helper under the checkbox says it; the ticket page then shows "Fora do estoque" and no cause of refusal |
| AC-5 (unmarking sends the ticket to the check of a new one) | the helper under the checkbox; the ticket page shows "Aguardando o estoque" or "Aguardando vínculo" |
| AC-9 (the audit holds the marking and unmarking) | the same record as any correction |

From `docs/product/features/stock-final-weight.md`:

| AC | Where |
|---|---|
| AC-2 (a discount's weight keeps up to 3 decimals; more places or a negative value is 422 `invalid`) | the field "Peso descontado" takes up to 3 places and refuses a fourth with "Use até 3 casas decimais."; no minus sign; sent as a decimal string, never rounded; the API's message under the row if it still answers 422 |
| AC-6 (a posted ticket's discounts are `ticket_in_stock`; once reverted, the correction, with decimals, is accepted, and `repost` posts the new final weight) | the Descontos section is locked while the ticket is in the stock, with the same notice and "Desfazer lançamento"; free once the launch is undone; the live line "Peso final … (o que o estoque recebe)" and the summary's "Peso final" show what the relaunch will post |
| AC-7 (a ticket `AwaitingLinks` or `Skipped` whose discounts equal its net weight is `Skipped`, "Fora do estoque") | the `Alert` under the discounts: "O peso final fica em 0 kg: o ticket não vai para o estoque." |
| AC-9 (a pesagem avulsa with discounts never goes to the stock) | no change: the avulsa checkbox and its helpers |
| AC-14 (the correction's discount fields take up to 3 decimal places) | the field above |

## Open points

- Nothing here is assumed any more: the bodies of `PATCH /tickets/{id}` and of `repost` are the module's own (Q33 is in 14.1). The module is in `backend/openapi.json`. The screen sends `reason` and only the changed fields, as the usecase asks.
- "Salvar e relançar" chains two calls that are not atomic (Q30).
- The sacas come from the ticket's `product_category` and from the chosen code's own (Q69, answered in 14.1). The search of the pickers matches the code too (Q70, answered in 14.1), so a code with no name is found by typing its code.
- The unit of the measured value of a discount (Q27) is not shown.
- Before "Stock by the final weight" the discounts were free in any situation; the owners who used to fix a posted ticket's discount in place now undo the launch first. The page says so where the field is locked, and the line under the discounts shows the new final weight before the relaunch.
- The quick path for the avulsa flag alone (a dialog with the reason) is in `third-party-dialog.md`, so the clerk does not need this long page for that one fix.
