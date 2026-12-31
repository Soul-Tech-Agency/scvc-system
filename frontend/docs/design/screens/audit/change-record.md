# Uma alteração

**Route:** `/auditoria/alteracoes/{id}` · **Layout:** App · **Users:** the owner and the manager looking into one change · **Permission to open:** owner or `change_record:read`

Rules: `backend/crates/audit/CLAUDE.md` (ChangeRecord, Anonymization, Usecases: get). Patterns: `design-system.md` 3.5 (Detail), 6.7, 7.4, 8, 9. The list that leads here is `change-records.md`, which also holds the registries of record kinds and action names.

## Purpose

Show one change completely: when, who, which action, which record, and what the record looked like before and after. It is a page to read, not to act on.

## Layout

```
+------------------------------------------------------------------------------+
| Registro de alterações / Alteração de parceiro                               |
|                                                                              |
| Alteração de parceiro                                                        |
|                                                                              |
| Quem e quando                                                                |
|   Quando        14/10/2026 14:30:07                                          |
|   Quem fez      Ana Souza                                                    |
|   Ação          Alteração de parceiro                                        |
|   Registro      Parceiro · João da Silva                                     |
|                                                                              |
| O que mudou                                       [x] Mostrar o que não mudou |
| +--------------------------------------------------------------------------+ |
| | Campo               Antes                    Depois                      | |
| |--------------------------------------------------------------------------| |
| | Telefone            (14) 99999-1111          (14) 99999-2222             | |
| | Tipos               Produtor                 Produtor, Cliente           | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Relacionado                                                                  |
|   Ver as outras alterações desta mesma requisição                            |
|   Ver o histórico deste registro                                             |
|                                                                              |
| > Dados completos (para o suporte)                                           |
+------------------------------------------------------------------------------+
```

`max-w-3xl`, the "Detail" template. The page has no primary button.

Phone (360 px): the `LabeledValue` pairs stack (label above value); the diff table becomes one block per changed field: the field name as an `h3`, then "Antes" and "Depois" as two labelled lines.

## Components

`PageHeader` with `Breadcrumb`, `LabeledValue` (`dl`), `Table`, `Checkbox`, `Collapsible`, `Badge`, `DateTime` (with seconds), `Button` (`link`), `Alert`, `Skeleton`, `RequirePermission`.

## Content

### Quem e quando

| Label | Content | API field |
|---|---|---|
| Quando | `DateTime` with seconds | `occurred_at` |
| Quem fez | as in the list: `actor_name`, "Você", "Sistema", "Chave de integração", "Conta removida" | `actor_kind`, `actor_id`, `actor_name` |
| Assistente | only when `assistant_connection_id` is not null: "via assistente · {assistente} de {membro}" when the connection is among the viewer's active ones (`GET /assistant-connections`, as the list filter), otherwise "via assistente · conexão encerrada ou de outro membro"; no id is shown. Link "Ver tudo desta conexão" to `/auditoria/alteracoes?assistente={id}` only (this list; the requests list has its own link in `request-record.md`) | `assistant_connection_id` |
| Ação | the action in words (registry of `change-records.md`) | `action` |
| Registro | the kind of record and its name when the data has one | `entity`, `before`, `after` |
| Dados pessoais | shown only when `anonymized_at` is set: "Anonimizados em {data}" with `EyeOff`; the text under it: "A pessoa a quem esses dados pertencem foi apagada do sistema." | `anonymized_at` |

### O que mudou

The saved state is a JSON object. The screen lays it out as a table of fields.

- **Fields:** nested objects are flattened ("Endereço · Rua"); a list of plain values is one cell separated by commas ("Produtor, Cliente"); a list of objects becomes one row per item and field ("Linhas · 1 · Quantidade"). A field label comes from a registry in `features/audit/lib/audit-fields.ts` (`name` → "Nome", `phone` → "Telefone", `email` → "E-mail", `document` → "Documento", `types` → "Tipos", `state_registration` → "Inscrição estadual", `address` → "Endereço", `role` → "Perfil", `permissions` → "Permissões", `kind` → "Tipo"); a key not in the registry is shown as it came, in `text-muted-foreground`. Each module's spec may add its fields; the ticket's are in the table "Field names in words" of `screens/weighing/ticket.md` (`scale_code` → "Código do ticket", `gross_weight_kg` → "Peso bruto", `third_party` → "Pesagem avulsa", and so on), and the same words serve the keys of a `weighing.ticket.update` record, here with "(kg)" in the name of a weight saved in kilograms ("Peso bruto (kg)"). Every field that a module saves has its words in the same registry, those of the forms where a form has the field. Three keys have one word as a field and another before a field of theirs: `title` ("Título", "Conta · Valor"), `link` ("Link", "Vínculo · Contrato"), and `rate` ("Percentual", "Comissão · Valor").
- **Sub-fields of the address** have their own labels, the same words as the partner form, shown after the parent ("Endereço · Rua"): `street` "Rua", `number` "Número", `complement` "Complemento", `district` "Bairro", `city` "Município", `city_code` "Código IBGE do município", `state` "UF", `zip` "CEP". Whoever changed the "Município" in the form finds "Município" in the history, not another word for the same thing. A sub-field the table does not know is shown as it came, muted, like any other key.
- **Values:** shown by the field's kind when the registry knows it (`phone` through `Phone`, `document` through `Document`, a `zip` of 8 digits through the CEP mask "17500-000", a date or time through `DateTime`, a value in cents through `Money` and a weight in grams in quilos ("60 kg"), when the field's name is in `FIELD_KINDS`; a weight saved in kilograms, whose name ends in `_kg`, as the screens write it ("37.500 kg"); a percentage saved in hundredths as "1,50%", also when it is the `value` beside a `kind` "percentage", and one saved as text ("11.00") as "11,00%", with up to four decimals when there are more ("33,3333%"); any other number the server saves as text with a point, such as the measured value of a discount or a moisture, with a comma ("18,5"); an area and a file's size with the thousands separated ("120.000"); the hours of a payroll month and a line's reference with their decimals ("220,00", "7,5"); `minutes` as hours, "13h25", and the seven of an expected week as "seg 8h00, ter 8h00, …"; a month, saved as `2026-10` or as its first day, as "10/2026"); `true` and `false` as "Sim" and "Não"; `null` and an empty list as "—" with the hidden text "não informado"; everything else as the API sent it. A quantity saved as a whole number is not converted (the record does not say its unit), so it is shown as the plain number, and so is a stock balance; the balance of a partner's credit is in reais. A new number of the server needs its kind in `FIELD_KINDS`, or its place among the ones shown as they come: `server-names.test.ts` fails without one of the two.
- **Codes in words.** A value the registry knows as a code is shown in the business's word, in a single value and in a list alike (a list is joined by commas): the partner's `types` ("customer, producer" reads "Cliente, Produtor"), `role` ("owner" reads "Dono", "restricted" reads "Restringido"), the company's `kind` ("farm" reads "Fazenda", "grain_merchant" reads "Cerealista"), and the codes every module saves in `kind`, `status`, `origin`, `reason`, and the other fields of `VALUE_LABELS`. They are the words of the badges in the lists. The word is chosen by the field's name, or by its group and name when the same name means two things (`issue.status` is the state of a note's issue). A permission, an action, and the name of a field kept inside a record read as in the matrix, in the list, and in "Fields". A code the table does not know is shown as it came.
- **What counts as a date.** A text is shown as a date or time only when it is a real one: `2026-10-14T14:30:07-03:00` is a time (with seconds, in Brasília time), `2026-10-14` a date ("14/10/2026"). A text that only looks like one, such as `2026-02-30`, `2026-13-01T10:00:00Z`, or `2026-10-14T25:00:00Z`, is shown as the text that came, so the screen never invents a date for a wrong value.
- **Anonymized value** (the text `[anonymized]`): "Dado anonimizado" in italics with `EyeOff`, and `title` "Dado pessoal anonimizado porque a pessoa foi apagada do sistema."
- **Restricted value** (the text `[restricted]`, a protected value the viewer has no permission to read, such as a payment account's key): "Dado restrito" in italics with `Lock`, and `title` "Você não tem permissão para ver este dado." In a movement, the `product_id`, `owner_id`, and `harvest_id` of a line (`lines`), and those and the `quantity` of a balance left below zero (`negative_balances`), are hidden from everyone, the owner too, when they are the other company's: there the `title` is "Este dado é da outra companhia." A field that is `[restricted]` on either side is always listed with the changed fields, since the screen cannot tell whether it changed.
- **Which rows:** only the fields whose values differ between `before` and `after`. The checkbox "Mostrar o que não mudou" (off by default) shows all of them, the unchanged ones in `text-muted-foreground`.
- **A register** (no `before`): one column "Valor" with the saved state; the section is titled "Dados cadastrados". **A purge** (no `after`): one column "Valor" with the last state; the section is titled "Dados apagados". **Both empty** (for example after the company's data was cleared): the text "Os dados desta alteração não são mais guardados." Records of an anonymization keep only counts in `after`; they show as ordinary fields.
- A change with an identical `before` and `after` shows "Nenhum campo mudou." and the checkbox.

### Relacionado

| Link | Where | Shown when |
|---|---|---|
| Ver as outras alterações desta mesma requisição | `/auditoria/alteracoes?requisicao={request_id}&periodo=personalizado&de={7 days before}&ate={7 days after}`, counted from the record's day in Brasília time | the record has a `request_id` (a job has none); the current record is among the results |
| Ver o histórico deste registro | `/auditoria/alteracoes?entidade={entity}&registro={entity_id}` | always |

### Dados completos (para o suporte)

A `Collapsible`, closed; its trigger is the `h2` "Dados completos (para o suporte)". Inside: the four identifiers, each a `LabeledValue` with the value in `font-mono` and a "Copiar" button at the end, and the saved `before` and `after` as formatted JSON in `font-mono`, `text-sm`, in a scrollable block. The only place the screen shows ids and raw JSON; it is there so support can find the record in the database.

| Label | Value | API field |
|---|---|---|
| Alteração | the id of this record | `id` |
| Requisição | the id of the request that made it; "—" for a job, which has none | `request_id` |
| Quem fez | the actor's id; "—" for the system | `actor_id` |
| Registro | the id of the record that changed | `entity_id` |

- **The button.** Its visible text is "Copiar", and its accessible name adds what it copies: "Copiar Alteração", "Copiar Requisição", "Copiar Quem fez", "Copiar Registro". After a successful copy the button says "Copiado" and is named "Copiado Requisição" (and so on) for 3 seconds, then goes back. A label with no value ("—") has no button.
- **Antes and Depois** are `h3`s over the JSON; each block is a focusable region (it scrolls) named by its heading, and reads "—" when that side is empty (`null`).

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the record | `GET /change-records/{id}` (`audit_change_record_get`) → `{ data }` with the same fields as the list item; 404 `not_found` when the record is not the company's |
| Mostrar o que não mudou | local toggle | none |
| The two links | navigate | none |
| Copiar (in the complete data) | copies the value of its row to the clipboard; the button says "Copiado" for 3 seconds. If the browser refuses the copy, nothing changes on screen (see Q75 in `design-system.md`, 14.2) | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area, then skeleton blocks for the pairs and the table |
| Loaded | as in the layout |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para o registro de alterações" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Empty, success | not applicable (a read-only page) |

## Responsive

360 px as above. The tables never scroll sideways: they are blocks per field.

## Accessibility

- `h1` is the action in words (`<title>` "Alteração de parceiro · {APP_NAME}"); the sections are `h2`. The diff is a real `table` with a hidden `caption` "O que mudou" and `th scope`; "Antes" and "Depois" are columns, so a screen reader reads "Telefone, Antes, (14) 99999-1111".
- A difference is never shown by color alone: the changed rows keep the word "Antes" and "Depois" as column headers; no red and green fills.
- The checkbox is labelled and its effect (rows appear) is announced politely ("12 campos mostrados").
- An anonymized or restricted value is words ("Dado anonimizado", "Dado restrito"), never a blank; its icon (`EyeOff`, `Lock`) is hidden from screen readers and is the second signal.

## Acceptance criteria covered

None (no feature spec). Derived: a record holds `before` and `after` (absent for a register and a purge), personal values may be anonymized, and a record can be traced to its request through `request_id`.

## Open points

- `GET /change-records/{id}` is confirmed in `openapi.json`. `before` and `after` are typed as `object | null`, with no further shape.
- `balance_before` and `balance_after` show the plain number: they are cents in a customer's credit and grams in a stock movement, and nothing in the record says which.
- The generic layout is a stopgap for the missing shape of `before` and `after`. If the modules agree on a stable shape (flat, snake_case fields with the same names as the API), this page gains a precise label for every field with no change of structure.
