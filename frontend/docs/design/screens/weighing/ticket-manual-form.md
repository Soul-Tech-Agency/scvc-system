# Novo ticket manual

**Route:** `/balanca/tickets/novo` · **Layout:** App · **Users:** the office clerk (types the paper ticket, the other company's ticket, the load the scale did not register; many in a row), the owner (types one, or checks) · **Permission to open:** the owner, or a member with "Criar ticket manual" (a person only: the scale app's integration key gets 403, and `ticket:create` never opens this page, AC-6); the pickers need `product:read` and `partner:read`, the safra picker `harvest:read` (optional) · **Company kind:** grain merchant only (a farm gets `NotAvailableState`)

Rules: `backend/crates/weighing/docs/tickets.md` (Manual ticket, Ticket), `backend/crates/weighing/docs/stock.md` (Stock), `docs/product/features/manual-ticket.md` (#132, slice S1: AC-1 to AC-11, AC-26). Patterns: `design-system.md` 6.3, 6.4, 6.5, 6.8, 6.12, 6.13, 6.20 (step form: this form is one), 7.2, 7.4, 7.5, 8, 9, 10, 11. Sibling screens: `tickets.md` (the entry button and the "Manual" mark), `ticket.md` (where the person lands), `ticket-correction.md` (changing it later), `ticket-manual.md` (what a manual ticket changes in those three).

Names of API fields and calls follow ADR 0049 (`docs/adr/0049-manual-tickets-storage-model.md`, proposed): `POST /manual-tickets`, `POST /manual-tickets/duplicate-check`, `partners`, `own_stock`, `source_document`, `reason` / `reason_text`, `weight_confirmed`. The frontend reads the generated `schema.ts`, and this file is corrected to it when the contract is built.

## Purpose

Put into the system a load the scale did not register, with the same structure as a scale ticket, so the producer's balance and the stock include it. One job: type what the paper says, say why it is being typed by hand, and register. The ticket goes to the stock in the same request, exactly like a scale ticket (AC-1, AC-13), and the person lands on the ticket to watch the stock answer.

What the page adds to a plain form, because a typed weight is easier to get wrong than the scale's:

1. A **review step** that says in words what the stock will receive, before anything is saved.
2. A **confirmation from 60.000 kg gross** and a **refusal above 100.000 kg** (AC-8).
3. A **warning of a possible duplicate** (same tractor plate, same direction, same day), which never blocks (AC-26).
4. A **reason** that is always chosen, never defaulted (AC-7): it is what the owner reads when he audits typed weights.

Not on this page, by decision: "Pesagem avulsa" (AC-11), a scale, a scale code, a ticket code typed by hand (the number is the system's, `M-{n}`, AC-5). Designed in `ticket-manual-discounts.md` (S2, AC-12): the **discounts** block of step 2, its live line, its group in `Conferir`; this file describes S1 without them. Left room, not designed: the **photo or PDF of the paper ticket** (S3, AC-25).

## Why steps

The form has 17 questions (5 in step 1, 4 in step 2, 3 in step 3, 5 in step 4, the list of trailer plates counted as one), far above the 6 of 6.20, so it is a `StepForm` with a review (4 data steps and the review make the limit of 5). The clerk who types many tickets is protected by the rules of 6.20: Enter continues, the form opens on the first step with a required question empty, and "Registrar e adicionar outro" keeps what repeats (see "Register and add another").

```mermaid
flowchart TD
    A["Abre /balanca/tickets/novo"] --> B["Etapa com campo obrigatório vazio"]
    B -->|"Continuar"| C{"Campos da etapa válidos?"}
    C -->|"não"| B
    C -->|"sim, há outra etapa"| B
    C -->|"sim, a próxima é Conferir"| D["Conferir: valida tudo e procura ticket parecido"]
    D -->|"há ticket (ou apagado na balança, em revisão ou excluído) com a mesma placa, sentido e dia"| E["Aviso de possível duplicado; segue possível"]
    D --> F{"Peso bruto de 60.000 kg ou mais?"}
    E --> F
    F -->|"não"| G["Registrar ticket"]
    F -->|"sim"| H["Diálogo: confirmar o peso bruto"]
    H -->|"Voltar"| D
    H -->|"Confirmar e registrar"| G
    G -->|"201"| I["Vai ao ticket M-n; o estoque responde"]
    G -->|"201 com Registrar e adicionar outro"| J["Formulário limpo, mantém sentido, produto, motivo e o dia"]
    G -->|"422 com campo"| K["Volta à etapa do campo"]
    G -->|"422 safra fechada"| L["Alert na conferência: mude a data ou reabra a safra"]
```

## Layout

Steps (names are used in the progress, the `h2`, and the review): **1 O ticket**, **2 As pesagens**, **3 Motivo e documento**, **4 Transporte e partes (opcional)**, **5 Conferir**. The optional-only step is the last data step (6.20).

Desktop, step 1:

```
+----------------------------------------------------------------------------------+
| Tickets / Novo ticket manual                                                     |
|                                                                                  |
| Novo ticket manual                                                               |
| Para a carga que a balança não registrou. O ticket entra no estoque como o da    |
| balança.                                                                         |
|                                                                                  |
|  (1) O ticket --- ( 2 ) As pesagens --- ( 3 ) Motivo e documento                 |
|                    --- ( 4 ) Transporte e partes --- ( 5 ) Conferir              |
|                                                                                  |
| Etapa 1 de 5                                                    [ X Cancelar ]   |
| O ticket                                                                         |
|                                                                                  |
| Sentido                                                                          |
| (o) Entrada   ( ) Saída                                                          |
| Produto                                       Produtor                           |
| [ Soja                              v ]       [ João da Silva                 v ] |
| Só aparecem produtos medidos em quilos.       Cliente (opcional)                  |
| Safra (opcional)                              [ Escolha o cliente             v ] |
| [ Deixar o estoque escolher         v ]                                          |
| Sem escolher, o estoque usa a safra do período do ticket.                        |
|                                                                                  |
|                                                              [ Continuar ]       |
+----------------------------------------------------------------------------------+
```

Desktop, step 2 (the live line is the only calculation):

```
| Etapa 2 de 5                                                    [ X Cancelar ]   |
| As pesagens                                                                      |
| Os horários são os de Brasília. O que está no ticket de papel.                   |
|                                                                                  |
| Peso bruto                                    Tara                               |
| [ 32.500 ] kg                                 [ 14.500 ] kg                      |
| Peso líquido 18.000 kg (300,00 sc)                                               |
|                                                                                  |
| 2ª pesagem (a que fecha o ticket)             1ª pesagem (opcional)              |
| [ 15/12/2026 ][cal] [ 09:12 ]                 [ dd/mm/aaaa ][cal] [ hh:mm ]      |
| Data e hora da saída da balança.              Se ficar vazia, vale a 2ª pesagem. |
|                                                                                  |
|                                              [ Voltar ] [ Continuar ]            |
```

Step 3:

```
| Etapa 3 de 5                                                    [ X Cancelar ]   |
| Motivo e documento                                                               |
| Por que o ticket foi digitado? Isso fica registrado com o seu nome.              |
|                                                                                  |
| Motivo do ticket manual                                                          |
| ( ) Balança fora do ar                                                           |
| ( ) Pesado em outra balança                                                      |
| ( ) Ticket antigo em papel                                                       |
| ( ) Outro                                                                        |
|     Explique o motivo   (só com «Outro»)                                         |
|     [ ______________________________________________ ]   0/60                   |
|     Escreva pelo menos 10 caracteres.                                            |
|                                                                                  |
| Nº do documento de origem (opcional)                                             |
| [ 8841__________ ]  O número do ticket de papel ou da outra balança.             |
|                                                                                  |
|                                              [ Voltar ] [ Continuar ]            |
```

Step 4 (the last data step; `Continuar` works with everything empty):

```
| Etapa 4 de 5                                                    [ X Cancelar ]   |
| Transporte e partes (opcional)                                                   |
| Nada aqui é obrigatório. Preencha o que o ticket traz.                           |
|                                                                                  |
| Placa do cavalo (opcional)                    Transportadora (opcional)          |
| [ ABC1D23___ ]                                [ Escolha a transportadora      v ] |
| Letras e números, sem espaço ou hífen.        Motorista (opcional)               |
| Placas da carreta (opcional)                  [ Escolha o motorista           v ] |
| [ DEF2G34___ ] [x]  + Adicionar placa         Cerealista (opcional)              |
|                                               [ Escolha a cerealista          v ] |
|                                                                                  |
|                                              [ Voltar ] [ Continuar ]            |
```

Step 5, `Conferir`, with a possible duplicate (the review of 6.20 plus the two specific blocks):

```
| Etapa 5 de 5                                                    [ X Cancelar ]   |
| Conferir                                                                         |
| Confira os dados. Ainda não foi salvo nada.                                      |
|                                                                                  |
| (!) Atenção: pode ser o mesmo caminhão                                           |
|     Já existe o ticket 48213 com a placa ABC1D23 neste dia. Confira se não é o   |
|     mesmo caminhão. Você ainda pode registrar.                [ Ver o ticket 48213 ] |
|                                                                                  |
|  Same warning, one ticket in review (text approved, 2026-12-17, A1):             |
| (!) Atenção: pode ser o mesmo caminhão                                           |
|     Já existe o ticket 48213, apagado na balança e em revisão, com a placa       |
|     ABC1D23 neste dia. Confira se não é o mesmo caminhão. Você ainda pode        |
|     registrar.                                                [ Ver o ticket 48213 ] |
|                                                                                  |
| O ticket                                                          [ Editar ]     |
|   Sentido     Entrada                                                            |
|   Produto     Soja                                                               |
|   Produtor    João da Silva                                                      |
|   Cliente     —                                                                  |
|   Safra       O estoque escolhe                                                  |
| As pesagens                                                       [ Editar ]     |
|   Peso bruto  32.500 kg      Tara  14.500 kg      Peso líquido  18.000 kg        |
|   2ª pesagem  15/12/2026 09:12      1ª pesagem  15/12/2026 09:12 (igual à 2ª)    |
| Motivo e documento                                                [ Editar ]     |
|   Motivo      Pesado em outra balança                                            |
|   Documento   8841                                                               |
| Transporte e partes                                               [ Editar ]     |
|   Placa do cavalo  ABC1D23      Placas da carreta  DEF2G34                       |
|   Transportadora   —   Motorista —   Cerealista —                                |
|                                                                                  |
| (i) Ao registrar, o estoque lança a entrada de 18.000 kg de Soja. O ticket       |
|     recebe o número na hora.                                                     |
|                                                                                  |
|        [ Voltar ]  [ Registrar e adicionar outro ]  [ Registrar ticket ]         |
```

Phone (360 px), step 2: the progress bar and "Etapa 2 de 5", one column at 44 px, the gross weight and the tare one under the other (they are the two numbers the eye compares with the paper, and a side-by-side pair would be under 160 px each), then the 2ª pesagem date and time side by side (date 60%, time 40%), then the 1ª. The sticky bar has "Voltar" and "Continuar". The live line "Peso líquido 18.000 kg (300,00 sc)" sits right under the tare so it stays above the keyboard.

```
+--------------------------------+
| Novo ticket manual             |
| Etapa 2 de 5    [ X Cancelar ] |
| [██████████░░░░░░░░░░]         |
| As pesagens                    |
| Peso bruto                     |
| [ 32.500            ] kg       |
| Tara                           |
| [ 14.500            ] kg       |
| Peso líquido 18.000 kg         |
| (300,00 sc)                    |
| 2ª pesagem                     |
| [15/12/2026 ][cal] [ 09:12 ]   |
| 1ª pesagem (opcional)          |
| [dd/mm/aaaa ][cal] [ hh:mm ]   |
|--------------------------------|
| [ Voltar ]    [ Continuar ]    |
+--------------------------------+
```

On `Conferir` on a phone the groups stack, the duplicate `Alert` is the first thing, and "Registrar e adicionar outro" is an `outline` full-width button as the last element of the content, above the bar (6.20), which has "Voltar" and "Registrar ticket".

## Components

`PageHeader` with `Breadcrumb`, `StepForm` (`mode="steps"`, 6.20) with its progress and review, `FieldGroup`, `Field`, `RadioGroup` (direction, reason), `ProductCombobox` (6.12; kilograms only, see the field), `PartnerCombobox` (6.12), `HarvestSelect` (6.12), `QuantityInput` (`base="kg"`, whole kilos), `DateInput` and a time `Input` (7.5), `Input` (plates, document), `Input` (the reason's text, one line), `Button`, `Alert` (duplicate, errors, consequence), `ConfirmDialog` (the weight, below), `LabeledValue`, `Quantity`, `DateTime`, `Spinner`, `Skeleton`, `RequirePermission`, `ForbiddenState`, `NotAvailableState`. Nothing new is created.

## Fields

"Required" is the default; optional fields end the label with " (opcional)" (6.3). The date and time of a weighing are in Brasília time and sent in ISO 8601 with offset. Names of API fields are those of ADR 0049 (see the top).

| Step | Field | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| 1 | Sentido | `RadioGroup`: Entrada, Saída | yes | none (a person chooses; "adicionar outro" keeps it) | "Escolha o sentido." | `direction` (`inbound`, `outbound`) |
| 1 | Produto | `ProductCombobox`, placeholder "Escolha o produto". Lists only products measured in kilograms: the picker asks for 100 and drops the others on the screen, as `excludeCategories` does (6.12), and says under it "Só aparecem produtos medidos em quilos." | yes | none | "Escolha o produto." · the API's `product_not_in_kilograms`: "O ticket só aceita produto medido em quilos." under the field | `product_id` |
| 1 | Produtor | `PartnerCombobox`, placeholder "Escolha o produtor", `typeFirst="producer"` (lists the producers, and "Digite para buscar em todos os parceiros."), with the special first option "Estoque da companhia" (no partner; the name is decided, Q-17). **Decided (Q-18 + Q-21 (a), 2026-12-16):** the producer search (in the typed search too) hides a partner only when **all** of its types are broker, employee or supplier; a partner with one of them and another type (for example producer and employee) is listed. This is the exclusion option of `PartnerCombobox` listed as a shared change; if the API still refuses a chosen partner, its message appears under the field | yes | none | "Escolha o produtor ou o estoque da companhia." | `partners.producer` (a partner id) or `own_stock: true`, never both |
| 1 | Cliente (opcional) | `PartnerCombobox`, `typeFirst="customer"`, clearable | no | none | none | `partners.customer` |
| 1 | Safra (opcional) | `HarvestSelect` (6.12) over the crop of the product (`GET /harvests?crop=`), first option "Deixar o estoque escolher" (sends `harvest_id: null`), then the harvests newest first, the first marked "Mais recente"; the safra's type on the second line; the help text of the overlap (Q139) when more than one safra of the crop contains the date. **Only for Entrada, a grain product, and `harvest:read`**; otherwise the field is absent. For **Saída**, a line of plain text takes its place: "Na saída, o estoque escolhe a safra." (AC-9). The field appears and goes away with the polite status of 6.3 ("Campos da safra mostrados" / "Campos da safra ocultos"); a product change clears a harvest of another crop | no | "Deixar o estoque escolher" | none; the API's 404 "Safra não encontrada." under the field | `harvest_id` |
| 2 | Peso bruto | `QuantityInput` `base="kg"`, whole kilos, `inputMode="numeric"`, thousands point as typed, suffix "kg" | yes | none | "Informe o peso bruto." · "Use um número inteiro de quilos." · "O peso bruto não pode ser menor que a tara." · "O peso bruto não pode passar de 100.000 kg." | `gross_weight_kg` |
| 2 | Tara | same | yes | none | "Informe a tara." · "A tara deve ser maior que zero." | `tare_weight_kg` |
| 2 | 2ª pesagem | `DateInput` (dd/mm/aaaa, 7.5) and a time `Input` (`hh:mm`, `inputMode="numeric"`), accessible name of the time "Hora da 2ª pesagem". Helper: "A data e a hora em que a balança fechou o ticket." | yes | the date is today (Brasília); the time is empty, so nobody saves a time they did not look at | "Informe a data e a hora da 2ª pesagem." · "Data inválida. Use dd/mm/aaaa." · "Hora inválida. Use hh:mm." · "A data da pesagem não pode ser depois de agora." · "A 2ª pesagem não pode ser antes da 1ª." | `second_weighing_at` |
| 2 | 1ª pesagem (opcional) | the same pair. Helper: "Se ficar vazia, vale a hora da 2ª pesagem." | no | empty | "Informe a data e a hora juntas." (one of the two filled) · "Data inválida. Use dd/mm/aaaa." · "Hora inválida. Use hh:mm." · "A data da pesagem não pode ser depois de agora." | `first_weighing_at` (absent when empty: the API uses the 2ª) |
| 3 | Motivo do ticket manual | `RadioGroup` of four: "Balança fora do ar", "Pesado em outra balança", "Ticket antigo em papel", "Outro" (a `fieldset` with this legend) | yes | none, never defaulted (AC-7); "adicionar outro" keeps it | "Escolha o motivo." | `reason` (a code of the list; names by the Architect) |
| 3 | Explique o motivo | single-line `Input` (as "Não cobrar"; Enter moves on or submits like any `Input`, never inserts a line break), `maxLength` not set so the counter can show an excess, counter "0/200"; **shown only with "Outro"** and announced as 6.3 says ("Campo do motivo mostrado"); the helper "Escreva pelo menos 10 caracteres."; the limits are **two constants** (`MANUAL_REASON_OTHER_MIN` = 10, `MANUAL_REASON_OTHER_MAX` = 200, decided by the user, Q-14 (manual); the API's are the same); the text is trimmed and the length counts characters of the trimmed text; a pasted line break is turned into a space as typed, and a control character is refused with its message; the text is a personal field (it never goes in a toast or a live message) | yes, with "Outro" | empty | "Explique o motivo." · "Use pelo menos 10 caracteres." · "Use no máximo 200 caracteres." · "O motivo não pode ter quebra de linha nem caracteres de controle." | `reason_text` |
| 3 | Nº do documento de origem (opcional) | `Input`, `autocomplete="off"`, trimmed; helper "O número do ticket de papel ou da outra balança." At most 60 characters (Q-19, decided; the counter shows "0/60" from 48), no line breaks | no | empty | "Use no máximo 60 caracteres." | `source_document` |
| 4 | Placa do cavalo (opcional) | as in `ticket-correction.md`: uppercase, every character that is not a letter or a digit dropped as typed or pasted, `autocapitalize="characters"`, `autocomplete="off"`; helper "Letras e números, sem espaço ou hífen. Exemplo: ABC1D23." | no | empty | none | `tractor_plate` |
| 4 | Placas da carreta (opcional) | the list of the same input, one per plate, each with "Remover a placa {n} da carreta", and the `link` button "Adicionar placa da carreta"; **at most 5 plates**: at 5 the button is disabled and the line "No máximo 5 placas da carreta." shows beside it; a blank slot is dropped on saving | no | none | none | `trailer_plates` |
| 4 | Transportadora (opcional) | `PartnerCombobox`, `typeFirst="carrier"`, clearable | no | none | none | `partners.carrier` |
| 4 | Motorista (opcional) | `PartnerCombobox`, `typeFirst="driver"`, clearable | no | none | none | `partners.driver` |
| 4 | Cerealista (opcional) | `PartnerCombobox`, `typeFirst="grain_merchant"`, clearable | no | none | none | `partners.grain_merchant` |

**Live line (step 2).** "Peso líquido {x} kg" under the tara, worked out from the two fields (display only), with the sacas in parentheses when the chosen product is grain ("18.000 kg (300,00 sc)", the sacas written by the app's number helper, always 2 decimals as in `ticket.md`: category from the picked product's own data, no second read). With a net weight of 0 (gross equal to tara) an `Alert` `info` (`role="status"`) says "O peso líquido fica em 0 kg: o ticket não vai para o estoque." (the ticket is registered "Fora do estoque", AC-1). There is no discount line in S1: in S2 the line grows to "Peso líquido … · Descontos … · Peso final …" for an inbound ticket, and step 2 gets a block "Descontos" under the times, all in `ticket-manual-discounts.md`.

**Heavy weight, on the field.** From 60.000 kg inclusive, a quiet `FieldDescription` under the gross weight, in `text-muted-foreground` with the icon `TriangleAlert`: "Peso alto: você vai confirmar de novo ao registrar." It never blocks `Continuar`. Above 100.000 kg the error under the field is the message above, and `Continuar` does not move.

**Product and participants** have no "link" idea: they are the company's records, so the ticket is never "Aguardando vínculo" (AC-2) and the form never speaks of codes of the scale.

**Without permission to read a list.** Without `product:read` or `partner:read` the picker is replaced by "Você não tem permissão para ver os produtos." (or "os parceiros."); because Produto and Produtor are required, the page shows the same text in an `Alert` `info` and `Continuar` of step 1 is disabled (6.12). Without `harvest:read` the safra field is absent. Optional partner pickers without permission show the same text and the rest works.

## The review (`Conferir`)

Built as 6.20 says: the `h2` "Conferir", the line "Confira os dados. Ainda não foi salvo nada.", one group per data step with "Editar etapa {nome}", then the consequence, then the buttons. This form adds three things, in this order, above and below the groups:

| Block | When | Text | Details |
|---|---|---|---|
| Possible duplicate | a ticket not removed, scale or manual, **or a ticket deleted at the scale, still in review or already excluded** (user, 2026-12-17), has the same tractor plate, the same direction, and the second weighing on the same day (Brasília) | Title "Atenção: pode ser o mesmo caminhão" (approved, 2026-12-17). **With the codes** (the member has `ticket:read`): one match "Já existe o ticket {código} com a placa {placa} neste dia. Confira se não é o mesmo caminhão. Você ainda pode registrar."; two or more "Já existem {n} tickets com a placa {placa} neste dia: {código}, {código}. Confira se não é o mesmo caminhão. Você ainda pode registrar." (all approved, 2026-12-17). **In review, with the codes (approved, 2026-12-17):** the code is followed by ", apagado na balança e em revisão". A1, one match: "Já existe o ticket {código}, apagado na balança e em revisão, com a placa {placa} neste dia. Confira se não é o mesmo caminhão. Você ainda pode registrar." A2, several, any in review: "Já existem {n} tickets com a placa {placa} neste dia: {código}; {código}, apagado na balança e em revisão. Confira se não é o mesmo caminhão. Você ainda pode registrar." (the semicolon separates the tickets when one has a phrase; with none in review or excluded the list keeps the commas). The phrase goes only after the codes that are in review. **Excluded at the scale, with the codes (Q-22 (manual), rule decided 2026-12-17; the texts below are PROPOSED):** a ticket "Excluído na balança" (review finished, stock reversed) also counts; its code is followed by ", excluído na balança". One match: "Já existe o ticket {código}, excluído na balança, com a placa {placa} neste dia. Confira se não é o mesmo caminhão. Você ainda pode registrar." Several, any excluded: "Já existem {n} tickets com a placa {placa} neste dia: {código}; {código}, excluído na balança. Confira se não é o mesmo caminhão. Você ainda pode registrar." Mixed with in review: "Já existem {n} tickets com a placa {placa} neste dia: {código}, apagado na balança e em revisão; {código}, excluído na balança. Confira se não é o mesmo caminhão. Você ainda pode registrar." (each phrase only after its own code; a code with no phrase stays bare, and the separator is the semicolon whenever any code has a phrase). **Without the codes** (no `ticket:read`: the API answers only the counts): "Já existe um ticket com a placa {placa} neste dia. Confira se não é o mesmo caminhão. Você ainda pode registrar." / "Já existem {n} tickets com a placa {placa} neste dia. …" (approved, 2026-12-17), and no links. **In review, without the codes (approved, 2026-12-17):** A3, one: "Já existe um ticket, apagado na balança e em revisão, com a placa {placa} neste dia. Confira se não é o mesmo caminhão. Você ainda pode registrar." A4, several: "Já existem {n} tickets com a placa {placa} neste dia, 1 apagado na balança e em revisão. Confira se não é o mesmo caminhão. Você ainda pode registrar." when {m} is 1, "…, {m} apagados na balança e em revisão. …" when more, and "…, todos apagados na balança e em revisão. …" when {m} equals {n}. **Excluded at the scale, without the codes (Q-22 (manual), PROPOSED):** one: "Já existe um ticket, excluído na balança, com a placa {placa} neste dia. Confira se não é o mesmo caminhão. Você ainda pode registrar."; several: "Já existem {n} tickets com a placa {placa} neste dia, 1 excluído na balança. Confira se não é o mesmo caminhão. Você ainda pode registrar." / "…, {k} excluídos na balança. …" / "…, todos excluídos na balança. …". **Mixed, without the codes (PROPOSED):** "Já existem {n} tickets com a placa {placa} neste dia, {m} apagado(s) na balança e em revisão e {k} excluído(s) na balança. Confira se não é o mesmo caminhão. Você ainda pode registrar." with the singular for 1 and the plural for more (for example "…, 1 apagado na balança e em revisão e 2 excluídos na balança. …"); the part for a count of 0 is left out, and when all of them are of one kind "todos" is used as above. The link "Ver o ticket {código}" (approved) stays, one per code, in review or not | `Alert` `warning` with `TriangleAlert`, **without `role="status"`**: the sentence holds the plate and a plate is never in a live message. A hidden polite status says only "Atenção: pode ser um ticket repetido." With the codes, each is a link that opens the ticket in a new tab ("Ver o ticket 48213", `target="_blank"`, with the hidden text "abre em outra aba") so the typed data is never lost; without them there is no link. Never when there is no tractor plate. It does not block anything and asks nothing: the saving button stays the one confirmation (6.20) |
| Consequence | always | By the case: "Ao registrar, o estoque lança a entrada de 18.000 kg de Soja. O ticket recebe o número na hora." (the number `M-{n}` does not exist before saving, so the line never shows it; it appears in the toast and on the ticket) · exit: "…a saída de 18.000 kg de Soja…" · **the sentence never names the producer or any partner** (it is a live region; the name is in the "O ticket" group of the same review, which is not live) · net weight 0: "O peso líquido é 0 kg: o ticket é registrado, mas não vai para o estoque." The weight is the net weight now (S2 turns it into the final weight) | `Alert` `info`, `role="status"` as 6.20 (no plate or personal text in it) |
| Closed safra | the API refused with the closed-harvest answer (below) | "A safra {safra} está fechada. Um dono precisa reabrir a safra para lançar um ticket nela." (D-51, approved 2026-12-16: one text for everyone, owner or not; the screen shows this text, not the API's `message`, for this code) | `Alert` `destructive` above the groups, `role="alert"`, with the button "Mudar a data" (opens step 2 at the 2ª pesagem) |

**How the duplicate is found.** When the person enters `Conferir` with a tractor plate, the page calls `POST /manual-tickets/duplicate-check` with `{ tractor_plate, direction, second_weighing_at }` (a POST, so the plate never travels in a URL; ADR 0049 D11). The API matches tickets not removed, scale or manual, **plus tickets deleted at the scale, in review or excluded** (user, 2026-12-17), with the same direction, the same plate, and the 2ª pesagem on the same day (Brasília). It answers the matches (`id`, `code`, `origin`, time; at most 5) to a caller with `ticket:read`, and only `{ count }` to one without it; the screen builds the text above from whichever it gets.

**Contract needed (backend):** the check must say, for each matched ticket, its scale-removal state: a field per match (provisional name `scale_removal_state`: `none`, `in_review`, `excluded`) for a caller with `ticket:read`; and, for a caller without it, two counts next to `count` (provisional `in_review_count` and `excluded_count`: how many of the matches are in review and how many are excluded at the scale; the rest are plain). Without them the screen cannot write the in-review and excluded variants and shows the plain text. A ticket "Excluído na balança" (review finished, stock reversed) is a match too (Q-22 (manual)). The mermaid box and the match rule of the spec (`manual-ticket.md`, AC-26) must say that a ticket deleted at the scale and in review counts. With no tractor plate the call is not made. The same call runs again if the person goes back and comes to `Conferir` with another plate, direction, or day. **While it runs** the review is already usable and the `Alert` appears when the answer comes (the page does not wait for it, and the button is not held); **if it fails** nothing is shown and nothing is lost: the warning is a help, not a rule. A correction never warns.

## Register and add another

- **"Registrar ticket"** (`default`): see the actions. It goes to the new ticket.
- **"Registrar e adicionar outro"** (`secondary`, 6.20): registers, shows the toast "Ticket manual M-{n} registrado. Formulário limpo." with the action "Ver ticket", **keeps** Sentido, Produto, Motivo, and the day of the 2ª pesagem, **clears** the rest (the time, the weights, the participants, the safra, the plates, the document, the text of "Outro"), and opens on the first step with a required question empty (step 1, for the producer). The polite status is "Ticket manual M-{n} registrado. Formulário limpo. Etapa 1 de 5."
- The harvest is cleared because the producer changes the picture; the kept product keeps its crop.

## A clerk without `ticket:read`

The permission to create (`manual_ticket:create`) does not include reading tickets (ADR 0049 D11), so a clerk may be able to type a ticket and not open any ticket page or the list. For that member the screen never leads to a page they cannot open:

| Part | Without `ticket:read` |
|---|---|
| "Registrar ticket" | behaves as "Registrar e adicionar outro": it registers, stays on the form, and clears it as above (keeps Sentido, Produto, Motivo, the day). It is the only saving button: "Registrar e adicionar outro" is not drawn, because it would do the same |
| Toast | "Ticket manual M-{n} registrado. Formulário limpo." with **no** "Ver ticket"; the number `M-{n}` in it is the clerk's proof of what was typed. The polite status is the same as the one above |
| Cancelar | goes to `/` (the home, which sends the member to the first page they may open, `navigation.md`), not to `/balanca/tickets` |
| Breadcrumb | the first item "Tickets" is plain text, not a link; below 640 px there is no breadcrumb (as 6.20) |
| Duplicate warning | with the count only and no links (above) |
| No-permission state | "Voltar para tickets" is shown only with `ticket:read`; otherwise the link is "Ir para o início" (to `/`) |
| How they reach the form | the list's button "Novo ticket manual" is on a page they cannot open, so the sidebar needs its own entry under Balança, "Novo ticket manual" (icon `PenLine`, to `/balanca/tickets/novo`), shown with `manual_ticket:create` and hidden when the member also has `ticket:read` (the list's button is enough). It is a shared change to `navigation.md` and the shell registry, in the report |

## The confirmation of the weight

When the gross weight is 60.000 kg or more, pressing "Registrar ticket" (or "Registrar e adicionar outro") opens a `ConfirmDialog` (`Dialog`-like, closes only by its buttons and Esc; the focus starts on "Voltar", 6.4):

```
+--------------------------------------------------------------+
| Confirmar o peso bruto de 62.300 kg?                         |
| O peso bruto é de 60.000 kg ou mais. Confira se você não     |
| digitou um número a mais. O limite é 100.000 kg.             |
|                                                              |
| Peso bruto 62.300 kg · Tara 14.500 kg · Líquido 47.800 kg    |
|                                                              |
|                       [ Voltar ] [ Confirmar e registrar ]   |
+--------------------------------------------------------------+
```

"Voltar" closes the dialog and leaves the person on `Conferir`; "Confirmar e registrar" is `default`, shows `Spinner` and "Registrando…", and sends the request with `weight_confirmed: true`. The dialog never opens when the weight is below 60.000 kg, and **the request without the confirmation is never sent for a weight from 60.000 kg**: if the API still answers 422 `weight_confirmation_required` (a limit moved after the page loaded), the dialog opens again.

## Actions

| Action | What it does | Call |
|---|---|---|
| Continuar | checks the step; moves on; on the last data step goes to `Conferir`, which checks every step | none |
| Voltar | previous step, never checks, never asks | none |
| Editar (in `Conferir`) | opens that step; its only button is "Voltar à conferência" (6.20) | none |
| Cancelar | dirty: "Descartar as alterações?" ("O que você digitou será perdido.", "Descartar" / "Continuar editando", 6.3); clean: leaves; goes back to `/balanca/tickets` (to `/` without `ticket:read`) | none |
| Registrar ticket | validates, confirms the weight when needed, registers; on 201 shows the toast "Ticket manual M-{n} registrado." and goes to `/balanca/tickets/{id}` | `POST /manual-tickets` → 201 with the ticket, in `requested` or `skipped` (final weight 0). Body: `direction`, `product_id`, `partners` (`producer`, `customer`, `carrier`, `driver`, `grain_merchant`), `own_stock`, `harvest_id`, `gross_weight_kg`, `tare_weight_kg`, `first_weighing_at?`, `second_weighing_at`, `tractor_plate?`, `trailer_plates?` (at most 5), `reason` (`scale_down`, `other_scale`, `paper_ticket`, `other`), `reason_text?`, `source_document?`, `weight_confirmed` |
| (on entering `Conferir`) | the duplicate check above | `POST /manual-tickets/duplicate-check` |
| Registrar e adicionar outro | the same call, then the clearing above | the same |
| Ver o ticket {código} (duplicate warning) | opens the other ticket in a new tab | none |
| Começar de novo (restored draft) | the confirmation of 6.20 | none |

Where the person lands (with `ticket:read`; without it see "A clerk without `ticket:read`"): the new ticket's page, because that is where the stock answers (6.13) and where "Corrigir" is. The list opens on "Últimos 7 dias" and a retroactive ticket (the 2ª pesagem months ago) would not be in it; the page is the one place that always shows the ticket that was just typed.

## The draft

A step form keeps a draft in `sessionStorage` (6.20): the values, the step, with the 8-hour expiry. The fields **`tractor_plate` and `trailer_plates` are marked `sensitive`** (decided after the security review; "placas de veículo" joins the list of 6.20) and never reach `sessionStorage`; the notice of a restored draft then says "Por segurança, não guardamos: placas. Preencha de novo." when a plate had a value. The reason's text of "Outro" is kept (a typed reason is the person's own words, as the draft rule says) unless `security-qa` says otherwise. The form's `form_id` is `ticket-manual`.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the page header and the step header at once; the pickers show their own skeletons (6.12). There is no initial read |
| Ready | as in the layout, opened on the first step with a required question empty |
| Restored draft | the notice of 6.20 above the step header |
| Searching for a duplicate | nothing visible; the `Alert` appears when the answer arrives |
| Submitting | all controls `disabled`; the saving button shows `Spinner` and "Registrando…" (the second button "Registrando…" too) |
| 422 `invalid` with `field` | back to the step of the field (`direction`, `product_id`, `partners.*`, `own_stock`, `harvest_id` to 1; `gross_weight_kg`, `tare_weight_kg`, `first_weighing_at`, `second_weighing_at` to 2; `reason`, `reason_text`, `source_document` to 3; `tractor_plate`, `trailer_plates` to 4), the API's message under the field, focus on it, and the polite status of 6.20 "Voltamos para a etapa {n}, {nome}: corrija o campo marcado." |
| 422 `product_not_in_kilograms` | step 1, under Produto: "O ticket só aceita produto medido em quilos." |
| 422, a weight above 100.000 kg | step 2, under Peso bruto: "O peso bruto não pode passar de 100.000 kg." (the screen already refuses it; this is the API's answer if it still comes) |
| 422 `weight_confirmation_required` (field `gross_weight_kg`) | the confirmation dialog opens again (see "The confirmation of the weight"); nothing was written |
| 422 `manual_ticket_harvest_closed` | the `Alert` destructive of `Conferir` with the text of the spec and "Mudar a data" |
| 404 `not_found` (a product, partner, or safra not in the company) | step 1, `Alert` destructive: "Algum cadastro deixou de existir: o produto, um parceiro ou a safra. Escolha de novo." and the pickers are fetched again; what was typed stays |
| 403 `forbidden` | toast with the API's message; the member's permissions are refreshed (8); if the permission is gone the page becomes the no-permission state |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; the person stays on `Conferir` with everything typed |
| No permission | `ForbiddenState` with "Você não tem permissão para criar ticket manual." and the link "Voltar para tickets" (only with `ticket:read`) |
| Not available (farm) | `NotAvailableState` |
| Success | the toast and the ticket's page (or the cleared form) |

## Responsive

360 px as above: one column, controls `h-11` and `text-base`, the pickers open as bottom sheets (6.12), the reason radios are 44 px high rows, the plates `autocapitalize="characters"`, the weights `inputMode="numeric"`, the date and time fields with the numeric keyboard, `enterkeyhint="next"` on every field but the last of the step. The sticky bar never hides the field in focus (`scroll-margin`). From 768 px the progress is the list of steps of 6.20 and the pairs share a row as the wireframes show. `max-w-3xl`.

## Accessibility

- One `h1` "Novo ticket manual"; each step is an `h2`; the review groups are `h3`. Focus follows 6.20 on each step change (the step's `h2`); on `Conferir` it goes to the `h2` "Conferir".
- The direction and the reason are `fieldset`s with legends and real radios; "Explique o motivo" appears right after the radio group and is announced.
- Every field has a visible label; the time field's name contains the visible word ("Hora da 2ª pesagem", 2.5.3); date format hints are text, not placeholders alone.
- Errors are tied to fields with `aria-describedby`, an icon and a word; the first invalid control takes focus; the polite status "Corrija {n} campos para continuar." as 6.20.
- The duplicate warning, the heavy-weight line, and the closed-safra error are words with icons, never color alone. The plate appears in the page text only; never in a toast, a live message, the URL, or the history of the step (`?etapa=` holds only the number).
- The heavy-weight dialog keeps focus inside, starts on "Voltar", and returns focus to the button that opened it.
- Touch targets 44 px on phones; the link "Ver o ticket" in the warning is at least 32 px high with spacing, and says it opens in another tab.

## Acceptance criteria covered

From `docs/product/features/manual-ticket.md`:

| AC | Where |
|---|---|
| AC-1 (create, the stock check in the same request; the 1ª pesagem optional) | the whole form; the consequence line; "Registrar ticket"; the 1ª pesagem helper |
| AC-2 (links complete at once) | the pickers choose the company's records; no code, no "Sem vínculo" |
| AC-3 (invariants; `product_not_in_kilograms`; 404) | the field messages; the kilograms-only picker and its 422 text; the 404 state |
| AC-4 (no future date) | the message under both weighing fields |
| AC-5 (number `M-{n}`; "Nº do documento de origem") | the consequence line says the number comes on registering; the toast; the field of step 3 |
| AC-6 (permission) | the page's guard and the no-permission state; the entry button of the list is hidden without it |
| AC-7 (reason) | the radios, "Outro" with a text of 10 to 200 characters (Q-14 (manual), decided) |
| AC-8 (weight limits) | the refusal above 100.000 kg under the field; the heavy-weight line and the dialog from 60.000 kg inclusive |
| AC-9 (harvest) | the Safra field for Entrada; the plain line for Saída |
| AC-10 (closed harvest) | the `Alert` of `Conferir` with the spec's text |
| AC-11 (no pesagem avulsa) | the form has no such option |
| AC-26 (duplicate warning, S1) | the warning block of `Conferir`, with the in-review variants; its texts are approved (2026-12-17), including the in-review ones (A1 to A4), except the "excluído na balança" variants (Q-22), which are proposed. AC-26a: see the spec |

Not designed here (later slices): AC-12 discounts (S2), AC-25 attachment (S3), AC-27 "Possível duplicado" mark (S4). Not a screen: AC-13 (the stock's answers, seen on `ticket.md`), AC-18 to AC-21, AC-22, AC-23.

## Open points

- Q-14 (manual) is decided: the "Outro" text is 10 to 200 characters, one line, trimmed, as "Não cobrar".
- Settled by ADR 0049: the confirmation field (`weight_confirmed`), who finds the duplicate (the API), the roles of partners, and the length of the document (60, Q-19).
- Decided 2026-12-16: Q-17 (the option is "Estoque da companhia"; Q-M3 closed), Q-18 + Q-21 (a) (the producer search hides a partner only when all its types are broker, employee or supplier), Q-19 (60 characters), Q-20 (a) (the closed-safra refusal holds on a person's correction of date, product or direction and on a person's repost; automatic reposts are not refused; Q-A1 closed, see `ticket-manual.md`).
- Q-16 (a), for S2 (not designed here): the manual discount kinds are managed by the owner or by `discount_alias:update`; everyone else only picks from the list in step 2's "Descontos" block.
- Q-M6 (the no-future-date rule also holds on a correction, same text) and Q-M7 (the closed-harvest alert of a correction that changes only product or direction has no button) are decided, 2026-12-16.
- No open point remains in S1.
