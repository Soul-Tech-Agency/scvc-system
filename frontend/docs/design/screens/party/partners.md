# Partners (parceiros)

## Purpose, users, route

- **Purpose:** the company's address book of people and companies it does business with: producers, customers, carriers, grain merchants (cerealistas), and drivers. Other modules (stock, scale, finance) pick partners from here.
- **Users:** the office clerk (many times a day, keyboard), the owner. A scale operator or farm manager only reads (`partner:read`).
- **Route:** `/parceiros` (assumed, A2). Menu: Cadastros > Parceiros, for the owner or `partner:read`. Both company kinds.
- **API:** `GET /partners?page&per_page&type&search`, `POST /partners`, `GET /partners/{id}`, `PATCH /partners/{id}`, `DELETE /partners/{id}`, `POST /partners/{id}/purge`.
- `PartnerData`: `id`, `name`, `phone`, `document`, `types[]`, `state_registration` (nullable), `address` (nullable: `street`, `number`, `complement` nullable, `district`, `city`, `city_code`, `state`, `zip`), `created_at`.

**Partner branches (filiais, several CNPJs per partner): not designed.** They are being specified. Where they will go, so the structure doesn't have to be redone:
- in the detail `Sheet`, a section "Filiais" after "Endereço" (list of CNPJ + name + address, with "Adicionar filial");
- in the list, a small count next to the name ("+2 filiais") and the search matching a branch's CNPJ;
- the rule "document unique within the company" and the error text "Já existe um parceiro com este CPF ou CNPJ." may change with them; the form maps `document_in_use` to the document field and does not hard-code the text.

## Layout

```
Parceiros                                            [+ Cadastrar parceiro]
+-----------------------------------------------------------------------+
| [Buscar por nome ou documento  /] [Tipo: Todos v] [Limpar filtros]    |
+-----------------------------------------------------------------------+
| Nome              Documento           Tipos               Telefone     [..]|
| Fazenda Santa Fé  12.345.678/0001-90  Produtor            (14) 3333-4444  |
| João da Silva     123.456.789-09      Cliente Motorista   (14) 99999-9999 |
| Transp. Rota Sul  98.765.432/0001-10  Transportadora      (11) 4000-5000  |
+-----------------------------------------------------------------------+
| 1-20 de 134                      [20 v] por página       [<] 1 2 3 [>]   |
+-----------------------------------------------------------------------+
```

- **Columns:** Nome (first cell is the link that opens the detail), Documento (masked, monospace is not used: tabular numbers, left), Tipos (`Badge variant="secondary"` per type, text only; more than 2 show "+1" with a tooltip and the full list in the detail), Telefone (masked, left), Cidade/UF (from the address, `lg` only; `–` when none), row actions.
- **Filters** (URL state through nuqs, names as the API): `search` (placeholder "Buscar por nome ou documento", 300 ms debounce, 2 characters minimum, `/` focuses it; accents and case are ignored by the API, and a document typed with or without punctuation matches), `type` (`Select`: Todos, Cliente, Produtor, Transportadora, Cerealista, Motorista). No default filter. "Limpar filtros" appears when any is set.
- **Order:** the API's (newest first), see Q18.
- **Row actions** (`DropdownMenu`, label "Ações de {nome}"): "Editar" (if `partner:update`), "Remover" (if `partner:delete`, destructive), "Apagar definitivamente" (owner only, destructive; see Q14: written as option (a)).
- **Row click** opens the detail `Sheet` (`?parceiro=<id>` in the URL, so it can be shared and survives reload).
- **`base`:** each partner a card: name, type badges, document, phone, chevron.
- **Keyboard:** `n` opens "Cadastrar parceiro"; `j`/`k` and arrows move the row focus; Enter opens the detail.

## Detail (`Sheet` right, 480 px; full width on `base`)

```
João da Silva                          [Editar] [...]
[Cliente] [Motorista]
Documento      123.456.789-09     (copy)
Telefone       (14) 99999-9999
Inscrição est. ISENTO
Endereço       Rua das Flores, 120 - Centro
               Bauru/SP - CEP 17000-000
Cadastrado em  13/10/2026

[future: Filiais]
```

`<dl>` pairs; fields without a value show `–` (aria-label "Não informado") and the section "Endereço" shows "Sem endereço cadastrado. O endereço é necessário para as notas emitidas para este parceiro." with "Adicionar endereço" (opens the edit form with the address open).

## Form: create and edit (`ResponsiveDialog`: `Dialog` 32rem on `lg`, bottom `Drawer` on `base`; scrolls inside)

Four required fields up front, the rest collapsed in "Mais detalhes (opcional)" (`Collapsible`). The same form is exported to `components/shared/` as `PartnerFormDialog` so comboboxes in other modules can offer "Cadastrar parceiro" without importing from this feature.

```
Cadastrar parceiro
Nome                [                                  ]
CPF ou CNPJ         [                                  ]
Celular ou telefone [ (  )       -                     ]
Tipo (escolha um ou mais)
[ ] Cliente  [ ] Produtor  [ ] Transportadora
[ ] Cerealista  [ ] Motorista
> Mais detalhes (opcional)
    Inscrição estadual  [            ] [ ] Isento
    Endereço
    CEP [     -   ]  Rua [          ] Número [   ]
    Complemento (opcional) [        ]  Bairro [        ]
    Cidade [         ]  UF [v]  Código IBGE do município [       ]
[Cancelar]   [Cadastrar e adicionar outro]   [ Cadastrar parceiro ]
```

### Fields

| Label | Type | Mask | Required | Default | Validation message | API field |
|---|---|---|---|---|---|---|
| Nome | `Input`, `autocomplete="off"` | none; trimmed; no line breaks | yes | empty | "Informe o nome." | `name` |
| CPF ou CNPJ | `DocumentInput` | CPF/CNPJ with alphanumeric CNPJ (5.2) | yes | empty | "Informe um CPF ou CNPJ válido." | `document` |
| Celular ou telefone | `PhoneInput` | `(00) 00000-0000` or `(00) 0000-0000`, sent with `+55` | yes | empty | "Informe o telefone com DDD." | `phone` |
| Tipo | `Checkbox` group (fieldset "Tipo", at least one) | none | yes | none (a partner starts with a deliberate choice; if the dialog was opened from a combobox of producers, that type is preselected) | "Escolha pelo menos um tipo." | `types[]` |
| Inscrição estadual | `Input` + `Checkbox` "Isento" | digits only; with "Isento" checked the input is disabled and `ISENTO` is sent | no | empty | "Use só números ou marque Isento." | `state_registration` |
| CEP | `CepInput` | `00000-000`, sent 8 digits | with address | empty | "Informe o CEP com 8 números." | `address.zip` |
| Rua | `Input` | none | with address | empty | "Informe a rua." | `address.street` |
| Número | `Input` | none (accepts "S/N") | with address | empty | "Informe o número." | `address.number` |
| Complemento (opcional) | `Input` | none | no | empty | none | `address.complement` |
| Bairro | `Input` | none | with address | empty | "Informe o bairro." | `address.district` |
| Cidade | `Input` | none | with address | empty | "Informe a cidade." | `address.city` |
| UF | `Select` of the 27 states | none | with address | empty | "Escolha o estado." | `address.state` |
| Código IBGE do município | `Input inputmode="numeric"` | 7 digits | with address | empty | "Informe o código do município com 7 números." | `address.city_code` |

"With address" means: the address is optional as a whole; if any address field is filled, all except Complemento are required, with the group message "Preencha o endereço completo ou deixe em branco." on the first empty field. Help under the IBGE code: "Código de 7 números do município, no site do IBGE." (Q13; replaced by an automatic lookup if the API offers one).

Edit uses the same form filled in; the title is "Editar parceiro" and the primary "Salvar". Only changed fields are sent (`PATCH`). The form does not offer a way to remove an address or a state registration once saved (Q18).

### Actions

| Action | What it does |
|---|---|
| Cadastrar parceiro (primary, Enter) | `POST /partners`. 201: toast "Parceiro cadastrado.", dialog closes, list refetches, the new row is highlighted 2 s. |
| Cadastrar e adicionar outro (secondary, create only) | same call; the dialog stays open, resets the fields keeping the chosen types, focus on Nome. Toast "Parceiro cadastrado." |
| Salvar (edit) | `PATCH /partners/{id}`. 200: toast "Parceiro salvo." |
| Remover | `ConfirmDialog` level 1: "Remover o parceiro {nome}?" / "Ele deixa de aparecer nas listas e nas novas operações. O que já foi registrado com ele continua." (**proposed copy**: the documents say only that `remove` is a soft delete) / "Cancelar", "Remover". `DELETE /partners/{id}`. Toast "Parceiro removido." |
| Apagar definitivamente (owner) | `ConfirmDialog` level 2: "Apagar {nome} para sempre?" / "Os dados pessoais do parceiro são apagados e os vínculos com a balança são desfeitos. Esta ação não pode ser desfeita." / the user types the partner's name to enable "Apagar definitivamente". `POST /partners/{id}/purge`. Toast "Parceiro apagado." (Text derives from the `PartnerPurged` event: weighing unlinks aliases and audit anonymizes.) |
| Copy document | button in the detail, toast "Copiado." |

### Error mapping

| Status / code | Placement |
|---|---|
| 422 `invalid` with `field`: `name`, `phone`, `document`, `types`, `state_registration`, `address.zip`, `address.street`, `address.number`, `address.complement`, `address.district`, `address.city`, `address.city_code`, `address.state` | under the field; if inside the collapsed "Mais detalhes", it opens |
| 422 `document_in_use` | under CPF ou CNPJ: "Já existe um parceiro com este CPF ou CNPJ." |
| 409 `conflict` | `Alert` in the dialog with "Recarregar" |
| 403 `forbidden` on an action | toast with the message |
| 404 on edit/remove | toast with the message, list refetches |

## States

| State | Text |
|---|---|
| Loading | table skeleton, 8 rows; card skeletons on `base` |
| Empty, never had | `Empty` icon `Users`, "Nenhum parceiro ainda", "Cadastre produtores, clientes, transportadoras e motoristas para usar nas compras, vendas e tickets.", button "Cadastrar parceiro" (only if `partner:create`) |
| Empty, filtered | "Nada encontrado", "Nenhum resultado para os filtros escolhidos.", "Limpar filtros" |
| Error | `ErrorState`, "Tentar de novo" |
| No permission | "Você não tem acesso a esta tela" |
| Success | toasts above |
| Search too short | none: with one character, nothing is sent |

## Responsive and accessibility

- 360 px: the dialog is a bottom `Drawer`, full height when "Mais detalhes" is open; 48 px inputs; types as a vertical list of 44 px checkboxes; the action buttons are stacked at the bottom, primary first.
- 768 px: the table stays; Cidade/UF is hidden below `lg` (Nome, Documento, Tipos, Telefone remain).
- Table has a caption "Parceiros"; each type badge is text; "+1" has a visible `title` and an `sr-only` full list.
- Errors inside the collapsed section open it and focus the field; the dialog announces the first error.
- The type group is a `fieldset` with a `legend`.
- Level 2 confirmation keeps focus on "Cancelar"; typed text is compared case-insensitively.

## Acceptance criteria covered

No feature spec. Follows `crates/party/CLAUDE.md` (Partner usecases): document unique in the company, at least one type without duplicates, state registration digits or `ISENTO`, optional address, `search` by name or document, `type` filter.

## Questions

Q13 (IBGE code), Q14 (purge exposure), Q18 (clearing optional fields, list order), A1/Q10 (button visibility).
