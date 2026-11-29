# Cadastrar ou editar contrato de serviço

**Routes:** `/comercial/contratos/servico/novo` (optional `cliente`, `produto`, `safra` in the URL) and `/comercial/contratos/servico/{id}/editar` · **Layout:** App · **Users:** the office clerk, the owner · **Permission to open:** owner or `service_contract:create` (new); owner or `service_contract:read` (edit), which is read-only without `service_contract:update` and for a closed contract. Choosing the client, product, and harvest needs `partner:read`, `product:read`, and `harvest:read` · **Company kinds:** grain merchant only

Rules: `docs/product/features/service-contracts.md` (AC-1 to AC-5, AC-7, AC-19, AC-20), `docs/adr/0034-service-contracts.md` (D1, D4, D6, D10) and `.openapi.yaml` (`finance_service_contract_register`, `finance_service_contract_update`), `backend/crates/finance/docs/service-contracts.md`. Patterns: `design-system.md` 6.3, 6.12, 6.20, 7.1, 7.2, 7.3, 7.5, 7.14, 8, 9. The models are `contract-form.md` (number, payment, delivery) and `partner-contract-form.md` (a form that leaves most of a contract out). Names: `service-contracts.md`.

## Purpose

Register what was agreed with a client for cleaning and drying: whose grain, which product and harvest, which services at what price, how the weight is counted, when the client pays, in which period, and whether the withdrawal fee is waived. The form is **much smaller than a purchase or sale contract's**: no kind, no price per saca of grain, no "a fixar", no quantity of grain to deliver, no broker, no classification standard, no other buyers, no barter (AC-4). The API refuses any of those fields, so the form never has them.

**No price is ever filled in** (AC-3, S1). Every price and the base moisture start empty and are typed by the user, in every state of the form, on a new contract and on an edit. The only defaults are the ones that are not money: the billing weight (the net weight, S3) and the dates.

Two parts are hard and have their own help on screen: **how each service is charged** (per saca, per tonne, or per moisture point) and **what it means to waive the withdrawal fee**. Each shows its own consequence in plain words, so the clerk can check it against the paper before saving.

## Steps (new contract)

The new contract has more than 6 questions, so it is a step form (6.20): **5 steps, the review included**. The edit page is one page with the same sections.

| # | Etapa | Questions (labels) | Shows when | API fields it holds |
|---|---|---|---|---|
| 1 | O contrato | "Número do contrato", "Cliente", "Produto", "Safra" | always | `number` (optional on the API), `partner_id`, `product_id`, `harvest_id` |
| 2 | Serviços e preços | the lines editor (`ServiceLinesField`: counts as 4), "Peso usado na cobrança" | always | `lines[]`, `billing_basis` |
| 3 | Período e pagamento | "Período, de", "Período, até", "Pagamento", "Prazo" with "Dias" or "Data de vencimento" | always | `delivery_from`, `delivery_until`, `payment_modality`, `payment_term_days`, `payment_due_on` |
| 4 | Estimativa e retirada (opcional) | "Quantidade estimada (opcional)", "Isenta taxa de retirada" (with "Isenta até" under it, when checked), "Observações (opcional)" | always | `estimated_quantity`, `waives_withdrawal_fee`, `waives_withdrawal_fee_until`, `notes` |
| 5 | Conferir | the groups of 1 to 4 with "Editar", and the consequence sentence | always | none |

- Step 4 is entirely optional ("Estes dados são opcionais. Continue se não tiver agora.").
- **Errors to steps:** `number` (and the 409 `service_contract_number_in_use`), `partner_id`, `product_id`, `harvest_id` to 1; `lines[i].*` and `billing_basis` to 2; `delivery_*`, `payment_*` to 3; `estimated_quantity`, `waives_withdrawal_fee`, `waives_withdrawal_fee_until`, `notes` to 4.
- **Link parameters** (`cliente`, `produto`, `safra`) answer step 1; a form opened from a link opens on step 2.- **The number's suggestion** is asked as soon as the form opens (`GET /service-contracts/next-number`), see "The number on the form".
- **Draft:** `formId` is `contrato-de-servico`. Nothing is `sensitive` (no document, no key). The prices are kept in the draft: they are the user's typing, not personal data.
- **"Cadastrar e adicionar outro"** is not offered: each contract is one client's paper.

```mermaid
flowchart TD
    A["Etapa 1: número, cliente, produto, safra"] --> B["Etapa 2: serviços, preços, peso usado"]
    B --> C["Etapa 3: período e pagamento"]
    C --> D["Etapa 4 (opcional): estimativa, retirada, observações"]
    D --> E["Conferir"]
    E -->|"Cadastrar contrato de serviço"| F["POST /service-contracts"]
    F -->|"201"| G["toast e a página do contrato"]
    F -->|"409 número repetido"| A
    F -->|"422 com campo"| H["volta à etapa do campo"]
```

## Layout

Step 2, desktop (the heart of the form):

```
+------------------------------------------------------------------+
| Contratos de serviço / Novo contrato de serviço                  |
|                                                                  |
| Novo contrato de serviço                                         |
| (1) O contrato --- (2) Serviços e preços --- (3) Período e pagamento --- (4) ... --- (5) Conferir |
|                                                                  |
| Etapa 2 de 5                                      [ X Cancelar ] |
| Serviços e preços                                                |
| Escolha os serviços e digite o preço de cada um. O preço é só    |
| seu: o sistema não sugere nenhum.                                |
|                                                                  |
| [x] Limpeza                                                      |
|   Como cobrar                                                    |
|   (•) Por saca     ( ) Por tonelada                              |
|   Preço                                                          |
|   [ R$ 1,50 ] por saca                                           |
|   Exemplo: um ticket de 30.000 kg (500,00 sc) paga R$ 750,00.    |
|                                                                  |
| [x] Secagem                                                      |
|   Como cobrar                                                    |
|   ( ) Por saca  ( ) Por tonelada  (•) Por ponto de umidade       |
|   Preço                              Umidade base                |
|   [ R$ 1,00 ] por saca por ponto     [ 14,000 ] %               |
|   Exemplo: 30.000 kg com 18% de umidade, base 14%: 4 pontos      |
|   × 500,00 sc × R$ 1,00 = R$ 2.000,00.                           |
|                                                                  |
| Peso usado na cobrança                                           |
| (•) Peso líquido, antes dos descontos                            |
|     O peso da balança, sem os descontos de umidade e impureza.   |
| ( ) Peso final, depois dos descontos                             |
|     O peso que fica no estoque do cliente, já com os descontos.  |
|                                                                  |
|                                         [ Voltar ] [ Continuar ] |
+------------------------------------------------------------------+
```

The numbers in the wireframe are examples drawn only to show the shape; **the real form opens with every price and the base moisture empty**, and the example lines appear only after the user typed a price.

Review (step 5), desktop:

```
| Etapa 5 de 5                                      [ X Cancelar ] |
| Conferir                                                         |
| Confira os dados. Ainda não foi salvo nada.                      |
|                                                                  |
| O contrato                                            [ Editar ] |
|   Número         001/2026                                        |
|   Cliente        Porto Cereais                                   |
|   Produto        Soja · Soja 2025/26                             |
| Serviços e preços                                     [ Editar ] |
|   Limpeza        R$ 1,50 por saca                                |
|   Secagem        R$ 1,00 por saca por ponto acima de 14%         |
|   Peso           Peso líquido, antes dos descontos               |
| Período e pagamento                                   [ Editar ] |
|   Período        01/11/2026 a 31/12/2026                         |
|   Pagamento      Cada medição é cobrada 30 dias depois dela.     |
| Estimativa e retirada                                 [ Editar ] |
|   Estimativa     —                                               |
|   Taxa de retirada  Isenta até 31/12/2026                        |
|   Observações    —                                               |
|                                                                  |
| (i) Ao cadastrar, o contrato fica aberto. Você vincula os tickets|
|     do cliente e cobra por medição; cada medição vira uma conta  |
|     a receber. Cobrar não muda o estoque do cliente.             |
|                                                                  |
|          [ Voltar ] [ Cadastrar contrato de serviço ]            |
```

The edit page keeps one page with four sections (`h2` and a `Separator`): "O contrato", "Serviços e preços", "Período e pagamento", "Estimativa e retirada". `max-w-2xl`. Title "Contrato de serviço {número} · {cliente}"; breadcrumb "Contratos de serviço / {número} / Editar" (the first crumb links to `/comercial/contratos/servico`).

## Components

`PageHeader` with `Breadcrumb`, `StepForm` (6.20: new) and the page with sections (edit), `FieldGroup`, `Field`, `FieldSet`, `Input` (the number, the days), `PartnerCombobox`, `ProductCombobox` (grain), `HarvestSelect`, `ServiceLinesField` (below), `RadioGroup` (bordered options), `MoneyInput`, `DecimalInput` (7.14, the base moisture), `QuantityInput`, `DateInput`, `Checkbox`, `Textarea`, `Alert`, `FormActions`, `ConfirmDialog` (`simple`: the leave guard), `LabeledValue` (the locked parts), `Skeleton`, `Spinner`.

**New local components** (`features/finance`): `ServiceLinesField` (the editor of the lines) and `ServiceContractName`. `DecimalInput` leaves `features/drying` for `components/shared`, because two features use it now (a feature never imports another; `components.md`).

**Why a `Checkbox` and not a `Switch` for "Isenta taxa de retirada":** the form has a Save button, and a `Switch` is only for what applies at once (5.1).

## The lines editor (`ServiceLinesField`)

Two fixed blocks, one per `service_type`: **Limpeza** (`cleaning`) and **Secagem** (`drying`). The API takes at most one line per type (AC-2), so the form never offers a second line of the same type and has no "Adicionar linha". A type that "only grows" (a storage fee, #24, may come later) is a new block, not a new pattern.

Each block is a `FieldSet` with a `Checkbox` as its legend ("Limpeza", "Secagem"). Unchecked, the block shows nothing else. Checked, it shows:

1. **"Como cobrar"**: a `RadioGroup` of bordered options, 44 px rows on a phone, **with no option chosen at the start** (the model is part of the money: a price per saca typed as if it were per tonne would silently bill 1.000 times too little or too much, so the choice is one deliberate tap). The price field is disabled until it is made, with the helper "Escolha como cobrar primeiro."

| Option | Line under it | Available |
|---|---|---|
| Por saca | "Um valor por saca de 60 kg do peso usado." (`per_sack`) | Limpeza, Secagem |
| Por tonelada | "Um valor por tonelada do peso usado." (`per_ton`) | Limpeza, Secagem |
| Por ponto de umidade | "Um valor por saca, por cada ponto de umidade acima da umidade base." (`per_sack_per_moisture_point`) | Secagem only; for Limpeza the option is not drawn |

2. **"Preço"**: `MoneyInput` with the addon "por saca", "por tonelada", or "por saca por ponto" (the addon is part of the field's accessible name). Starts empty, always.
3. **"Umidade base"**: `DecimalInput` with the suffix "%", range 0 to 100, up to 3 decimals; only for "Por ponto de umidade"; starts empty. Helper "Só a umidade acima desta conta. Exemplo: com base 14%, um ticket de 18% paga 4 pontos."
4. **The example line** (`text-sm text-muted-foreground`, `aria-live="polite"`, at most once a second), shown as soon as the price (and the base) are valid: it values an illustrative ticket with the typed price, the way the API does (integer math, half up to the cent: `grams × price ÷ 60.000`, `÷ 1.000.000` per tonne, `× points ÷ 60.000` per point). It starts with "Exemplo:" and uses a **fixed illustrative weight of 30.000 kg** and, for the point price, 18% of moisture; it never reads a real ticket and never suggests a price:
   - per saca: "Exemplo: um ticket de 30.000 kg (500,00 sc) paga {valor}."
   - per tonne: "Exemplo: um ticket de 30.000 kg (30 t) paga {valor}."
   - per point: "Exemplo: um ticket de 30.000 kg com 18% de umidade, base {base}%, paga {pontos} pontos × 500,00 sc × {preço} = {valor}." (a base above 18 gives 0 points: "…não paga secagem, porque a umidade não passa da base.")

**Rules the editor keeps by itself:**
- At least one block is checked: otherwise "Escolha pelo menos um serviço." under the two blocks (`lines` empty).
- Unchecking a block clears it (the model, the price, the base); checking it again starts empty. A polite status says "Campos da limpeza ocultos" / "Campos da secagem mostrados".
- Choosing "Por ponto de umidade" for Secagem and then another model clears the base moisture.
- The **Secagem** block adds a line under its legend: "A umidade vem do ticket: o desconto marcado como «Umidade» nos códigos de desconto da balança." with the link "Ver códigos de desconto" (`/balanca/codigos/descontos`, with `discount_alias:read`) — this is how the existing "Umidade" mark (#38) is announced here. Without a mark on the scale's codes the tickets are refused in the preview (`ticket_without_moisture`); the link is the one place the clerk is told where to fix it.

**Messages** (per block):

| Field | Message | API field |
|---|---|---|
| Como cobrar | "Escolha como cobrar a limpeza." / "Escolha como cobrar a secagem." | `lines[i].pricing` |
| Preço | "Informe o preço." · "Informe um valor maior que zero." · "Informe um valor de até R$ 100.000.000.000,00." | `lines[i].price` (cents) |
| Umidade base | "Informe a umidade base, de 0 a 100." · "Use de 0 a 100." · "Use até 3 casas decimais." | `lines[i].base_moisture` (decimal string) |
| The set | "Escolha pelo menos um serviço." | `lines` |
| From the API | `invalid` on `lines[i].pricing`: "Cobrança por ponto de umidade só vale para secagem." (the form does not let it happen; the API message shows under "Como cobrar" if it ever does) | |

## Fields

"Grain" is a product of the `grain` category. The unit of a quantity is `sc` by default, with `kg` in the `Select` (7.2, finance).

| Label | Type and mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|
| Número do contrato | `Input`, text, max 30 characters, `autocomplete="off"`, `tabular-nums`, the number kept as typed and trimmed | on edit, yes (never back to blank); on new, the field may be left empty and the system gives the next number when saving | new: the suggestion of `GET /service-contracts/next-number` (see "The number on the form"); edit: the contract's number | "Não pode ficar em branco depois de definido." (edit) · "Use no máximo 30 caracteres." · "O número tem caracteres inválidos." · from the API (409 `service_contract_number_in_use`, no `field`) under the field: "Já existe um contrato de serviço com o número {número}." | `number` (new: sent only when typed) |
| Cliente | `PartnerCombobox` (every partner) | yes | the URL's `cliente`; an id the registry does not find clears the field | "Escolha o cliente." · on edit, locked while the contract has links (below) | `partner_id` |
| Produto | `ProductCombobox` limited to grain | yes | the URL's `produto` | "Escolha o produto." · `product_not_grain`: "Escolha um produto do tipo grão." | `product_id` |
| Safra | `HarvestSelect` of the product's crop, no "Sem safra"; disabled until a product is chosen ("Escolha o produto primeiro.") | yes | the URL's `safra`; else the only harvest of that crop in progress today, marked "Sugerida" | "Escolha a safra do contrato." · `harvest_crop_mismatch`: its message | `harvest_id` |
| Serviços | `ServiceLinesField` | at least one | none checked | above | `lines[]` |
| Peso usado na cobrança | `RadioGroup` of two bordered options: "Peso líquido, antes dos descontos" (`net_before_discounts`), "Peso final, depois dos descontos" (`final_after_discounts`) | yes | "Peso líquido, antes dos descontos" (S3; not a price) | "Escolha o peso usado na cobrança." | `billing_basis` |
| Período, de | `DateInput` | yes | today | "Informe o início do período." · "Data inválida. Use dd/mm/aaaa." | `delivery_from` |
| Período, até | `DateInput` | yes | the end of the harvest's period, once a harvest is chosen | "Informe o fim do período." · "A data final não pode ser antes da inicial." | `delivery_until` |
| Pagamento | `RadioGroup` of two bordered options: "A prazo" ("Cada medição é cobrada depois da emissão, em dias ou numa data.", `term`) and "No dia da medição" ("A cobrança vence no dia em que a medição é emitida.", `on_delivery`). There is no "Por fixação" (S16) | yes | none | "Escolha como será o pagamento." | `payment_modality` |
| Prazo | `RadioGroup`: "Dias depois de cada medição" or "Numa data fixa"; only for A prazo | yes (A prazo) | "Dias depois de cada medição" | "Escolha o prazo: dias ou uma data." | exactly one of `payment_term_days` and `payment_due_on` |
| Dias | `Input`, text, `inputMode="numeric"`, integer, suffix "dias" (the mask and messages of `contract-form.md`) | when "Dias depois" | empty | "Informe os dias. Use 0 para o mesmo dia." · "Use um número inteiro, de 0 em diante." | `payment_term_days` |
| Data de vencimento | `DateInput` | when "Numa data fixa" | empty | "Informe a data de vencimento." · "Data inválida. Use dd/mm/aaaa." | `payment_due_on` |
| Quantidade estimada (opcional) | `QuantityInput`, `sc` by default; helper "Só para acompanhar o andamento. Não limita a cobrança." | no | empty | "A quantidade deve ser maior que zero." · "Use até 2 casas decimais." | `estimated_quantity` (grams) |
| Isenta taxa de retirada | `Checkbox` with the line under it (below) | no | off (S7) | none | `waives_withdrawal_fee` |
| Isenta até | `DateInput`, only when the box is checked. It may be after "Período, até" (the waiver does not depend on the contract being open) | yes, when the box is checked | new: the "Período, até" date, kept in step with it until the person types here; edit: the contract's date, and it does not follow the period | "Informe até quando a taxa é isenta." · "Data inválida. Use dd/mm/aaaa." · "A data não pode ser antes do início do período." · "A isenção pode valer até 1 ano depois do fim do período." (provisional; the limit is "Período, até" + 1 year, #84 Q-9; the 422 `invalid` of the API shows under the field too) | `waives_withdrawal_fee_until` |
| Observações (opcional) | `Textarea`, 3 rows | no | empty | none | `notes` |

**The payment sentence** (an `Alert` info, `role="status"`, last element of step 3 and of the edit section; `contract-form.md`, "How the payment is told", with these words; it waits until the days or the date are valid):

| Modality | Sentence |
|---|---|
| A prazo, dias | "Cada medição é cobrada {N} dias depois dela." (0: "no mesmo dia"; 1: "1 dia depois dela") |
| A prazo, data | "Cada medição é cobrada em {data}." and the muted line "Se a data já tiver passado quando a medição for emitida, a conta vence no dia da emissão." |
| No dia da medição | "Cada medição é cobrada no dia dela." |

Short form for the lists and the contract's page: "A prazo · {N} dias", "A prazo · em {data}", "No dia da medição".

**The number on the form** (the model is `contract-form.md`, "The number on the form", and `partner-contract-form.md`; the sequence is the service contracts' own, per company and year, AC-7a).
- **New:** as the form opens, the field is editable and empty with the placeholder "Buscando o próximo número…" while `GET /service-contracts/next-number` answers (needs `service_contract:create`, which the form needs anyway; the answer is `{ data: { number } }`). When it answers, the number fills in and the line under the field says "Sugerido pelo sistema. Os contratos de serviço têm numeração própria, separada dos contratos de compra e venda. Você pode trocar pelo número do papel." Once the person types, the line becomes "Os contratos de serviço têm numeração própria, separada dos contratos de compra e venda." The year in the suggestion is the current year; the label of the numbering, "Contrato de prestação de serviço", is the field's hint text (`title` of the line) and the first words of the line on a phone are enough.
- **What is sent:** `number` only when the person typed one (a number different from the suggestion, or typed into an empty field). An untouched suggestion, or an emptied field, sends nothing: the API takes the next number when it saves (under a lock, so two contracts registered at once get consecutive numbers). The number saved may be a later one than the form showed: the toast says which ("Contrato de serviço 005/2026 cadastrado.") and the contract's page shows it.
- **If the suggestion fails:** the field stays empty and the line says "Não foi possível buscar o próximo número. Deixe em branco: o sistema escolhe ao salvar."
- **A typed number already in use** is the 409 `service_contract_number_in_use` under the field, focus on it; nothing is renumbered by itself. Any text up to 30 characters is accepted: `NNN/AAAA` is the suggestion, not a rule.
- **On edit** the field starts with the contract's number, is required, and says "Não pode ficar em branco depois de definido." A service contract always has a number, so there is no "sem número" case.

**Isenta taxa de retirada.** The line under the checkbox, in `text-muted-foreground`, tied by `aria-describedby`: "O cliente não paga a taxa de secagem e limpeza nas retiradas de {produto} com data entre {início do período} e {Isenta até}, mesmo depois de o contrato ser encerrado. Vale só para as retiradas registradas daqui em diante: as que já existem não mudam." (AC-19, AC-20; `{produto}` is the chosen product, "do produto" while none is chosen; the two dates are the typed ones, and while "Isenta até" is empty the text says "até a data que você informar".)
- The date field "Isenta até" sits under the box, only while it is checked. Checking the box fills it with the "Período, até" date (and keeps it in step until the person types in it); unchecking clears it, and the request then sends `waives_withdrawal_fee: false` with `waives_withdrawal_fee_until: null`.
- The date may be after the end of the period, **up to 1 year after it** (`delivery_until` + 1 year; the waiver ends on its own date, open contract or not). Under the field, the helper (it also works as the field's help text) "A isenção pode valer até 1 ano depois do fim do período. Ela não depende de o contrato estar aberto." (provisional). The field's `max` is that date, recomputed when "Período, até" changes; if the period's end moves and the typed date is now past the limit, the error shows at once under the field. The "Isenta até" follows-the-period default (new contract) is always within the limit.
- The review shows "Isenta até {data}" or "Não isenta".

## Editing

The API lets some things change only while nothing happened to the contract. The form knows it from the contract's own response and from one extra read of its links (`GET /service-contracts/{id}/tickets?per_page=1`, `meta.total`), and shows the locked parts as `LabeledValue`s with the reason in plain text.

| Part | Editable when | Locked text |
|---|---|---|
| Número | always (also when closed, in the dialog of `service-contract.md`); never empty | helper "Não pode ficar em branco depois de definido." |
| Cliente, Produto | the contract has no linked ticket (`service_contract_in_use` otherwise) | "Há tickets vinculados. Desvincule os tickets para trocar." |
| Serviços e preços, Peso usado, Safra, Período (início), Pagamento | no confirmed statement (`figures.billed_grams` is 0; `service_contract_billed` otherwise) | "Já há medição confirmada. Estorne as medições para mudar." |
| Período (fim), Quantidade estimada, Isenta taxa de retirada (and "Isenta até"), Observações | always, while the contract is open | none |
| Isenta taxa de retirada and "Isenta até" | also on a closed contract, in the dialog of `service-contract.md` ("Mudar a isenção"), never on this page | none |

- **Locked prices** are shown as text ("Limpeza · R$ 1,50 por saca"), not as disabled inputs.
- **A closed contract:** the edit page is read-only, the values as `LabeledValue`s, with an `Alert` `info` "Este contrato foi encerrado em {data}. Ele não pode mais ser alterado." A closed contract keeps three things open to change, all in dialogs of the contract's page and not on this page: its number, the waiver ("Isenta taxa de retirada" and "Isenta até"), and its signed copies. Any other field changed is refused by the API (422 `service_contract_closed` with that field), and this page never offers it. With `service_contract:update`, the alert carries "Reabrir contrato" (`service-contract.md`).
- **What is sent:** only the changed fields, with the contract's `version`. When `lines` changed, the whole set goes (it replaces the old one). A phone's "Cancelar" asks first when something was typed (6.3).
- **A stale form (409 `conflict`).** Any link, unlink, confirm, reverse, update, or close of this contract changes its `version`, so a person who opened the form before someone linked tickets gets a 409 when saving. The `Alert` (destructive, at the top) says "Este contrato de serviço foi alterado por outra pessoa. Atualize para ver o que mudou e tente de novo." with "Atualizar" (reads the contract again; **what was typed is lost**, and the alert says so: "Ao atualizar, o que você digitou se perde."). The lock texts above are recomputed from the new data. See `service-contract-messages.md`.

## Actions

| Action | What it does | Call |
|---|---|---|
| Cadastrar contrato de serviço (pending "Cadastrando…") | 201: toast "Contrato de serviço {número} cadastrado." and goes to the contract's page | `POST /service-contracts` (`finance_service_contract_register`): the body has exactly the fields of the table (`number` only when typed; `waives_withdrawal_fee_until` only with the waiver on), `payment_term_days` or `payment_due_on` as the modality says, `lines[]` with `base_moisture` only for the per-point line; **never a trading field and never a read-only one** (AC-4) |
| Salvar alterações (pending "Salvando…") | 200: toast "Alterações salvas." and goes to the contract's page | `PATCH /service-contracts/{id}` (`finance_service_contract_update`) with `{ version, …changed fields }` |
| Continuar, Voltar, Conferir, Editar (new) | as 6.20 | none |
| Cancelar | back to the list (new) or to the contract (edit); the leave guard of 6.3 asks first | none |

The first service contract a company ever registers also makes two ordinary categories, "Receita de limpeza" and "Receita de secagem" (AC-13); the form says nothing about it, and the statement's category field offers them (`service-statement-form.md`).

**Submitting:** the button is disabled from the first click until the answer. A 422 on a field goes under that field and takes the focus (to its step, when new). A 422 not on a field or a 403 shows an `Alert` destructive at the top; a 403 refreshes the permissions. A network failure shows "Sem conexão com o servidor. Confira a internet e tente de novo." and keeps what was typed.

## States

| State | What the user sees |
|---|---|
| Loading (edit, or the lists the pickers need) | the header, then the skeleton of the fields |
| Not found (edit) | 6.7, "Voltar para contratos de serviço" |
| A farm (by address) | `NotAvailableState`, no API call |
| No permission | `ForbiddenState` |
| A picker without permission | "Você não tem permissão para ver os parceiros." (or "os produtos", "as safras") in place of the field; the button is disabled with that reason |
| 422 `invalid` on a field | the API's message under that field |
| 409 `service_contract_number_in_use` | under "Número do contrato", focus on it (on steps, back to step 1) |
| The number's suggestion is loading or failed | the placeholder "Buscando o próximo número…"; or the line "Não foi possível buscar o próximo número. Deixe em branco: o sistema escolhe ao salvar." The form is never blocked by it |
| 422 `service_contract_billed`, `service_contract_in_use` | `Alert` destructive at the top with the API's message, "Atualizar" and "Ao atualizar, o que você digitou se perde." (the contract got a link or a statement meanwhile) |
| 409 `conflict` | the `Alert` of "A stale form" |
| 422 `harvest_crop_mismatch`, `product_not_grain` | under "Safra" and "Produto": the API's message; the pickers are refreshed |
| 404 on a register or update that names other records | `Alert` at the top with the API's message and the pickers refreshed (section 9) |
| Read-only (only `service_contract:read`, or closed) | the fields as `LabeledValue`s, the `Alert` of 6.3 ("Você pode ver estes dados, mas não pode alterá-los.") or the closed one, and "Voltar" |

## Responsive

360 px: one column, every field full width at 44 px; the model options stacked as 44 px rows; the base moisture under the price; the two period dates stacked; the days field and its suffix on one line; the step bar is the sticky `Voltar` and `Continuar`. The example line and the payment sentence sit above the bar, not behind it (`scroll-margin`). From 768 px: two columns where fields pair (price and base moisture; the two dates); the lines blocks stay one under the other. No sideways scroll at 320 px.

## Accessibility

- Each service block is a `fieldset` whose legend is its checkbox ("Limpeza"); "Como cobrar" is a `fieldset` with real radios and the explanation of each option tied by `aria-describedby`. A block that appears or goes away is announced politely.
- The price's accessible name includes its addon ("Preço da limpeza, por saca"); the base moisture's includes the unit ("Umidade base da secagem, em porcentagem").
- The example line is plain text in a polite region, updated at most once per second, never announced at every key.
- The payment sentence is `role="status"`. "Isenta taxa de retirada" has its consequence tied by `aria-describedby`; the "Isenta até" field appears and goes away politely ("Campo da data da isenção mostrado").
- Locked parts are text, not disabled inputs; each states why. Focus: the first field on new, the title on edit; after an error, the first invalid field.

## Acceptance criteria covered

AC-1 (the client, product, harvest, period, estimate, modality, basis, waiver, notes, lines), AC-2 (the lines: types, the three prices, one per type, no moisture table), AC-3 (nothing prefilled: prices, base moisture, even the pricing model start empty), AC-4 (no trading field exists on the form), AC-5 (what is editable while there is no statement, the client and product locked by links, the stale version), AC-7 and AC-7a (the number: suggestion, typed, uniqueness), AC-19 and AC-20 (the waiver's consequence and its end date "Isenta até"), AC-5a (the closed contract's page points to "Reabrir contrato"), AC-27 (the form's list of parts).

## Open points

- The request and response shapes of `next-number` and of `waives_withdrawal_fee_until` come from `backend/crates/finance/docs/service-contracts.md`; the OpenAPI file of ADR 0034 did not have them yet when this was written (`service-contract-messages.md`, section 4).
