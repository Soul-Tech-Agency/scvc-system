# Cadastrar ou editar funcionário

**Routes:** `/funcionarios/novo` (register, in steps) and `/funcionarios/{id}/editar` (edit, one page with sections) · **Layout:** App · **Users:** the owner and the manager (gestor) · **Permission to open:** owner or `employee:create` (new), owner or `employee:update` (edit). Registering also needs `partner:read` (to find an existing cadastro by CPF), `partner:create` (a new person) or `partner:update` (a person who exists and gets the type), because the form does the partner's part too · **Company kinds:** farm and grain merchant · Desktop first

Rules: `backend/crates/staff/docs/employees.md` (Employee, Rehire, Usecases, Routes, Errors), `backend/crates/party/docs/partners.md` (Partner, PartnerType, Usecases, Errors). Feature: `docs/product/features/employees.md` (AC-2, AC-3, AC-4, AC-11). Patterns: `design-system.md` 6.3, 6.20 (step forms), 7.5, 7.6, 7.7, 9.

## Purpose

Register a person as an employee **in one go**: the form creates the person in the cadastro of parceiros with the type Funcionário, or, when a parceiro with that CPF already exists (a producer who now also works there), adds the type to him; then it registers his employment (function and admission). The manager never opens "Parceiros" for this.

The form has **7 questions** (CPF, nome, celular, tipo, função, admissão or início, observações), so it is a step form (6.20, and the user's rule: registration forms with 6 or more questions use steps). Two short steps, because the team found the previous tool confusing: each screen asks one thing.

The **tipo** is *Registrado* (CLT) or *Diarista* (paid per day worked). It is required and proposed as Registrado, and it **never changes** after the record is saved. A diarista is the same record with the same questions: nothing extra is asked of him, and nothing a registered employee has is missing (`employees.md`, Diaristas); only the words change: his date is "Início" and his last day "Fim".

Giving the access to the system is not part of it: the person must sign up first, and that rarely happens at the same time. The page of the new employee leads to "Dar acesso" (`employee.md`).

## Steps

| # | Step | Questions (labels) | Shows when | API fields it holds |
|---|---|---|---|---|
| 1 | A pessoa | CPF · Nome · Celular | always | `document`, `name`, `phone` (the partner's) |
| 2 | O trabalho | Tipo · Função · Admissão (Início) · Ponto do dia · Setor (opcional) · Observações (opcional) | always | `kind`, `job_title`, `admitted_on`, `expected_to_punch`, `notes` |

- **No `Conferir`.** The form has two data steps (6.20: a review needs three), and its consequence is said in one line in step 2, above the buttons.
- **`formId`** `funcionario`; **`draftVersion`** 1. **`sensitive`:** `document` (label "CPF"); the draft keeps the name and the celular.
- **`another`:** none (the team is small).
- **Opening:** step 1 (the CPF is empty). A link carries no preset.
- **`apiErrors`:** `invalid` with `field` `document`, `name`, `phone` → that field (step 1); `kind`, `job_title`, `admitted_on`, `notes` → that field (step 2). `partner_document_in_use` → `document` (step 1). `partner_not_employee`, `employee_exists`, `forbidden`, `not_found`, and `conflict` → `"alert"` (a destructive `Alert` at the top of step 2, where the save happens). `network` → `"toast"`.
- **Edit (`/funcionarios/{id}/editar`):** `mode="page"` with the same two definitions as sections ("A pessoa", read-only; "O trabalho", where the tipo is a read-only `LabeledValue` with the line "O tipo não muda depois de salvo."), buttons "Cancelar" and "Salvar". No draft. The body never carries `kind` (the API answers 400 for an unknown field).

## Layout

Desktop, step 1 (a CPF that matches nobody):

```
+------------------------------------------------------------------+
| Funcionários / Cadastrar funcionário                             |
|                                                                  |
| Cadastrar funcionário                                            |
|                                                                  |
|  (1) A pessoa --------- ( 2 ) O trabalho                         |
|                                                                  |
| Etapa 1 de 2                                      [ X Cancelar ] |
| A pessoa                                                         |
|                                                                  |
| CPF                                                              |
| [ 123.456.789-09 ]                                               |
| Nome                                  Celular (opcional)         |
| [ José da Silva           ]           [ (14) 99999-9999 ]        |
| O número do WhatsApp dele.                                       |
|                                                                  |
|                                                  [ Continuar ]   |
+------------------------------------------------------------------+
```

Step 1 when the CPF already belongs to a parceiro:

```
| CPF                                                              |
| [ 123.456.789-09 ]                                               |
| (i) Já existe um cadastro com este documento: João da Silva      |
|     (Produtor).                                                  |
|     Ele será marcado também como Funcionário. Para mudar o nome  |
|     ou o celular, edite o parceiro.   Ver o cadastro             |
|   Nome      João da Silva                                        |
|   Celular   (14) 99999-1111                                      |
```

Step 2:

```
| Etapa 2 de 2                                      [ X Cancelar ] |
| O trabalho                                                       |
|                                                                  |
| Tipo                                                             |
| +------------------------+  +------------------------+           |
| | (•) Registrado         |  | ( ) Diarista           |           |
| | CLT.                   |  | Paga por dia trabalhado.|          |
| +------------------------+  +------------------------+           |
| O tipo não muda depois de salvo.                                 |
| Função                                 Admissão                  |
| [ Operador de secador       ]          [ 16/10/2026 ] [cal]      |
| Observações (opcional)                                           |
| [                                                    ]           |
| 0/200                                                            |
|                                                                  |
| (i) Ao cadastrar, José da Silva aparece em Funcionários como    |
|     Ativo e entra no cadastro de parceiros como Funcionário.     |
|                                                                  |
|                              [ Voltar ] [ Cadastrar funcionário ]|
+------------------------------------------------------------------+
```

With "Diarista" chosen, "Admissão" becomes "Início" (helper "O primeiro dia em que ele trabalhou.") and the line under the cards adds "Ele continua ativo nos dias em que não vem. Desligue só quando ele não voltar." The rest of the step is the same.

Phone (360 px): as 6.20 says: the bar is sticky, "Etapa 2 de 2" and the `Progress` bar, fields full width at 44 px.

```mermaid
flowchart TD
    A["Etapa 1: digita o CPF"] --> B{"Achou um parceiro com este CPF?"}
    B -->|"não"| C["Digita nome e celular"]
    B -->|"sim, sem o tipo Funcionário"| D["Aviso: será marcado também como Funcionário; nome e celular vêm do cadastro"]
    B -->|"sim, já Funcionário"| E["Aviso: este cadastro já é Funcionário; falta registrar o trabalho"]
    C --> F["Etapa 2: função, admissão, observações"]
    D --> F
    E --> F
    F -->|"Cadastrar funcionário"| G{"O parceiro"}
    G -->|"novo"| H["POST /partners com o tipo employee"]
    G -->|"existe sem o tipo"| I["PATCH /partners/{id} com o tipo employee a mais"]
    G -->|"já Funcionário"| J["segue"]
    H --> K["POST /employees"]
    I --> K
    J --> K
    K -->|"201"| L["toast; vai para /funcionarios/{id}"]
    K -->|"erro"| M["fica na etapa 2; o parceiro já salvo não se repete na próxima tentativa"]
```

## Components

`PageHeader` with `Breadcrumb`, `StepForm` (`StepProgress`, `StepActions`), `FieldGroup`, `Field`, `DocumentInput`, `Input`, `PhoneInput`, `FieldSet` with `RadioGroup` (two option cards, as the role cards of `member-form.md`), `DateInput`, `Textarea`, `LabeledValue`, `Alert`, `Spinner`, `Skeleton`; the edit page: `FormActions`.

## Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| CPF | `DocumentInput` (7.6); the label says CPF because it is a person; the field still takes a CNPJ as the API does | CPF `000.000.000-00` | yes | empty; focus per 6.20 | "Informe o CPF." · "CPF inválido. Confira os números." · "CNPJ inválido. Confira os caracteres." · "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14." | `document` of `POST /partners` (no punctuation, uppercase) |
| Nome | text, `autocomplete="off"`; read-only text when the CPF found a cadastro | none | yes | empty | "Informe o nome." · "O nome deve ter no máximo 200 caracteres." | `name` of `POST /partners` |
| Celular (opcional) | `PhoneInput` (7.7); helper "O número do WhatsApp dele. Sem ele, não dá para dar acesso por mensagem."; read-only text when the CPF found a cadastro (an empty phone shows "—") | `(00) 00000-0000` | no (user decision 2026-11-04: the phone is optional for every partner kind; `screens/party/partner-optional-phone.md`) | empty | only when something incomplete was typed: "Confira o telefone. Exemplo: (14) 99999-9999." | `phone` of `POST /partners` (`+55…`; omitted when empty) |
| Tipo | `RadioGroup` of two cards: "Registrado" (description "CLT.") and "Diarista" (description "Paga por dia trabalhado."); under it "Para trocar o tipo depois de salvar, use Mudar tipo na página do funcionário." | none | yes | Registrado | none (one is always selected) | `kind` (`registered`, `day_laborer`) |
| Função | text, max 200 | none | yes | empty; placeholder "Operador de secador" (a diarista: "Colheita") | "Informe a função." · "A função deve ter no máximo 200 caracteres." | `job_title` |
| Admissão (a diarista: **Início**) | `DateInput` (7.5) | `dd/mm/aaaa` | yes | today | "Informe a data de admissão." (a diarista: "Informe a data de início.") · "Data inválida. Use dd/mm/aaaa." · from the API on a rehire: "A admissão deve ser depois do último desligamento desta pessoa." | `admitted_on` (`yyyy-MM-dd`) |
| Ponto do dia | `RadioGroup` of three cards, one under the other: "Conforme o tipo" (description by the kind chosen: "Registrado aparece mesmo sem marcação.", "PJ aparece só quando bate o ponto.", "Diarista aparece só quando bate o ponto."), "Aparece mesmo sem marcação" (description "Para quem precisa bater o ponto. No dia em que não bater, aparece como “Sem marcação”."), and "Aparece só quando bate o ponto" (description "Para quem não precisa bater o ponto todo dia. No dia em que não bater, não aparece."); helper "Na tela Ponto, quem bate o ponto sempre aparece. Esta escolha não muda horas nem salário." | none | no | Conforme o tipo | none (one is always selected) | `expected_to_punch` (`null`, `true`, `false`); the register sends it only when it isn't `null`, the edit only when it changed, `null` included |
| Setor (opcional; not a diarista) | `Select` with "Sem setor" and the company's cost centers (`GET /payroll/cost-centers`, `employee:read`; not drawn without it); helper "Para onde vai o custo dele, a partir do próximo mês sem folha registrada. Para mudar um mês que já tem folha, use Rateio, na Folha. Sem setor, o custo vai para o Administrativo e fica para revisar." | none | no | Sem setor | "Não foi possível carregar os setores." with "Tentar de novo" | `cost_center_id` (sent only when changed; `null` clears) |
| Observações (opcional) | `Textarea`, 3 rows, no counter | none | no | empty | "Use no máximo 10.000 caracteres." | `notes` (`null` when empty) |

**The search by CPF (step 1).** When the CPF is complete and valid (on the 11th or 14th character, and on blur), the screen asks `GET /partners?search={cpf}&per_page=5` (needs `partner:read`) and takes the item whose `document` is exactly the CPF. A polite status says "Procurando cadastro com este documento…" and then the result. While it runs, `Continuar` waits. If the member has no `partner:read`, the search is skipped without a word and the API's `partner_document_in_use` is the net below.

| Found | What the step shows | What the save does |
|---|---|---|
| nobody | "Nome" and "Celular" as inputs | `POST /partners` with `types: ["employee"]`, then `POST /employees` |
| a parceiro without the type Funcionário | the `Alert` (`info`, `role="status"`): "Já existe um cadastro com este documento: {nome} ({tipos}). Ele será marcado também como Funcionário. Para mudar o nome ou o celular, edite o parceiro." with the link "Ver o cadastro"; the name and the celular as read-only `LabeledValue`s | `PATCH /partners/{id}` with `types` plus `employee`, then `POST /employees` |
| a parceiro that already has the type | `Alert` (`info`): "Este cadastro já é Funcionário: {nome}. Falta só registrar o trabalho." | `POST /employees` only |
| a removed parceiro | not found (the API does not list it): the CPF is treated as free | `POST /partners`; if the document is still held, 409 `partner_document_in_use` under the CPF |

**If the employment fails after the partner was saved.** The partner stays saved. The screen keeps his id and does not repeat step one: the `Alert` at the top of step 2 says "O cadastro de {nome} foi salvo, mas o funcionário não. {mensagem da API}" and the next press of the button only sends `POST /employees`. When the server didn't answer that `POST`, the text is "O cadastro de {nome} foi salvo, mas não sabemos se o funcionário também foi. {mensagem da API}".

## Actions

| Action | What it does | Call |
|---|---|---|
| Continuar (step 1) | checks the step, and the search above has finished | `GET /partners?search=` (`party_partner_list`) |
| Cadastrar funcionário (step 2; Enter) | the sequence of the diagram. On 201: toast "Funcionário cadastrado.", goes to `/funcionarios/{id}` (without `employee:read`, to `/`) | `POST /partners` (`party_partner_register`) or `PATCH /partners/{id}` (`party_partner_update`), then `POST /employees` `{ partner_id, kind, job_title, admitted_on, notes? }` (`staff_employee_register`) → 201 with the employee |
| Cancelar | back to `/funcionarios`; a dirty form asks "Descartar as alterações?" (6.20); a new one without `employee:read` goes to `/`, and the list in the breadcrumb is not a link | none |
| Salvar (edit) | sends only what changed, with the `version`; toast "Alterações salvas."; back to `/funcionarios/{id}` | `PATCH /employees/{id}` `{ job_title?, admitted_on?, notes?, version }` (`staff_employee_update`) → 200 |

## States and texts

| State | What the user sees |
|---|---|
| Submitting | the button "Cadastrando…" (or "Salvando…") with `Spinner`; the step disabled |
| 409 `partner_document_in_use` (no `field`) | under the CPF, with the focus on it: "Já existe um parceiro com este CPF nesta companhia." and the line "Confira o CPF; se estiver certo, peça a quem tem acesso a Parceiros para marcá-lo como Funcionário." |
| 409 `employee_exists` | `Alert` destructive in the step of the button: the API's message alone, "Esta pessoa já é funcionário ativo desta companhia.", and the link "Ver os funcionários" (`/funcionarios?parceiro={partner_id}&situacao=todos`); without `employee:read`, "Peça a quem vê Funcionários para conferir." instead of the link |
| 409 `employee_exists` for the person whose `POST /employees` got no answer in this same form | the same, with "{nome} já está em Funcionários. Não sabemos se foi pelo envio anterior: confira se o cargo, a admissão e o salário são os que você informou." |
| 422 `partner_not_employee` | `Alert` destructive in step 2 with the API's message, "Marque esta pessoa como Funcionário no cadastro de parceiros." (it should not happen: the form sets the type) |
| 422 `invalid` | the API's message under the field in `field`, back to its step (6.20) |
| 403 | `Alert` destructive in step 2: the API's message; when the cause is the partner part, the line "O cadastro de parceiros pede outra permissão. Fale com um dono da companhia." |
| 404 `not_found` (the partner was removed meanwhile) | `Alert` destructive with the API's message; the search runs again |
| 422 `month_closed` (edit: a date that would change what a closed month shows) | `Alert` destructive at the top with the API's message |
| 409 `conflict` (edit: the employee was changed at the same time) | `Alert` destructive with the API's message and "Atualizar", which reads the employee again |
| Network failure (edit, and the `POST /employees` and `PATCH /partners` of a register) | toast "Sem conexão com o servidor. Confira a internet e tente de novo."; what was typed stays |
| Lost answer on the `POST /partners` (no response, a timeout, a 5xx) | `Alert` destructive at the top of the last step, focused: "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado."; what was typed stays (see "Sending again") |
| Already saved (200) on the `POST /partners` | the person is the one just sent, since the CPF is unique: the register goes on to `POST /employees` |
| 422 `idempotency_key_reused`, `idempotency_record_removed` | `Alert` destructive at the top of the last step, focused, with the API's message; under it, the link "Ver parceiros", in another tab (only with `partner:read`), and the button "Registrar outro"; what was typed stays |
| No permission | `ForbiddenState` |
| Not found (edit) | the not-found state (6.7), "Voltar para funcionários" |
| Loading (edit) | skeleton of the two sections |

## Sending again

The same rules as in `../finance/title-form.md`, "Sending again". What is particular here:

- The employee form registers in its own company: the search by CPF, the person, the employee, the preview of the due dates, the salary categories and the last one used all go to the company on the screen. When another tab changed the company, a success goes to the list of employees.
- The pending key is of the path `/partners`, of this form (`employee`), apart from the one of the partner's form. It is renewed when the search by CPF finds the person, and when the employee is registered.
- After a lost answer or an earlier record the partners, and the search by CPF, are read again.

## Responsive

6.20 on a phone: one question per row at 44 px, the `Progress` bar, `Voltar` and `Continuar` side by side in the sticky bar. The found-cadastro `Alert` is full width. The edit page is one column; "Salvar" and "Cancelar" are in the sticky `FormActions`.

## Accessibility

- 6.20: the step is a `section` named by its `h2`; each change of step is announced; focus goes to the first control (mouse and keyboard) or the step's `h2` (touch).
- The result of the search by CPF is a polite status: "Cadastro encontrado: João da Silva." or "Nenhum cadastro com este CPF."
- A read-only name and celular are `dl` pairs, not disabled inputs.
- The counter of the observations updates politely, at most once per second.
- After a lost answer or an earlier record, focus goes to the `Alert`, and "Ver parceiros" says that it opens in another tab.

## Acceptance criteria covered

| AC | Where |
|---|---|
| employees AC-2 (the form creates the partner with the type, or adds the type to the existing one, and registers the employee, as Ativo) | the two paths of the diagram |
| AC-2a (a diarista with function "Colheita" and start 05/05/2026 appears as `Diarista`, `Ativo`; changing the kind answers 400; once registered, he is terminated and registered again) | the "Tipo" cards, the "Início" label, the line about the kind, the edit page without `kind` |
| AC-3 (a partner without the type: `partner_not_employee`; another company's or removed: 404) | the states table |
| AC-4 (`employee_exists`; a missing function or admission is `invalid` on that field) | the states table; the validation of step 2 |
| AC-11 (a rehire: a new record; `admitted_on` on or before the last termination is 422) | the admission's API message; the old record stays in the list |

## Open points

- **Permissions.** The form needs `partner:read`, `partner:create`, and `partner:update` besides `employee:create`. Owners and managers have them; a clerk with only `employee:create` gets a 403 whose message the page shows with the line above (decided: keep the message "O cadastro de parceiros pede outra permissão. Fale com um dono da companhia."). Whether `employee:create` should be enough (the module doing the partner's part itself) is a backend decision, not designed here.
- The partner's `PATCH` takes `types` as a whole list; the screen sends the existing list plus `employee`, never a shorter one.
- The `notes` cleared on edit go as `null`; confirm with `openapi.json` when the module exists.
- The PIX or payment accounts of the employee are registered in his parceiro (`screens/party/payment-accounts.md`); the form does not ask for them.
