# Compradores do contrato de venda (#71, slice 1)

**Used in:** `contract-form.md` (open sale contract, edit and register), `contract.md` (the page, read) and a dialog for a closed contract · **Users:** the grain trader and the office clerk · **Permission:** `contract:create` (register), `contract:update` (change), `contract:read` (see)

Rules: ADR 0012 (section 1 and "API contract"), `docs/product/features/sale-contract-several-buyers.md` (AC-1 to AC-9). Patterns: `design-system.md` 6.12 (pickers), 6.4 (dialog), 8, 9. Nothing here changes the principal buyer: `partner_id` stays as it is and cannot change after registration. Slices 2 and 3 (recipient at issue, per-CNPJ figures) are not designed here.

## Purpose

A sale can be shipped to more than one partner (CNPJs of the same buyer, added over time). The contract keeps its **principal buyer** and gets 0 to 9 **other buyers**, each a distinct existing partner. **No quantity is typed per buyer** (AC-4): the list says only who may receive.

## The component `ContractBuyersEditor`

Local to the feature; props: `value` (partner ids), `principal` (id and document), `onChange`, `disabledReason` (see "When it is not offered").

```
Outros compradores (opcional)
Quem mais pode receber as notas deste contrato, além de Empresa B.
[ Adicionar comprador                         v ]
+--------------------------------------------------------------+
| Empresa B Filial 2            12.345.678/0002-76   [Remover] |
| Outro Grupo Ltda   (i) Raiz do CNPJ diferente.     [Remover] |
|                       98.765.432/0001-10                     |
+--------------------------------------------------------------+
2 de 9 outros compradores.
```

- **Picker:** `PartnerCombobox` (every partner, 6.12) with the visible label "Adicionar comprador" and the placeholder "Buscar parceiro". The principal and the partners already in the list stay in the list of options but disabled, with the line "Já está no contrato." (so the clerk sees why, instead of not finding the partner). Choosing one **appends a row, empties the picker and keeps the focus on it**, so several can be added in a row; a polite status says "Empresa B Filial 2 adicionado. 1 de 9." There is no "new partner" action here.
- **Rows:** a `ul`; each `li` has the name (a link to `/parceiros/{id}` with `partner:read`, otherwise plain text), the document (`Document`, masked, `tabular-nums`) and a ghost "Remover" button (44 px; accessible name "Remover {nome}"). Order: as added in the form; as the API returns after saving (by name, `buyers`).
- **Different CNPJ root (AC-1):** when the principal's and the row's documents are both CNPJs and the first 8 characters differ, the row carries an `Info` icon and the text "Raiz do CNPJ diferente do comprador principal." in `text-muted-foreground`. Information only: it never blocks and has no color of its own. A CPF or a different kind of document shows nothing.
- **Remove:** takes the row out at once, no confirmation (nothing is saved before "Salvar"); the focus goes to the previous row's "Remover" or, if none, to the picker; status "{nome} removido. 1 de 9." When the list empties, the line "Nenhum outro comprador." shows in its place.
- **Counter:** "{n} de 9 outros compradores." (`text-sm text-muted-foreground`, in the polite status too). At 9 the picker is disabled and the line says "Limite de 9 compradores além do principal."; removing a row enables it again.
- Without `partner:read` the picker is replaced by "Você não tem permissão para ver os parceiros." and the list stays as it is (the ids already there are sent back unchanged).

## In the contract form

- **Where:** a `Collapsible` "Outros compradores (opcional)" right after the "Comprador" field, inside "O contrato". Closed on a new contract; it opens by itself on a contract that has other buyers or when its field has an error. Its trigger shows the count when closed: "Outros compradores (2)".
- **Kind:** drawn only for **Venda**. On a cerealista, choosing "Compra" hides it, keeps the choice in the state and sends nothing (as the troca does). If the API still answers "Só o contrato de venda aceita mais de um comprador." the form shows it in an `Alert` at the top of the group. On a farm it is always drawn.
- **Until a buyer is chosen:** the group shows only "Escolha o comprador primeiro." (the principal is needed to exclude it).
- **Changing the principal** is not possible on edit; on register, changing "Comprador" removes the new principal from the list if it was there, with the status "{nome} saiu da lista de outros compradores."

### When it is not offered (the rules of ADR 0012 as texts)

| Contract | The group shows | Source |
|---|---|---|
| "A fixar" (sale) | `Alert` info with the text "Contrato a fixar ainda não aceita mais de um comprador."; no picker. When the list already has buyers the rows stay with "Remover" (so the clerk can take out what blocks the save; nothing hidden is sent); with none, the note only | 422 on `additional_buyer_ids` |
| Fixed price with a troca (the troca group has input purchases) | `Alert` info "A troca ainda não aceita mais de um comprador. Tire a troca para incluir outros compradores."; no picker; rows with "Remover" stay when buyers exist, as above | `barter_several_buyers` |
| Other buyers in the list and the clerk opens "Troca por insumos" | in `contract-barter.md`'s group, instead of the list: `Alert` info "A troca ainda não aceita mais de um comprador. Tire os outros compradores para montar a troca." and the group's fields are not drawn | `barter_several_buyers` |
| Changing the price to "A fixar" with other buyers in the list | the choice is allowed; on save the API answers on `pricing`, shown under "Preço": "Contrato a fixar ainda não aceita mais de um comprador."; the clerk removes the buyers or goes back | 422 on `pricing` |

The form prevents these cases, and when it still gets the API's answer it shows the message as above (field `additional_buyer_ids`: under the list; `barter_several_buyers`: `Alert` destructive at the top with the API's message).

### Sending

`additional_buyer_ids: [uuid]` on `POST /contracts`; on `PATCH` only when the set changed (it replaces the whole set; `[]` clears it; absent leaves it). Response `buyers: [{ partner_id, name, document, principal }]` fills the page.

### Errors

| Answer | What the user sees |
|---|---|
| 422 `invalid` on `additional_buyer_ids` ("O contrato aceita no máximo 9 compradores além do principal." · "O comprador principal já está no contrato." · "Um comprador aparece mais de uma vez." · the two above) | under the list, tied to the group with `aria-describedby`; the group opens; focus on the picker |
| 422 `contract_buyer_in_use` "Este comprador já tem entregas neste contrato." | `Alert` destructive inside the group: the API's message **and the button "Recarregar compradores"**, which puts the saved list back. The answer does not say which buyer, so the form does not guess; the page of the contract lists the deliveries |
| 422 `barter_several_buyers` "A troca ainda não aceita mais de um comprador." | `Alert` destructive at the top with the API's message |
| 404 `not_found` (a partner removed meanwhile) | the contract form's existing 404 row: `Alert` at the top and the contract is refetched in the background (in the dialog it stays open with the API's message) and the unsaved list is **kept** |
| 409 `conflict` | the form's existing `Alert` with "Atualizar". In the dialog, "Atualizar" is the only thing that reloads the list and replaces the unsaved one; it then shows "A lista foi atualizada." |

## On a closed contract: "Mudar os compradores"

The API lets the list change **at any time, also on a closed contract** (it only widens who may receive notes of sales already allocated), but the form of a closed contract is read-only. So, as for the number (`contract-number-dialog.md`), there is a dialog.

- **Where:** in `contract.md`, the "Comprador" row gets a ghost button "Mudar os compradores" (needs `contract:update`; sale contracts with fixed price and **without a troca** only, because the API refuses other buyers on a troca; hidden otherwise, with no hint on the page, the form explains it). Open and closed contracts both use it from the page; an open contract can also use the form.
- **Dialog (6.4):** title "Compradores do contrato", a `Dialog` with `ContractBuyersEditor` and `FormActions`: "Cancelar" and "Salvar". Size `max-w-lg`; on 360 px a full-screen sheet with the actions sticky at the bottom. Focus lands on the picker; Esc and "Cancelar" ask "Descartar as alterações?" only when the list changed.
- **Save:** `PATCH /contracts/{id}` `{ additional_buyer_ids }`; success toast "Compradores salvos.", the dialog closes, the page reads the new `buyers`. Duplicate submit is prevented by disabling "Salvar" ("Salvando…"). While it saves, "Cancelar", Esc and the close button do nothing. Errors as in the table above, inside the dialog.
- With no change, "Salvar" closes the dialog without a request and shows the toast.

## On the contract page (`contract.md`)

In "O contrato", the "Comprador" row keeps the principal. Below it, when `buyers` has more than one item, a row **"Outros compradores"** with a `ul`: the name (link with `partner:read`), the document, and the CNPJ-root information of the form. Without other buyers the row is not drawn (the page does not advertise the feature); the button "Mudar os compradores" is the way in. Title area and breadcrumbs keep showing the principal only.

```
|   Comprador          Empresa B                  [ Mudar os compradores ] |
|   Outros compradores Empresa B Filial 2   12.345.678/0002-76             |
|                      Outro Grupo Ltda     98.765.432/0001-10             |
```

## In the list (`contracts.md`) and the filter

- **"+N":** after the partner's name, an outline `Badge` "+N" (N = `additional_buyers_count`), with the hidden text "e mais N compradores" ("e mais 1 comprador"). Not shown when 0. On the 360 px item it follows the name on the same line.
- **The filter "Parceiro"** finds a contract by its principal **or** any other buyer (AC-3). Texts: the control keeps "Parceiro: Todos" and its options; under the `FilterBar`, when a partner is chosen, the `text-sm text-muted-foreground` line "Mostra os contratos em que {nome} é o comprador ou um dos outros compradores." (not on a purchase-only list: it is shown whenever the filter is on, because the choice of kind is separate). The line is the scope note of `system/patterns-filters.md` 6.26a ("The scope note of an applied filter"): outside the filter group, not counted in the bar's height, with its own allowance.
- **Why this row matched:** the API does not say which buyer matched, but the screen knows the chosen id and the principal's `partner_id`. When they differ, the row adds a line in `text-sm text-muted-foreground`: "Inclui {nome do filtro}". The contract is shown whole (the figures are per contract).
- **Totals (`contracts-totals.md`, `contracts-totals-home-card.md`):** under a "Parceiro" filter a contract counts whole, once, as the list shows it; the filter chip and the block's note use the line above. No other change.
- **Empty result:** "Nenhum contrato para este parceiro." is the list's existing empty state with the filter on.

## Accessibility

- The group is a `fieldset`/`Collapsible` whose trigger has `aria-expanded`; the legend "Outros compradores" and the helper are read with it. The picker is a `combobox` (6.12); disabled options have `aria-disabled` and their reason in the option text, not only in color.
- Each "Remover" has its own name ("Remover {nome}"; while the name loads, "Remover comprador", never "Carregando…"); the rows are a list, so a screen reader announces "lista, 2 itens". Status messages (add, remove, count, limit) go to one polite `role="status"`.
- The root-difference note is text with an `aria-hidden` icon. Nothing depends on color.
- Tab order: trigger, picker, each row's link and "Remover", then the form's next field. Targets 44 px; at 360 px a row is a block (name and document, then the note, then "Remover" at the end), no horizontal scroll.

## Criteria covered

AC-1 (list of up to 9, distinct, principal excluded, root note as information), AC-2 (purchase: not drawn; the API's text if it comes), AC-3 (principal and "+N", filter by any buyer), AC-4 (no quantity per buyer), AC-5 (text of the refusal), AC-6 (barter texts, both orders), AC-7 (permissions in "Used in"), AC-9 (existing contracts have no row, nothing to migrate in the screen). AC-8 is the backend's audit.

## Open points

- The phrase "Raiz do CNPJ diferente do comprador principal." and the line "Inclui {nome}" are mine; the PO confirms.
- `contract_buyer_in_use` does not say which buyer: "Recarregar compradores" is the recovery. If the API adds the partner id, the row can be marked and kept in the list.
- Whether a contract with a troca should offer a one-click "Tirar a troca" is not designed (the form has the way already).
- Slices 2 to 5 (recipient at issue, per-CNPJ figures, print, group) need their own specs.

**Implementation:** Vitral (frontend), QA Frontend.
