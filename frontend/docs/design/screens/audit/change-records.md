# Change records (registros de alteração)

## Purpose, users, route

- **Purpose:** who changed what in the company, when, and how it was before and after. Answers "who removed this partner?", "who changed the harvest dates?", "what did the scale integration post yesterday?". Records are never edited or deleted.
- **Users:** the owner (most), and members granted `change_record:read` (an accountant, a manager). Desktop first; occasional use, but each visit is an investigation: filters and a readable diff matter more than speed.
- **Route:** `/auditoria/alteracoes` (assumed, A2), detail in a `Sheet` (`?registro=<id>`). Menu: Auditoria > Registros de alteração, owner or `change_record:read`. Both company kinds.
- **API:** `GET /change-records?page&per_page&from&to&actor_id&action&entity&entity_id&request_id`, `GET /change-records/{id}`.
- `ChangeRecordData`: `id`, `request_id` (nullable), `company_id`, `actor_kind` (`user`, `integration`, `system`, `anonymous`), `actor_id` (nullable), `action` (`<module>.<entity>.<usecase>`), `entity`, `entity_id`, `before` (nullable JSON), `after` (nullable JSON), `personal_fields[]` (JSON Pointer paths), `subject_ids[]`, `occurred_at`, `anonymized` (bool; the anonymization month is stored but never returned or shown, so anonymized records stay unlinkable).
- Reading the audit is audited too (the screen says so in its description).

## Labels (`lib/audit-labels.ts`)

The API sends codes; users never see them as the main text (7.4). The label table is static, built from the module docs, with a unit test that fails when a known `action` has no label (like the permission labels).

**Who** (`actor_kind` + `actor_id`):

| `actor_kind` | Shown as | Icon |
|---|---|---|
| `user` | the member's name (from `GET /members`, see "Names"); a user who is no longer a member: "Ex-membro" + short id; an anonymized actor (`anonymized` true and the id unknown): "Pessoa anonimizada" | `User` |
| `integration` | "Chave {nome}" (from `GET /integration-keys`), revoked keys too; unknown: "Chave de integração" | `KeyRound` |
| `system` | "Sistema" (automatic: the scale, finance, or a job reacting to another change) | `Cog` |
| `anonymous` | "Sem login" (sign-up and access codes) | `UserX` |

**What** (`action` → verb + entity): the verb comes from the last part of `action`, the entity from `entity`.

| Usecase (last part) | Verb (pt-BR) |
|---|---|
| `register` | Cadastrou (Registrou for a movement) |
| `update` | Alterou |
| `remove` | Excluiu |
| `purge` | Apagou definitivamente |
| `reverse` | Estornou |
| `anonymize` | Anonimizou |
| `user_purged`, `partner_purged` | "Removeu dados de pessoa apagada" (whole action) |
| any other | "Outra ação em" + entity; the code is shown in the detail only. Wave 2 specs add their verbs (ticket revert, repost, correct...) |

| `entity` | Label (with article for the sentence) |
|---|---|
| `partner` | o parceiro |
| `member` | o membro |
| `company` | a empresa |
| `integration_key` | a chave de integração |
| `product` | o produto |
| `harvest` | a safra |
| `movement` | o movimento |
| `delivery` | o envio de mensagem |
| `records` | registros da auditoria |
| others (wave 2: `ticket`, `scale`, `participant_alias`, `product_alias`, `discount_alias`, `title`, `settlement`, `account`, `transaction`, `purchase`, `sale`, `withdrawal`, `input_purchase`, `board_price`, `freight`, `category`) | added with wave 2 (`../finance/`, `../weighing/` specs); until then the entity code in muted monospace |

Sentence: "{Quem} {verbo} {entidade} {nome}", e.g. "Maria Souza alterou o parceiro João da Silva." The record's name comes from `after.name` or `before.name` when present (it is data of the record itself, already in the response); else nothing.

**Fields** (keys of `before`/`after`): a shared dictionary of common keys (`name` Nome, `phone` Telefone, `email` E-mail, `document` CPF ou CNPJ, `types` Tipos, `address` Endereço, `state_registration` Inscrição estadual, `role` Papel, `permissions` Permissões, `category` Categoria, `subcategory` Tipo, `unit` Unidade, `crop` Cultura, `starts_on` Início, `ends_on` Fim, `quantity` Quantidade, `cost` Custo, `reason` Motivo, `occurred_at` Data, `deleted_at` Excluído em, `kind` Tipo de movimento, `owner_id` Dono, `harvest_id` Safra, `product_id` Produto, `lines` Linhas). A key outside the dictionary shows as itself in muted monospace. Values are shown raw-but-formatted: dates in pt-BR, booleans "Sim"/"Não", null "–"; ids are not resolved to names in v1 (Q27), and quantities/money are shown as stored with the unit hint "(em gramas)" / "(em centavos)" because the record doesn't carry the product's unit.

## Layout

```
Registros de alteração
Quem mudou o quê na empresa. Consultar esta tela também fica registrado.
+---------------------------------------------------------------------------+
| [Quem v] [O que v] [Ação v] [De 15/11] [Até 21/11] [Limpar filtros]       |
| Filtro: Últimos 7 dias (x)                                                |
+---------------------------------------------------------------------------+
| Quando             Quem                 O que                                   [..]|
| 21/11/2026 14:07   Maria Souza          Alterou o parceiro João da Silva            |
| 21/11/2026 14:05   Chave Balança 1      Registrou o movimento                       |
| 21/11/2026 09:30   Sistema              Registrou o movimento                       |
| 20/11/2026 18:02   Pessoa anonimizada   Excluiu o produto Ureia                     |
+---------------------------------------------------------------------------+
| 1-20 de 1.204                     [20 v] por página       [<] 1 2 3 ... [>] |
+---------------------------------------------------------------------------+
```

- **Columns:** Quando (`dd/MM/yyyy HH:mm:ss`, seconds matter here; the cell is the link to the detail), Quem (icon + name), O que (the sentence), row action "Ver detalhes" (single visible `ghost` button, no menu).
- A record with `anonymized` true shows a muted `Badge` "Anonimizado" (`EyeOff`) after the sentence.
- **Order:** the API's (`occurred_at` desc).
- **Filters** (URL, names as the API):
  - `actor_id`: "Quem" `Combobox` of members (`GET /members`) and integration keys (`GET /integration-keys`), grouped "Membros" / "Chaves de integração". Each group appears only if the user can read it; with neither, the filter is hidden. Records by "Sistema" or "Sem login" can't be filtered by actor (they have no `actor_id`).
  - `entity`: "O que" `Select` with the entity labels above (plural: Parceiros, Membros, Empresa, Chaves de integração, Produtos, Safras, Movimentos; wave 2 adds its own).
  - `action`: "Ação" `Select` populated from the actions of the chosen entity ("Cadastro", "Alteração", "Exclusão", "Exclusão definitiva", "Estorno"...); disabled without an entity ("Escolha o que foi alterado primeiro."). Sent as the full code (`party.partner.update`).
  - `entity_id`, `request_id`: set only by links ("Histórico" from another screen, or "Ver alterações desta requisição" from a request record); shown as chips "Deste registro" / "Desta requisição", clearable.
  - Period `from`/`to`: as in `movements.md` (date inputs, presets Hoje, 7 dias, Este mês, Mês passado; `[from, to)` with `-03:00`). **Default: Últimos 7 dias**, as a chip (5.1 and board question 19: a default period keeps the count fast; changes if the user answers otherwise).
- **"Histórico" entry points (other screens):** detail sheets of partners, products, harvests, and members may show a link "Ver histórico de alterações" to `/auditoria/alteracoes?entity={entity}&entity_id={id}` (period cleared), only for the owner or `change_record:read`. This spec defines the link; each screen adds it when its spec is next revised.
- **`base`:** cards: when + who on the first line, the sentence below, chevron.
- **Keyboard:** `j`/`k`, Enter opens the detail.

## Detail (`Sheet` right, 560 px on `lg`; full width on `base`)

```
Alterou o parceiro João da Silva
21/11/2026 14:07:31 · Maria Souza
[Anonimizado]                                             (when anonymized; no date)

Alterações
| Campo        | Antes                | Depois                |
| Telefone     | (14) 99999-9999      | (14) 98888-7777       |
| Tipos        | Cliente              | Cliente, Motorista    |
| Nome         | [Dado anonimizado]   | [Dado anonimizado]    |

> Dados completos                     (Collapsible: before / after JSON, read-only)

Detalhes técnicos
Ação          party.partner.update
Registro      partner · 0193f2...a1 (copy)   [Abrir parceiro]
Requisição    0193f2...77 (copy)            [Ver requisição]
Código        0193f3...0c (copy)
```

- **Alterações** (the diff): for `update`, only the fields whose value differs between `before` and `after` (deep compare; nested objects flattened one level: "Endereço › Cidade"; arrays shown as a comma list). For `register`, a two-column list "Campo / Valor" of `after`. For `remove`, the same list of `before` plus "Excluído em". For `purge`, `before` only, titled "Dados apagados". Values of `personal_fields` that were anonymized (`"[anonymized]"`) show a muted `Badge` "Dado anonimizado" instead of the text.
- **Company purged:** `before` and `after` are both null: "Os dados desta alteração foram removidos quando a empresa foi apagada. Ficam quem fez, o quê e quando." (from the audit doc).
- **Dados completos:** `Collapsible`, closed by default, showing `before` and `after` as formatted JSON in a `<pre>` with horizontal scroll inside; for the investigation the diff can't show.
- **Detalhes técnicos:** the `action` code, entity + `entity_id`, `request_id`, record id, each copyable; "Abrir {entidade}" links to the record's screen when it exists and the user can read it (partner `?parceiro=`, product, harvest, movement `?movimento=`); "Ver requisição" links to `/auditoria/requisicoes?registro=<request record>` (found with `GET /request-records?...` is not possible by `request_id`: see Q28; until then the link opens the request records list filtered by the same minute and actor).
- "Ver todas as alterações deste registro" sets the list filter `entity_id`.

**Personal data:** the diff shows personal data as the API returns it (names, phones, documents). Whether non-owner readers should see them masked is board question 17; the screen follows the answer (if masked by the API, the "Dado anonimizado" badge pattern is reused with "Dado oculto").

## States

| State | Text |
|---|---|
| Loading | table skeleton, 8 rows; detail: block skeletons |
| Empty in the default period | `Empty` icon `History`, "Nenhuma alteração nos últimos 7 dias", "Escolha outro período para ver alterações anteriores.", "Ver todos os períodos" |
| Empty, filtered | "Nada encontrado" / "Nenhum resultado para os filtros escolhidos." / "Limpar filtros" |
| Error | `ErrorState`, "Tentar de novo" |
| No permission | "Você não tem acesso a esta tela" |
| Detail not found | inside the `Sheet`: "Não encontramos este registro." and "Fechar" |
| Actor name unavailable (no `member:read`, or not a member anymore) | "Ex-membro" or "Membro" + the first 8 characters of the id in monospace, with a `Tooltip` "Nome indisponível" (Q27) |

## Responsive and accessibility

- 360 px: cards; filters in the bottom "Filtros" sheet; the detail full screen, the diff table becomes stacked pairs ("Telefone: antes (14) 9999..., depois (14) 9888...").
- Table caption "Registros de alteração de {De} a {Até}". The diff is a real table with `scope="col"` headers "Campo", "Antes", "Depois"; anonymized values have `sr-only` "dado anonimizado".
- JSON in "Dados completos" is in a focusable region (`tabindex="0"`, `aria-label="Dados completos do registro"`) so it can be scrolled by keyboard.
- Times include seconds and are read with the date.

## Acceptance criteria covered

No feature spec. Follows `crates/audit/CLAUDE.md`: only the active company's records; ordered by `occurred_at` desc; filters by period, actor, action, entity, entity id, request id; records never edited; anonymization shown, not hidden; a purged company's records keep who, what, and when.

## Questions

Q27 (actor and record names), Q28 (request record by `request_id`), board questions 17 (personal data for non-owners) and 19 (count or default period).
