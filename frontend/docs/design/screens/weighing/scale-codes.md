# Scale codes (códigos da balança)

## Purpose, users, route

- **Purpose:** link how each scale identifies participants and products (its own codes and names, "MARCO" code 15) to the system's partners and products, so tickets can reach the stock and be found by partner or product. Each scale registration is one code; two codes of the same person are linked to the same partner. Discount kinds are listed for reference only.
- **Users:** the office clerk (desktop, keyboard, in bursts: a new scale sends dozens of codes at once); the scale's responsible after an alert; the operator on a tablet occasionally.
- **Route:** `/balanca/codigos` (assumed, A2), with tabs in the URL: `?aba=participantes` (default), `produtos`, `descontos`. Menu: Balança > Códigos da balança, owner or any of `participant_alias:read`, `product_alias:read`, `discount_alias:read`; each tab only with its permission. **Cerealista only.**
- **API:** `GET /participant-aliases?page&per_page&scale_id&partner_type&linked&partner_id&search`, `GET/PATCH /participant-aliases/{id}` (`{ partner_id, own_stock }`); `GET /product-aliases?page&per_page&scale_id&linked&product_id&search`, `GET/PATCH /product-aliases/{id}` (`{ product_id }`); `GET /discount-aliases?page&per_page&scale_id&search`, `GET /discount-aliases/{id}`.
- `ParticipantAliasData`: `id`, `scale_id`, `partner_type`, `external_id`, `name`, `partner_id` (nullable), `own_stock`, `created_at`. `ProductAliasData`: `id`, `scale_id`, `external_id`, `name`, `product_id` (nullable), `created_at`. `DiscountAliasData`: `id`, `scale_id`, `external_id`, `name`, `created_at`.
- Aliases are created only by tickets; there is no create, remove, or rename here.

## Layout

```
Códigos da balança
Ligue os códigos que vêm da balança aos parceiros e produtos do sistema.
[ Participantes (12 sem vínculo) ] [ Produtos (2 sem vínculo) ] [ Descontos ]
+------------------------------------------------------------------------------+
| [Buscar pelo nome na balança  /] [Balança v] [Papel v] [Vínculo: Sem vínculo v] [Limpar] |
+------------------------------------------------------------------------------+
| Nome na balança   Código  Papel        Balança          Vínculo                   |
| MARCO             15      Produtor     Balança matriz   [Sem vínculo]   [Vincular] |
| MARCO ANTONIO     87      Produtor     Balança matriz   [Sem vínculo]   [Vincular] |
| COOP VALE         3       Cliente      Balança matriz   Coop. Vale Ltda [Alterar]  |
| FAZENDA (PROPRIA) 1       Produtor     Balança matriz   Estoque próprio [Alterar]  |
+------------------------------------------------------------------------------+
| 1-20 de 12                                                                   |
+------------------------------------------------------------------------------+
```

- **Tab counters:** "(n sem vínculo)" from `GET /participant-aliases?linked=false&per_page=1` and `GET /product-aliases?linked=false&per_page=1` (`meta.total`); hidden when 0.
- **Participantes columns:** Nome na balança (as sent, uppercase as it came), Código (`external_id`, monospace), Papel (partner type label, 13.4), Balança (only with more than one scale), Vínculo (partner name via `useEntityNames`, or "Estoque próprio", or `Badge` warning "Sem vínculo" `Link2Off`; linked shows `Link2` icon), and the visible row action "Vincular" / "Alterar" (`ghost`, with `participant_alias:update`). `DropdownMenu` "Ações do código {código}": "Ver tickets" (`/balanca/tickets?participant_alias_id=`, period cleared), "Desfazer vínculo" (when linked).
- **Produtos columns:** Nome na balança, Código, Balança, Vínculo (product name, or "Sem vínculo"), "Vincular"/"Alterar" (`product_alias:update`); menu: "Ver tickets" (`?product_alias_id=`), "Desfazer vínculo".
- **Descontos columns:** Nome na balança, Código, Balança, Recebido desde (`created_at`). Help above the table: "Descontos não precisam de vínculo. A lista mostra os tipos de desconto que a balança já enviou." No actions.
- **Filters** (URL, names as the API): `search` ("Buscar pelo nome na balança"; accents and case ignored by the API; 300 ms; 2 characters; `/`), `scale_id` (`Select`, when more than one scale), `partner_type` ("Papel", Participantes only), `linked` ("Vínculo": Todos, Sem vínculo, Vinculados). **Default `linked=false`** ("Sem vínculo") as a chip: the screen exists to clear that list. `partner_id`/`product_id` only by links from other screens (chip "Vinculados a {nome}").
- **Order:** the API's.
- **`base`:** cards: name + code, role, link state, the action button full width.
- **Keyboard (clerk's burst):** `j`/`k` move between rows, Enter or `v` opens "Vincular" for the focused row; after a link is saved, focus moves to the next "Sem vínculo" row (with the default filter, the saved row leaves the list and focus goes to the row now in its place).

## `AliasLinkDialog` (shared with the ticket detail)

`ResponsiveDialog` (`Dialog` 28rem on `lg`, bottom `Drawer` on `base`).

```
Vincular código da balança
MARCO · código 15 · Produtor · Balança matriz

Parceiro
[ Buscar parceiro                              v ]
  Sugestões
  Marco Antonio Pereira   123.456.789-09   Produtor
  Marcos Silva            987.654.321-00   Produtor
( ) Estoque próprio (a própria empresa)          (Produtor only)
[Cadastrar parceiro]

[Cancelar]                                   [Vincular]
```

- **Participant:** `EntityCombobox` of partners (`GET /partners?search=`), opened with **suggestions**: `GET /partners?search={alias name}&type={partner_type}` (first 5), so "MARCO" offers "Marco Antonio Pereira". Each option shows name, document, and types. "Cadastrar parceiro" opens `PartnerFormDialog` with the name prefilled (as typed by the user from the alias name, title case) and the type preselected; the new partner is selected on return. For a **Produtor** alias, a `RadioGroup` adds "Estoque próprio (a própria empresa)": "Use para os tickets do grão da própria empresa, como as vendas dela." (module doc).
- **Product:** `EntityCombobox` of products with suggestions by the alias name (`GET /products?search=`); only products measured in kg are selectable; others show disabled with "Não é medido em quilos" (the API enforces `product_not_in_kilograms`). "Cadastrar produto" opens `ProductFormDialog` with the name prefilled and the category Grãos preselected.
- **Changing an existing link:** the current one is shown ("Vinculado a: Coop. Vale Ltda"); the help under the title: "A mudança vale para os tickets passados e futuros nas buscas. Tickets já lançados no estoque não mudam: desfaça e relance o ticket para corrigir o estoque." (module doc, Linking 5 and Stock).
- **Vincular:** `PATCH /participant-aliases/{id}` with `{ partner_id }` or `{ own_stock: true }`; `PATCH /product-aliases/{id}` with `{ product_id }`. 200: toast "Código vinculado. Os tickets aguardando este vínculo entram no estoque em até 1 minuto." (job every minute), the lists, counters, and any open ticket refetch.
- **Desfazer vínculo** (menu): `ConfirmDialog` level 1: "Desfazer o vínculo do código {código} ({nome})?" / "Os próximos tickets deste código ficam aguardando vínculo e não entram no estoque. Os que já entraram continuam." / "Cancelar", "Desfazer vínculo". Sends `{ partner_id: null }` (or `{ own_stock: false }`) / `{ product_id: null }`. Toast "Vínculo desfeito."

## Error mapping

| Status / code | Placement |
|---|---|
| 422 `product_not_in_kilograms` | under the product field |
| 422 `invalid` + `field` (`partner_id`, `own_stock`, `product_id`) | under the field |
| 404 `not_found` (partner or product removed meanwhile, or the alias) | `Alert` in the dialog with the message; the combobox refetches |
| 403 `forbidden` | toast with the message |
| 409 `conflict` | `Alert` in the dialog with "Recarregar" |

## States

| State | Text |
|---|---|
| Loading | table skeleton; counters `Skeleton` |
| All linked (default filter, empty) | `Empty` icon `Link2`, "Todos os códigos estão vinculados", "Quando a balança enviar um código novo, ele aparece aqui.", "Ver todos os códigos" (sets `linked` to Todos) |
| Never had (no scale codes at all) | `Empty` icon `Scale`, "Nenhum código ainda", "Os códigos chegam com os tickets da balança.", link "Configurar a balança" (`scale:read`) |
| Empty, filtered | "Nada encontrado" / "Nenhum resultado para os filtros escolhidos." / "Limpar filtros" |
| Suggestions empty | inside the combobox: "Nenhum parceiro parecido com {nome}." + "Cadastrar parceiro" |
| Error | `ErrorState`, "Tentar de novo" |
| No permission (tab) | the tab is hidden; the whole screen without any of the three: "Você não tem acesso a esta tela" |
| Not available (Fazenda) | "Esta tela não existe para Fazenda." |

## Responsive and accessibility

- 768 px (tablet): table with Nome, Código, Papel, Vínculo + action; 44 px buttons.
- 360 px: cards; the dialog as a bottom `Drawer`, suggestions as 48 px rows.
- Tabs are `Tabs` with counts in the label text ("Participantes, 12 sem vínculo" for screen readers).
- "Sem vínculo" is a text badge with an icon; the linked state shows the name, so color never carries it alone.
- After linking, focus moves to the next row's action, and a polite live region says "Código vinculado. Próximo: {nome}."

## Acceptance criteria covered

No feature spec (#6 rules in `crates/weighing/CLAUDE.md`, Linking and ParticipantAlias/ProductAlias usecases): one alias per scale, code, and (for participants) partner type; link, own stock for producers only, never both; unlink; products must be in kg; linking changes searches immediately and never changes tickets; discount aliases have nothing to link.

## Questions

Q19 (names by ids), Q33 (bulk linking), board question 4 (suggestions find "MARCO" in "Marco Antonio" only if the partner search matches part of a name).
