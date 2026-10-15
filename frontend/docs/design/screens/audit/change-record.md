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
| Ação | the action in words (registry of `change-records.md`) | `action` |
| Registro | the kind of record and its name when the data has one | `entity`, `before`, `after` |
| Dados pessoais | shown only when `anonymized_at` is set: "Anonimizados em {data}" with `EyeOff`; the text under it: "A pessoa a quem esses dados pertencem foi apagada do sistema." | `anonymized_at` |

### O que mudou

The saved state is a JSON object. The screen lays it out as a table of fields.

- **Fields:** nested objects are flattened ("Endereço · Rua"); a list of plain values is one cell separated by commas ("Produtor, Cliente"); a list of objects becomes one row per item and field ("Linhas · 1 · Quantidade"). A field label comes from a registry in `features/audit/lib/audit-fields.ts` (`name` → "Nome", `phone` → "Telefone", `email` → "E-mail", `document` → "Documento", `types` → "Tipos", `state_registration` → "Inscrição estadual", `address` → "Endereço", `role` → "Perfil", `permissions` → "Permissões", `kind` → "Tipo"); a key not in the registry is shown as it came, in `text-muted-foreground`. Each module's spec may add its fields; the ticket's are in the table "Field names in words" of `screens/weighing/ticket.md` (`scale_code` → "Código do ticket", `gross_weight_kg` → "Peso bruto", `third_party` → "Pesagem avulsa", and so on), and the same words serve the keys of a `weighing.ticket.update` record.
- **Values:** shown by the field's kind when the registry knows it (`phone` through `Phone`, `document` through `Document`, a date or time through `DateTime`, a value in cents named `cost`, `value`, or `price` through `Money`); `true` and `false` as "Sim" and "Não"; `null` and an empty list as "—" with the hidden text "não informado"; everything else as the API sent it. A quantity is not converted (the record does not say its unit), so it is shown as the plain number.
- **Anonymized value** (the text `[anonymized]`): "Dado anonimizado" in italics with `EyeOff`, and `title` "Dado pessoal anonimizado porque a pessoa foi apagada do sistema."
- **Which rows:** only the fields whose values differ between `before` and `after`. The checkbox "Mostrar o que não mudou" (off by default) shows all of them, the unchanged ones in `text-muted-foreground`.
- **A register** (no `before`): one column "Valor" with the saved state; the section is titled "Dados cadastrados". **A purge** (no `after`): one column "Valor" with the last state; the section is titled "Dados apagados". **Both empty** (for example after the company's data was cleared): the text "Os dados desta alteração não são mais guardados." Records of an anonymization keep only counts in `after`; they show as ordinary fields.
- A change with an identical `before` and `after` shows "Nenhum campo mudou." and the checkbox.

### Relacionado

| Link | Where | Shown when |
|---|---|---|
| Ver as outras alterações desta mesma requisição | `/auditoria/alteracoes?requisicao={request_id}` | the record has a `request_id` (a job has none); the current record is among the results |
| Ver o histórico deste registro | `/auditoria/alteracoes?entidade={entity}&registro={entity_id}` | always |

### Dados completos (para o suporte)

A `Collapsible`, closed. Inside: the identifiers (the record's number, the request's, the actor's, the record's own id, with a "Copiar" button each) and the saved `before` and `after` as formatted JSON in `font-mono`, `text-sm`, in a scrollable block. The only place the screen shows ids and raw JSON; it is there so support can find the record in the database.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the record | `GET /change-records/{id}` (`audit_change_record_get`) → `{ data }` with the same fields as the list item; 404 `not_found` when the record is not the company's |
| Mostrar o que não mudou | local toggle | none |
| The two links | navigate | none |
| Copiar (in the complete data) | copies the value; the button says "Copiado" for 3 seconds | none |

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

## Acceptance criteria covered

None (no feature spec). Derived: a record holds `before` and `after` (absent for a register and a purge), personal values may be anonymized, and a record can be traced to its request through `request_id`.

## Open points

- `GET /change-records/{id}` is confirmed in `openapi.json`. `before` and `after` are typed as `object | null`, with no further shape.
- The generic layout is a stopgap for the missing shape of `before` and `after`. If the modules agree on a stable shape (flat, snake_case fields with the same names as the API), this page gains a precise label for every field with no change of structure.
