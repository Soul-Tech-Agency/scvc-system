# Novo ticket manual

**Route:** `/balanca/tickets/novo` · **Layout:** App · **Users:** the office clerk (types the paper ticket, the other company's ticket, the load the scale did not register; many in a row), the owner (types one, or checks) · **Permission to open:** the owner, or a member with "Criar ticket manual" (a person only: the scale app's integration key gets 403, and `ticket:create` never opens this page, AC-6); the pickers need `product:read` and `partner:read`, the safra picker `harvest:read` (optional) · **Company kind:** grain merchant only (a farm gets `NotAvailableState`)

Rules: `backend/crates/weighing/docs/tickets.md` (Manual ticket, Ticket), `backend/crates/weighing/docs/stock.md` (Stock), `docs/product/features/manual-ticket.md` (#132, slice S1: AC-1 to AC-11, AC-26). Patterns: `design-system.md` 6.3, 6.4, 6.5, 6.8, 6.12, 6.13, 6.20 (step form: this form is one), 7.2, 7.4, 7.5, 8, 9, 10, 11. Sibling screens: `tickets.md` (the entry button and the "Manual" mark), `ticket.md` (where the person lands), `ticket-correction.md` (changing it later), `ticket-manual.md` (what a manual ticket changes in those three).

Names of API fields and calls follow ADR 0049 (`docs/adr/0049-manual-tickets-storage-model.md`, proposed): `POST /manual-tickets`, `POST /manual-tickets/duplicate-check`, `partners`, `own_stock`, `source_document`, `reason` / `reason_text`, `weight_confirmed`. The frontend reads the generated `schema.ts`, and this file is corrected to it when the contract is built.

## Purpose

Put into the system a load the scale did not register, with the same structure as a scale ticket, so the producer's balance and the stock include it. One job: type what the paper says and register. **The paper does not always have everything, so only the direction, the product, whose grain it is, the plate, the weights and the date are asked** (user, 2026-12-29, BAL-43); the rest waits in one closed group, "Mais dados (opcional)". The ticket goes to the stock in the same request, exactly like a scale ticket (AC-1, AC-13), and the person lands on the ticket to watch the stock answer.

What the page adds to a plain form, because a typed weight is easier to get wrong than the scale's:

1. A **review step** that says in words what the stock will receive, before anything is saved.
2. A **confirmation from 60.000 kg gross** and a **refusal above 100.000 kg** (AC-8).
3. A **warning of a possible duplicate** (same tractor plate, same direction, same day), which never blocks (AC-26).
4. A **reason**, optional since BAL-43 (AC-7): it is what the owner reads when he audits typed weights. A ticket saved without one says "Não informado".

Not on this page, by decision: "Pesagem avulsa" (AC-11), a scale, a scale code, a ticket code typed by hand (the number is the system's, `M-{n}`, AC-5). Left room, not designed: the **photo or PDF of the paper ticket** (S3, AC-25).

## Why steps

The form asks 7 questions, 8 on a Saída (4 in step 1, plus Cliente on a Saída; 3 in step 2), and the closed group, which counts as one (6.20): above the limit of 6, so it is a `StepForm`. It has two data steps and **keeps the review**, although 6.20 asks for one only from three: the duplicate warning, the closed-harvest answer and the sentence of what the stock receives are on it, and they work as before (AC-10, AC-26). The clerk who types many tickets is protected by the rules of 6.20: Enter continues, the form opens on the first step with a required question empty, and "Registrar e adicionar outro" keeps what repeats (see "Register and add another").

```mermaid
flowchart TD
    A["Abre /balanca/tickets/novo"] --> B["Etapa com campo obrigatório vazio"]
    B -->|"Continuar"| C{"Campos da etapa válidos?"}
    C -->|"não"| B
    C -->|"sim, há outra etapa"| B
    C -->|"sim, a próxima é Conferir"| D["Conferir: valida tudo e procura ticket parecido"]
    D -->|"há ticket com a mesma placa, sentido e dia"| E["Aviso de possível duplicado; segue possível"]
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

Steps (names are used in the progress, the `h2`, and the review): **1 O ticket**, **2 As pesagens**, **3 Conferir**. What is optional is at the end of step 2, in "Mais dados (opcional)"; only the Cliente of a Saída is in step 1.

Desktop, step 1:

```
+----------------------------------------------------------------------------------+
| Tickets / Novo ticket manual                                                     |
|                                                                                  |
| Novo ticket manual                                                               |
| Para a carga que a balança não registrou. O ticket só entra no estoque depois    |
| que um responsável aprovar.                                                      |
|                                                                                  |
|  (1) O ticket --- ( 2 ) As pesagens --- ( 3 ) Conferir                           |
|                                                                                  |
| Etapa 1 de 3                                                    [ X Cancelar ]   |
| O ticket                                                                         |
|                                                                                  |
| Sentido                                                                          |
| (o) Entrada   ( ) Saída                                                          |
| Produto                                       Produtor                           |
| [ Soja                              v ]       [ João da Silva                 v ] |
| Só aparecem produtos medidos em quilos.       O dono do grão que entra.          |
| Placa do cavalo                                                                  |
| [ ABC1D23___ ]                                                                   |
| Letras e números, sem espaço ou hífen. Exemplo: ABC1D23.                         |
|                                                                                  |
|                                                              [ Continuar ]       |
+----------------------------------------------------------------------------------+
```

On a **Saída** the help under Produtor is "O dono do grão que sai.", and **Cliente (opcional)** comes right after it ("Quem recebe o grão."): grain can't leave without an owner, and the person who takes it is the other client.

Desktop, step 2 (the live line is the only calculation), with the group closed:

```
| Etapa 2 de 3                                                    [ X Cancelar ]   |
| As pesagens                                                                      |
| Os horários são os de Brasília. O que está no ticket de papel.                   |
|                                                                                  |
| Peso bruto                                    Tara                               |
| [ 32.500 ] kg                                 [ 14.500 ] kg                      |
| Peso líquido 18.000 kg (300 sc)                                                  |
|                                                                                  |
| 2ª pesagem                                                                       |
| [ 15/12/2026 ][cal] [ 09:12 ]                                                    |
| A data e a hora em que a balança fechou o ticket.                                |
|                                                                                  |
| > Mais dados (opcional)                                                          |
|   Descontos, safra, 1ª pesagem, motivo, documento, cliente e transporte.         |
|                                                                                  |
|                                              [ Voltar ] [ Continuar ]            |
```

The same group open (Entrada of a grain product):

```
| v Mais dados (opcional)                                                          |
| Descontos (opcional)                                                             |
| [ Umidade  % ]          [ Impureza  % ]          [ Ardido  % ]                   |
| [ Quebrado % ]          [ Avariado  % ]                                          |
| Safra (opcional)                              1ª pesagem (opcional)              |
| [ Deixar o estoque escolher         v ]       [ dd/mm/aaaa ][cal] [ 00:00 ]      |
| Sem escolher, o estoque usa a safra do        Se ficar vazia, vale a hora da 2ª  |
| período do ticket.                            pesagem.                           |
| Motivo do ticket manual (opcional)                                               |
| (o) Não informado                                                                |
| ( ) Balança fora do ar                                                           |
| ( ) Pesado em outra balança                                                      |
| ( ) Ticket antigo em papel                                                       |
| ( ) Outro                                                                        |
|     Explique o motivo   (só com “Outro”)                                         |
|     [ ______________________________________________ ]                          |
| Nº do documento de origem (opcional)                                             |
| [ 8841__________ ]  O número do ticket de papel ou da outra balança.             |
| Placas da carreta (opcional)                  Cliente (opcional)                 |
| [ DEF2G34___ ] [x]  + Adicionar placa         [ Escolha o cliente             v ] |
| Transportadora (opcional)                     Motorista (opcional)               |
| [ Escolha a transportadora          v ]       [ Escolha o motorista           v ] |
| Cerealista (opcional)                                                            |
| [ Escolha a cerealista              v ]                                          |
```

On a Saída the group has no Descontos and no Cliente (it is in step 1), and "Na saída, o estoque escolhe a safra." takes the place of Safra.

Step 3, `Conferir`, with a possible duplicate (the review of 6.20 plus the two specific blocks):

```
| Etapa 3 de 3                                                    [ X Cancelar ]   |
| Conferir                                                                         |
| Confira os dados. Ainda não foi salvo nada.                                      |
|                                                                                  |
| (!) Atenção: pode ser o mesmo caminhão                                           |
|     Já existe o ticket 48213 com a placa ABC1D23 neste dia. Confira se não é o   |
|     mesmo caminhão. Você ainda pode registrar.                [ Ver o ticket 48213 ] |
|                                                                                  |
| O ticket                                                          [ Editar ]     |
|   Sentido     Entrada                                                            |
|   Produto     Soja                                                               |
|   Produtor    João da Silva                                                      |
|   Placa do cavalo  ABC1D23                                                       |
| As pesagens                                                       [ Editar ]     |
|   Peso bruto  32.500 kg      Tara  14.500 kg      Peso líquido  18.000 kg        |
|   2ª pesagem  15/12/2026 09:12      1ª pesagem  15/12/2026 09:12 (igual à 2ª)    |
|   Descontos —   Safra  O estoque escolhe   Motivo  Não informado   Documento —   |
|   Placas da carreta —   Cliente —   Transportadora —   Motorista —               |
|   Cerealista —                                                                   |
|                                                                                  |
| (i) Ao registrar, o ticket espera a aprovação de um responsável. Depois dela,    |
|     o estoque lança a entrada de 18.000 kg de Soja. O ticket recebe o número     |
|     na hora.                                                                     |
|                                                                                  |
|        [ Voltar ]  [ Registrar e adicionar outro ]  [ Registrar ticket ]         |
```

Phone (360 px, and down to 320 px), step 2: the progress bar and "Etapa 2 de 3", one column at 44 px, the gross weight and the tare one under the other (they are the two numbers the eye compares with the paper, and a side-by-side pair would be under 160 px each), then the 2ª pesagem date and time side by side (date 60%, time 40%), then the closed group, whose whole row is the button. The sticky bar has "Voltar" and "Continuar". The live line "Peso líquido 18.000 kg (300 sc)" sits right under the tare so it stays above the keyboard.

```
+--------------------------------+
| Novo ticket manual             |
| Etapa 2 de 3    [ X Cancelar ] |
| [█████████████░░░░░░░]         |
| As pesagens                    |
| Peso bruto                     |
| [ 32.500            ] kg       |
| Tara                           |
| [ 14.500            ] kg       |
| Peso líquido 18.000 kg (300 sc)|
| 2ª pesagem                     |
| [15/12/2026 ][cal] [ 09:12 ]   |
| > Mais dados (opcional)        |
|   Descontos, safra, 1ª pesagem,|
|   motivo, documento, cliente   |
|   e transporte.                |
|--------------------------------|
| [ Voltar ]    [ Continuar ]    |
+--------------------------------+
```

On `Conferir` on a phone the groups stack, the duplicate `Alert` is the first thing, and "Registrar e adicionar outro" is an `outline` full-width button as the last element of the content, above the bar (6.20), which has "Voltar" and "Registrar ticket".

## Components

`PageHeader` with `Breadcrumb`, `StepForm` (`mode="steps"`, 6.20) with its progress and review, `FieldGroup`, `Field`, `Collapsible` ("Mais dados", 6.3), `RadioGroup` (direction, reason), `ProductCombobox` (6.12; kilograms only, see the field), `PartnerCombobox` (6.12), `HarvestSelect` (6.12), `QuantityInput` (`base="kg"`, whole kilos), `DateInput` and a time `Input` (7.5), `Input` (plates, document), `Input` (the reason's text, one line), `Button`, `Alert` (duplicate, errors, consequence), `ConfirmDialog` (the weight, below), `LabeledValue`, `Quantity`, `DateTime`, `Spinner`, `Skeleton`, `RequirePermission`, `ForbiddenState`, `NotAvailableState`. Nothing new is created.

## Fields

"Required" is the default; optional fields end the label with " (opcional)" (6.3). In the column Step, **+** is "Mais dados (opcional)", the closed group at the end of step 2. The date and time of a weighing are in Brasília time and sent in ISO 8601 with offset. Names of API fields are those of ADR 0049 (see the top).

| Step | Field | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| 1 | Sentido | `RadioGroup`: Entrada, Saída | yes | none (a person chooses; "adicionar outro" keeps it) | "Escolha o sentido." | `direction` (`inbound`, `outbound`) |
| 1 | Produto | `ProductCombobox`, placeholder "Escolha o produto". Lists only products measured in kilograms: the picker asks for 100 and drops the others on the screen, as `excludeCategories` does (6.12), and says under it "Só aparecem produtos medidos em quilos." | yes | none | "Escolha o produto." · the API's `product_not_in_kilograms`: "O ticket só aceita produto medido em quilos." under the field | `product_id` |
| 1 | Produtor | `PartnerCombobox`, placeholder "Escolha o produtor", `typeFirst="producer"` (lists the producers, and "Digite para buscar em todos os parceiros."), with the special first option "Estoque da companhia" (no partner; the spec writes "Estoque próprio", Q-M3). The roles `broker`, `employee`, and `supplier` do not exist in this API (Q-M4). Help: "O dono do grão que entra." (Entrada; "O cliente, dono do grão." until 2026-12-30: Cliente is another field here), "O dono do grão que sai." (Saída), none before the direction is chosen | yes | none | "Escolha o produtor ou o estoque da companhia." (the API says "…o estoque próprio.", under the field the screen's own text wins) | `partners.producer` (a partner id) or `own_stock: true`, never both |
| 1 on a Saída, + on an Entrada | Cliente (opcional) | `PartnerCombobox`, `typeFirst="customer"`, clearable. On a Saída, right after Produtor, with the help "Quem recebe o grão."; choosing or leaving Saída is announced ("Campo do cliente mostrado" / "Campo do cliente oculto"), and what was chosen goes along | no | none | none | `partners.customer` |
| 1 | Placa do cavalo | as in `ticket-correction.md`: uppercase, every character that is not a letter or a digit dropped as typed or pasted, `autocapitalize="characters"`, `autocomplete="off"`; helper "Letras e números, sem espaço ou hífen. Exemplo: ABC1D23." | yes (BAL-43) | empty | "Informe a placa do cavalo." (also with no letter or digit in it) | `tractor_plate` |
| 2 | Peso bruto | `QuantityInput` `base="kg"`, whole kilos, `inputMode="numeric"`, thousands point as typed, suffix "kg" | yes | none | "Informe o peso bruto." · "Use um número inteiro de quilos." · "O peso bruto não pode ser menor que a tara." · "O peso bruto não pode passar de 100.000 kg." | `gross_weight_kg` |
| 2 | Tara | same | yes | none | "Informe a tara." · "A tara deve ser maior que zero." | `tare_weight_kg` |
| 2 | 2ª pesagem | `DateInput` (dd/mm/aaaa, 7.5) and a time `Input` (`hh:mm`, `inputMode="numeric"`), accessible name of the time "Hora da 2ª pesagem". Helper: "A data e a hora em que a balança fechou o ticket." | yes | the date is today (Brasília); the time is empty, so nobody saves a time they did not look at | "Informe a data e a hora da 2ª pesagem." · "Data inválida. Use dd/mm/aaaa." · "Hora inválida. Use hh:mm." · "A data da pesagem não pode ser depois de agora." · "A 2ª pesagem não pode ser antes da 1ª." | `second_weighing_at` |
| + | Safra (opcional) | `HarvestSelect` (6.12) over the crop of the product (`GET /harvests?crop=`), first option "Deixar o estoque escolher" (sends `harvest_id: null`), then the harvests newest first, the first marked "Mais recente"; the safra's type on the second line; the help text of the overlap (Q139) when more than one safra of the crop contains the date. **Only for Entrada, a grain product, and `harvest:read`**; otherwise the field is absent. For **Saída**, a line of plain text takes its place: "Na saída, o estoque escolhe a safra." (AC-9). A product change clears a harvest of another crop | no | "Deixar o estoque escolher" | none; the API's 404 "Safra não encontrada." under the field | `harvest_id` |
| + | 1ª pesagem (opcional) | the same pair. Helper: "Se ficar vazia, vale a hora da 2ª pesagem." | no | empty | "Informe a data e a hora juntas." (one of the two filled) · "Data inválida. Use dd/mm/aaaa." · "Hora inválida. Use hh:mm." · "A data da pesagem não pode ser depois de agora." | `first_weighing_at` (absent when empty: the API uses the 2ª) |
| + | Motivo do ticket manual (opcional) | `RadioGroup` of five: "Não informado", "Balança fora do ar", "Pesado em outra balança", "Ticket antigo em papel", "Outro" (a `fieldset` with this legend) | no (BAL-43) | "Não informado", which sends no `reason`: the API keeps `other` with that text; choosing it again undoes a choice; "adicionar outro" keeps it | none; an API that still requires it answers "Escolha o motivo." on the field | `reason` (`scale_down`, `other_scale`, `paper_ticket`, `other`; absent without a choice) |
| + | Explique o motivo | single-line `Input` (as "Não cobrar"; Enter moves on or submits like any `Input`, never inserts a line break), `maxLength` not set, no counter: the limit is never shown until it is reached; **shown only with "Outro"** and announced as 6.3 says ("Campo do motivo mostrado"); the helper "Escreva pelo menos 10 caracteres."; the minimum is `MANUAL_REASON_OTHER_MIN` = 10 and the technical ceiling `TEXT_MAX_LENGTH` = 10.000 (BAL-32, 2026-12-29; the API's are the same); the text is trimmed and the length counts characters of the trimmed text; a pasted line break is turned into a space as typed, and a control character is refused with its message; the text is a personal field (it never goes in a toast or a live message) | yes, with "Outro" | empty | "Explique o motivo." · "Use pelo menos 10 caracteres." · "Use no máximo 10.000 caracteres." · "O motivo não pode ter quebra de linha nem caracteres de controle." | `reason_text` |
| + | Nº do documento de origem (opcional) | `Input`, `autocomplete="off"`, trimmed; helper "O número do ticket de papel ou da outra balança." At most 60 characters (the counter shows "48/60" from 48), no line breaks | no | empty | "Use no máximo 60 caracteres." | `source_document` |
| + | Placas da carreta (opcional) | the list of the same input, one per plate, each with "Remover a placa {n} da carreta", and the `link` button "Adicionar placa da carreta"; **at most 5 plates**: at 5 the button is disabled and the line "No máximo 5 placas da carreta." shows beside it; a blank slot is dropped on saving | no | none | none | `trailer_plates` |
| + | Transportadora (opcional) | `PartnerCombobox`, `typeFirst="carrier"`, clearable | no | none | none | `partners.carrier` |
| + | Motorista (opcional) | `PartnerCombobox`, `typeFirst="driver"`, clearable | no | none | none | `partners.driver` |
| + | Cerealista (opcional) | `PartnerCombobox`, `typeFirst="grain_merchant"`, clearable | no | none | none | `partners.grain_merchant` |

**Mais dados (opcional) (step 2; user, 2026-12-29, BAL-43).** A `Collapsible` (6.3) whose button is the whole row: the chevron, the name, and, while closed, one line with what is inside ("Descontos, safra, 1ª pesagem, motivo, documento, cliente e transporte."; without "safra" when the field is absent, and only "1ª pesagem, motivo, documento e transporte." on a Saída). It starts closed. **It opens by itself** when something in it already has a value (coming back to the step, a restored draft, the Motivo kept by "adicionar outro"), when a restored draft left out a trailer plate, when the date of the 2ª pesagem falls in more than one safra of the crop (so the help of Safra is read; the person may close it, and it opens again at another such date; the focus stays in the date, so a polite status says the sentence), and when a field in it has an error, of the screen or of the API: the focus goes to that field, and the group can't be closed until the error is gone. After that it closes only by hand. Nothing in it is ever lost or left out by closing it, and `Conferir` always shows all of it.

**Live line (step 2).** "Peso líquido {x} kg" under the tara, worked out from the two fields (display only), with the sacas in parentheses when the chosen product is grain ("18.000 kg (300 sc)": category from the picked product's own data, no second read). With a net weight of 0 (gross equal to tara) an `Alert` `info` (`role="status"`) says "O peso líquido fica em 0 kg: o ticket não vai para o estoque." (the ticket is registered "Fora do estoque", AC-1).

**Descontos (in "Mais dados", Entrada only; user, 2026-12-30).** A `FieldSet` "Descontos (opcional)", first in the group, with the line "Digite o percentual de cada desconto. O sistema calcula os quilos sobre o peso líquido." and five fields in the scale's order: Umidade, Impureza, Ardido, Quebrado, Avariado. Each is a `NumberTextInput` with "%" at the end (`inputMode="decimal"`, up to 3 decimals; "Use um percentual de 0 a 100." · "Use até 3 casas decimais."), and its description is the kilograms worked out, once the weights and the percentage are there. Below, "Total dos descontos: {x} kg · Peso final {y} kg". Above 100% together, under the group: "Os descontos somam mais de 100% do peso líquido.". On a Saída the block is absent and nothing typed is sent. The review shows "Descontos" ("Umidade 4%, Impureza 1%") and "Peso final" when there is one, and the consequence uses the final weight ("O peso final é 0 kg: o ticket é registrado, mas não vai para o estoque." when it is 0).

**Heavy weight, on the field.** From 60.000 kg inclusive, a quiet `FieldDescription` under the gross weight, in `text-muted-foreground` with the icon `TriangleAlert`: "Peso alto: você vai confirmar de novo ao registrar." It never blocks `Continuar`. Above 100.000 kg the error under the field is the message above, and `Continuar` does not move.

**Product and participants** have no "link" idea: they are the company's records, so the ticket is never "Aguardando vínculo" (AC-2) and the form never speaks of codes of the scale.

**Without permission to read a list.** Without `product:read` or `partner:read` the picker is replaced by "Você não tem permissão para ver os produtos." (or "os parceiros."); because Produto and Produtor are required, the page shows the same text in an `Alert` `info` and `Continuar` of step 1 is disabled (6.12). Without `harvest:read` the safra field is absent. Optional partner pickers without permission show the same text and the rest works.

## The review (`Conferir`)

Built as 6.20 says: the `h2` "Conferir", the line "Confira os dados. Ainda não foi salvo nada.", one group per data step with "Editar etapa {nome}", then the consequence, then the buttons. "Safra" is in the review only for grain: no other product has a harvest. This form adds three things, in this order, above and below the groups:

| Block | When | Text | Details |
|---|---|---|---|
| Possible duplicate | a ticket not removed, scale or manual, has the same tractor plate, the same direction, and the second weighing on the same day (Brasília) | Title "Atenção: pode ser o mesmo caminhão". **With the codes** (the member has `ticket:read`): one match "Já existe o ticket {código} com a placa {placa} neste dia. Confira se não é o mesmo caminhão. Você ainda pode registrar."; two or more "Já existem {n} tickets com a placa {placa} neste dia: {código}, {código}. Confira se não é o mesmo caminhão. Você ainda pode registrar." **Without the codes** (no `ticket:read`: the API answers only the count): "Já existe um ticket com a placa {placa} neste dia. Confira se não é o mesmo caminhão. Você ainda pode registrar." / "Já existem {n} tickets com a placa {placa} neste dia. …", and no links | `Alert` `warning` with `TriangleAlert`, **without `role="status"`**: the sentence holds the plate and a plate is never in a live message. A hidden polite status says only "Atenção: pode ser um ticket repetido." With the codes, each is a link that opens the ticket in a new tab ("Ver o ticket 48213", `target="_blank"`, with the hidden text "abre em outra aba") so the typed data is never lost; without them there is no link. It does not block anything and asks nothing: the saving button stays the one confirmation (6.20) |
| Consequence | always | By the case: "Ao registrar, o ticket espera a aprovação de um responsável. Depois dela, o estoque lança a entrada de 18.000 kg de Soja. O ticket recebe o número na hora." (an owner's ticket waits too; written, as the page's description, for `MANUAL_APPROVAL_OFFERED` on) · exit: "…a saída de 18.000 kg de Soja…" · **the sentence never names the producer or any partner** (it is a live region; the name is in the "O ticket" group of the same review, which is not live) · net weight 0: "O peso líquido é 0 kg: o ticket é registrado, mas não vai para o estoque." (it waits for nobody) The weight is the final weight | `Alert` `info`, `role="status"` as 6.20 (no plate or personal text in it) |
| Closed safra | the API refused with the closed-harvest answer (below) | "A safra {safra} está fechada. Reabra a safra para lançar um ticket nela." | `Alert` `destructive` above the groups, `role="alert"`, with the button "Mudar a data" (opens step 2 at the 2ª pesagem) |

**How the duplicate is found.** When the person enters `Conferir`, the page calls `POST /manual-tickets/duplicate-check` with `{ tractor_plate, direction, second_weighing_at }` (a POST, so the plate never travels in a URL; ADR 0049 D11). The API matches tickets not removed, scale or manual, with the same direction, the same plate, and the 2ª pesagem on the same day (Brasília). It answers the matches (`id`, `code`, `origin`, time; at most 5) to a caller with `ticket:read`, and only `{ count }` to one without it; the screen builds the text above from whichever it gets. Only a restored draft opened on `Conferir` has no plate yet: the call waits for it. The same call runs again if the person goes back and comes to `Conferir` with another plate, direction, or day. **While it runs** the review is already usable and the `Alert` appears when the answer comes (the page does not wait for it, and the button is not held); **if it fails** nothing is shown and nothing is lost: the warning is a help, not a rule. A correction never warns.

## Register and add another

- **"Registrar ticket"** (`default`): see the actions. It goes to the new ticket.
- **"Registrar e adicionar outro"** (`secondary`, 6.20): registers, shows the toast "Ticket manual M-{n} registrado. Formulário limpo." with the action "Ver ticket", **keeps** Sentido, Produto, Motivo, and the day of the 2ª pesagem, **clears** the rest (the time, the weights, the participants, the safra, the plates, the document, the text of "Outro"), and opens on the first step with a required question empty (step 1, for the producer). The polite status is "Ticket manual M-{n} registrado. Formulário limpo. Etapa 1 de 3."
- The harvest is cleared because the producer changes the picture; the kept product keeps its crop.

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
| Cancelar | dirty: "Descartar as alterações?" ("O que você digitou será perdido.", "Descartar" / "Continuar editando", 6.3); clean: leaves; goes back to `/balanca/tickets` | none |
| Registrar ticket | validates, confirms the weight when needed, registers; on 201 shows the toast "Ticket manual M-{n} registrado." and goes to `/balanca/tickets/{id}` | `POST /manual-tickets` → 201 with the ticket, in `requested` or `skipped` (final weight 0). Body: `direction`, `product_id`, `partners` (`producer`, `customer`, `carrier`, `driver`, `grain_merchant`), `own_stock`, `harvest_id`, `gross_weight_kg`, `tare_weight_kg`, `first_weighing_at?`, `second_weighing_at`, `tractor_plate`, `trailer_plates?` (at most 5), `reason?` (`scale_down`, `other_scale`, `paper_ticket`, `other`), `reason_text?`, `source_document?`, `weight_confirmed` |
| (on entering `Conferir`) | the duplicate check above | `POST /manual-tickets/duplicate-check` |
| Registrar e adicionar outro | the same call, then the clearing above | the same |
| Ver o ticket {código} (duplicate warning) | opens the other ticket in a new tab | none |
| Começar de novo (restored draft) | the confirmation of 6.20 | none |

Where the person lands: the new ticket's page, because that is where the stock answers (6.13) and where "Corrigir" is. The list opens on "Últimos 7 dias" and a retroactive ticket (the 2ª pesagem months ago) would not be in it; the page is the one place that always shows the ticket that was just typed.

## The draft

A step form keeps a draft in `sessionStorage` (6.20): the values, the step, with the 8-hour expiry. The fields **`tractor_plate` and `trailer_plates` are marked `sensitive`** (decided after the security review; "placas de veículo" joins the list of 6.20) and never reach `sessionStorage`; the notice of a restored draft then says "Por segurança, não guardamos: placa do cavalo, placas da carreta. Preencha de novo.", with the ones that had a value. A draft opened on a later step shows step 1 as still to fill, and registering goes back to it for the plate. A draft of the form of five steps opens on step 1 with everything it had. The reason's text of "Outro" is kept (a typed reason is the person's own words, as the draft rule says) unless `security-qa` says otherwise. The form's `form_id` is `ticket-manual`.

## States and texts

| State | What the user sees |
|---|---|
| Loading | the page header and the step header at once; the pickers show their own skeletons (6.12). There is no initial read |
| Ready | as in the layout, opened on the first step with a required question empty |
| Restored draft | the notice of 6.20 above the step header |
| Searching for a duplicate | nothing visible; the `Alert` appears when the answer arrives |
| Submitting | all controls `disabled`; the saving button shows `Spinner` and "Registrando…" (the second button "Registrando…" too) |
| 422 `invalid` with `field` | back to the step of the field (`direction`, `product_id`, `partners.producer`, `own_stock`, `tractor_plate`, and `partners.customer` on a Saída to 1; all the others to 2, where "Mais dados" opens when the field is in it), the API's message under the field, focus on it, and the polite status of 6.20 "Voltamos para a etapa {n}, {nome}: corrija o campo marcado." |
| 422 `product_not_in_kilograms` | step 1, under Produto: "O ticket só aceita produto medido em quilos." |
| 422, a weight above 100.000 kg | step 2, under Peso bruto: "O peso bruto não pode passar de 100.000 kg." (the screen already refuses it; this is the API's answer if it still comes) |
| 422 `weight_confirmation_required` (field `gross_weight_kg`) | the confirmation dialog opens again (see "The confirmation of the weight"); nothing was written |
| 422 `manual_ticket_harvest_closed` | the `Alert` destructive of `Conferir` with the text of the spec and "Mudar a data" |
| 404 `not_found` (a product, partner, or safra not in the company) | step 1, `Alert` destructive: "Algum cadastro deixou de existir: o produto, um parceiro ou a safra. Escolha de novo." and the pickers are fetched again; what was typed stays |
| 403 `forbidden` | toast with the API's message; the member's permissions are refreshed (8); if the permission is gone the page becomes the no-permission state |
| Lost answer (no response, a timeout, a 5xx) | `Alert` destructive at the top of `Conferir`, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200), in the form that lost the answer of the key's first request | info toast "Este registro já tinha sido salvo. Nada foi duplicado.", then as a success |
| Already saved (200) in any other case, 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of `Conferir`, focused, with "Este registro já tinha sido salvo. Nada foi duplicado." or the API's message; under it, the link "Ver tickets", in another tab (only with `ticket:read`), and the button "Registrar outro"; what was typed stays |
| No permission | `ForbiddenState` with "Você não tem permissão para criar ticket manual." and the link "Voltar para tickets" (only with `ticket:read`) |
| Not available (farm) | `NotAvailableState` |
| Success | the toast and the ticket's page (or the cleared form) |

## Sending again

The same rules as in `../finance/title-form.md`, "Sending again". What is particular here:

- The pending key is of the path `/manual-tickets`. It is stored apart from the draft of the steps; both stay after a lost answer, also when the member leaves the form before it comes.
- "Registrar outro" after "Registrar e adicionar outro" clears the form for another, opened on the first step with a required question empty; otherwise it goes to the ticket's page (without `ticket:read` the form is always cleared).
- The plates are never in the draft. A form opened again asks for the tractor plate before it sends: with the same plate the data is the same; with another one, or without the trailer plates it had, it is other data, and the API answers `idempotency_key_reused`.
- **Weight:** `weight_confirmed` is part of the request, so after the confirmed ticket loses its answer, the same values go again already confirmed, and the dialog doesn't come twice. Any other answer, or a change in the form, makes the next request ask again.
- When the member leaves before the refusal that would open the dialog, a toast shows the API's message: nothing was saved.
- After a lost answer or an earlier record the tickets, their counts and the duplicate check are read again, so the warning on `Conferir` may show the ticket that was saved.
- A repeated ticket taken as a success says "Este registro já tinha sido salvo. Nada foi duplicado." instead of its number, and after "Registrar e adicionar outro" its toast keeps "Ver ticket".

## Responsive

360 px as above: one column, controls `h-11` and `text-base`, the pickers open as bottom sheets (6.12), the row of "Mais dados" and the reason radios are at least 44 px high, the plates `autocapitalize="characters"`, the weights `inputMode="numeric"`, the date and time fields with the numeric keyboard, `enterkeyhint="next"` on every field but the last of the step. The sticky bar never hides the field in focus (`scroll-margin`). From 768 px the progress is the list of steps of 6.20 and the pairs share a row as the wireframes show. `max-w-3xl`.

## Accessibility

- One `h1` "Novo ticket manual"; each step is an `h2`; the review groups are `h3`. Focus follows 6.20 on each step change (the step's `h2`); on `Conferir` it goes to the `h2` "Conferir".
- "Mais dados" is a `button` with `aria-expanded`, right after the time of the 2ª pesagem; the first Tab after opening it goes to its first field.
- The direction and the reason are `fieldset`s with legends and real radios; "Explique o motivo" appears right after the radio group and is announced.
- Every field has a visible label; the time field's name contains the visible word ("Hora da 2ª pesagem", 2.5.3); date format hints are text, not placeholders alone.
- Errors are tied to fields with `aria-describedby`, an icon and a word; the first invalid control takes focus; the polite status "Corrija {n} campos para continuar." as 6.20.
- The duplicate warning, the heavy-weight line, and the closed-safra error are words with icons, never color alone. The plate appears in the page text only; never in a toast, a live message, the URL, or the history of the step (`?etapa=` holds only the number).
- The heavy-weight dialog keeps focus inside, starts on "Voltar", and returns focus to the button that opened it. When the confirmed send fails, focus goes to the error instead.
- Touch targets 44 px on phones; the link "Ver o ticket" in the warning is at least 32 px high with spacing, and says it opens in another tab.
- After a lost answer or an earlier record, focus goes to the `Alert`, and "Ver tickets" says that it opens in another tab.

## Acceptance criteria covered

From `docs/product/features/manual-ticket.md`:

| AC | Where |
|---|---|
| AC-1 (create, the stock check in the same request; the 1ª pesagem optional) | the whole form; the consequence line; "Registrar ticket"; the 1ª pesagem helper |
| AC-2 (links complete at once) | the pickers choose the company's records; no code, no "Sem vínculo" |
| AC-3 (invariants; `product_not_in_kilograms`; 404) | the field messages; the kilograms-only picker and its 422 text; the 404 state |
| AC-4 (no future date) | the message under both weighing fields |
| AC-5 (number `M-{n}`; "Nº do documento de origem") | the consequence line says the number comes on registering; the toast; the field of "Mais dados" |
| AC-6 (permission) | the page's guard and the no-permission state; the entry button of the list is hidden without it |
| AC-7 (reason, optional since BAL-43) | the radios of "Mais dados", "Não informado" by default, "Outro" with a text of at least 10 characters (Q-14 (manual); no visible limit since BAL-32) |
| AC-8 (weight limits) | the refusal above 100.000 kg under the field; the heavy-weight line and the dialog from 60.000 kg inclusive |
| AC-9 (harvest) | the Safra field of "Mais dados" for Entrada; the plain line for Saída |
| AC-10 (closed harvest) | the `Alert` of `Conferir` with the spec's text |
| AC-11 (no pesagem avulsa) | the form has no such option |
| AC-26 (duplicate warning, S1) | the warning block of `Conferir` |

Not designed here: AC-25 attachment (S3, a later slice). Replaced by the user on 2026-12-29: AC-27 "Possível duplicado" mark (S4). Not a screen: AC-13 (the stock's answers, seen on `ticket.md`), AC-18 to AC-21, AC-22, AC-23.

## Open points

- Q-14 (manual) is decided: the "Outro" text is at least 10 characters (the limit of 200 ended with BAL-32), one line, trimmed, as "Não cobrar".
- Settled by ADR 0049: the confirmation field (`weight_confirmed`), who finds the duplicate (the API), the roles of partners, and the length of the document (60).
- Still open: "Estoque da companhia" (used here) or "Estoque próprio" (the spec's word), Q-M3; the ADR's own Q-A1 (does the closed-safra refusal also apply when correcting or reposting).
- Open since BAL-43: whether a paper with only the net weight can be typed as it is (today both weights are asked); what time to use when the paper has only the date (today the time is asked); whether the Cliente of a Saída should be required.
