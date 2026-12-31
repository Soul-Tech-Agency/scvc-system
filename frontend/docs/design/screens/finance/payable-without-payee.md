# Conta a pagar sem favorecido

**Routes:** `/financeiro/contas-a-pagar/nova`, `/financeiro/contas-a-pagar/{id}/editar` (form) · every screen that shows a partner of a conta · **Layout:** App · **Users:** the financial clerk, the owner · **Company kinds:** farm and grain merchant

Feature: `docs/product/features/payables-without-payee.md` (AC-1 to AC-11). This spec **extends** `title-form.md`, `title.md`, `titles.md`, `settlement-dialog.md` and the finance reports. Patterns: `design-system.md` 6.3, 6.12, 6.26, 9. Defaults assumed are marked **[Q1 default]**, **[Q2 default]**, **[Q3 default]**.

## 1. The word

One text for the absence everywhere: **"Sem favorecido"**. It is rendered in `text-muted-foreground`, never as a link, never as a badge, never with an icon. It is not written into data exports (AC-7: the CSV cell stays empty). Do not use "Parceiro removido" for it: that one means the partner existed and is gone (`partner_name` null **with** `partner_id` set); "Sem favorecido" means `partner_id` null.

## 2. The manual payable form (`title-form.md`)

Changes only on `/contas-a-pagar/nova` and its edit. The receivable form is untouched: "Receber de" stays required, with "Escolha o parceiro." (AC-2).

| Label | Required | Placeholder | Helper | API |
|---|---|---|---|---|
| Pagar a (opcional) | no | "Sem favorecido" | "Deixe vazio para contas como energia, taxas e impostos. Se quiser, escolha quem recebe. Na guia da folha, escolha um favorecido com CNPJ: sem ele, o contador não a encontra." | `partner_id` (omitted when empty) |

- The `PartnerCombobox` shows the placeholder when empty, and, once a partner is chosen, a clear option at the end of the list and a clear button in the field (`aria-label` "Limpar favorecido"). Clearing returns the placeholder; the focus stays on the field.
- The label reads "Pagar a (opcional)", written in the label, not only in the helper; the helper is tied by `aria-describedby`.
- With `?parceiro={id}` the field is pre-filled as today. The purchase-request flow (`?pedido=`) keeps "Pagar a" optional too, with its own line ("Na compra, a loja foi...") unchanged.
- The validation message "Escolha o parceiro." no longer exists for the payable.

**Edit mode [Q1 default].** For a **manual** payable the partner stops being locked: it is a `PartnerCombobox` again, so the payee can be set at any time and cleared **only while the conta has no baixa**. With a baixa, "Pagar a" is a `LabeledValue` (or "Sem favorecido") with the existing info `Alert` about baixas; the payee can still be **set** (not cleared) on a conta with baixa **[Q1 default: to confirm with the backend, since the rule says "cleared only while it has no settlements"; setting is always allowed]**. For a **generated** conta the payee stays a locked `LabeledValue` ("Pagar a: CPFL"), as today, and there is no way to clear it (AC-3).

**Errors.**

| State | What the user sees |
|---|---|
| 422 `invalid` on `partner_id` (receivable without partner, or a generated origin) | under the field in the receivable form: the API's message; for a payable form this cannot happen, but if the API answers it, `Alert` destructive at the top with the API's message |
| Clearing the payee on a conta with baixa (422) | `Alert` destructive at the top with the API's message; the field returns to its saved value |
| 404 `not_found` (partner removed meanwhile) | under the field: the API's message, the field is cleared; the clerk may save without payee |
| Picker without permission (`partner:read` missing) | the field says "Você não tem permissão para ver os parceiros." but, being optional, the button is **not** disabled: the conta is saved without payee (a change from today, where it blocked) |
| Loading the partner (edit) | `Skeleton` in the field |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo." |

**Duplicate warning [Q3 default].** Not applied to a conta without payee: no "conta parecida" notice.

## 3. Where "Sem favorecido" appears (AC-4)

| Place | How |
|---|---|
| `titles.md`, "Conta" column / phone row second line | "{descrição}" then "Sem favorecido · {categoria}" (the muted word, then the category as today) |
| `title.md`, "A conta", row "Pagar a" | value "Sem favorecido" in muted text, no link |
| `title.md`, "Como pagar" | **not drawn** for a conta without payee (there is no partner to hold an account); nothing replaces it, so there is no empty block |
| `title.md`, edit button | "Editar" leads to the form where the payee can be set |
| `settlement-dialog.md` | the header line "Conta: {descrição} · Sem favorecido"; the dialog works as for any conta (AC-6) |
| Settlement receipt / baixa line (in "Baixas") | "Pago a: Sem favorecido" |
| Account statement (extrato) and "Lançamentos" | the partner column shows "Sem favorecido" |
| Category report, cash-flow, dashboard cards | the name "Sem favorecido" muted wherever a partner name would show; reports that **group by partner** list it as a single last line, after the others, regardless of the order **[Q2 default]** |
| Reverting a baixa | same dialog as any conta (AC-6) |

Screen reader: the muted text is plain text, read as is ("Sem favorecido").

## 4. Filters (AC-5)

The "Parceiro" filter of `titles.md`, the reports and the export keeps `PartnerCombobox` with "Todos os parceiros" as first option. There is **no** "Sem favorecido" option (the PO did not ask for it; a payee-less conta shows with the filter off). With a partner chosen, payee-less contas are left out, and a muted line under the filter says it: "Contas sem favorecido não aparecem quando você escolhe um parceiro." It is a `FieldDescription` tied by `aria-describedby` to the combobox inside the filter popover; on phones it is the same line in the "Filtros" sheet. The active chip reads "Parceiro: {nome}" as today. Q-D5: does the PO want a "Sem favorecido" option in the filter later? It would cost one more option and one API parameter.

An empty result with the filter on uses the existing text; if the clerk is looking for a payee-less conta they can clear the filter.

## 5. Accessibility and phone

- All additions are text; no state is color only.
- 360 px: the combobox opens as the bottom sheet of 6.12; the clear action is a 44 px option at the end of the list; the placeholder fits in one line.
- Focus after clearing returns to the field; a polite status says "Favorecido removido."

## 6. Open points

- **Q-D5** a "Sem favorecido" filter option (section 4).
- Confirm with the backend the rule on **setting** a payee on a manual conta with baixa (section 2, Q1 default).
