# Accessibility, and the accessible names of the shared controls (section 10 and a part of section 11)

## 10. Accessibility

WCAG 2.2 AA is the floor of every screen. Playwright runs `@axe-core/playwright` on each one.

- **Structure:** `<html lang="pt-BR">`; landmarks `header`, `nav` (sidebar, `aria-label` "Menu principal"), `main` (`id="conteudo"`); a skip link "Ir para o conteúdo" as the first focusable element, visible on focus; one `h1` per page and no skipped heading levels; a unique `<title>`.
- **Labels:** every control has a visible label tied to it (`FieldLabel htmlFor`); icon-only buttons have `aria-label` and a tooltip; placeholders never replace labels.
- **Keyboard:** everything works with the keyboard; the tab order follows the reading order; there are no keyboard traps; `Esc` closes layers and returns focus to the opener; menus use arrow keys (Radix). No single-character shortcuts (WCAG 2.1.4); the only shortcut is `Ctrl/Cmd+B` for the sidebar.
- **Focus:** always visible: a 2 px `ring` with a 2 px offset (`focus-visible:ring-2 ring-ring ring-offset-2 ring-offset-background`); never `outline-none` without a replacement. Focus is not hidden under sticky bars (`scroll-margin` on controls equal to the bar's height).
- **Targets:** 44 px on phones; 24 px at least everywhere; space between adjacent targets.
- **Color:** contrast per 2.1; status, required, errors, selected, and active states always have a second signal (icon, text, weight, shape). Charts have labels or patterns in addition to color.
- **Text:** works at 200% zoom and at 320 px wide without horizontal scrolling (except wide tables in their own scroll container); line height and spacing survive the user's overrides; no text in images; line length at most about 65 characters in prose.
- **Errors and status:** a field error is announced with the field (`aria-describedby` to the error, `aria-invalid`); a form-level error `Alert` has `role="alert"`; success toasts are polite live regions; loading regions have `aria-busy`; a counter that changes (resend countdown) updates its text every 10 seconds, not every second.
- **Tables:** real `table`, `caption` (visually hidden), `th scope="col"`; actions columns have a visually hidden header ("Ações").
- **Dialogs:** `role="dialog"` or `alertdialog` with a title and description; focus trapped and returned.
- **Authentication:** no cognitive test; pasting and autofill work in the code field (WCAG 3.3.8); the code field is labeled and its error is not color alone.
- **Motion:** reduced motion turns off pulse, slide, and fade; nothing blinks; nothing moves on its own.
- **Names and abbreviations:** "sc" in tables has `title`/`abbr` "saca de 60 kg" the first time it appears on a page.
- **Redundant entry and help:** a value the user already gave in the same flow is not asked again (the contact between sign-up and the code step); help (support, explanations) sits in the same place on every screen.
- **Step forms (6.20):** the step is a `section` named by its `h2`; each change of step is announced politely ("Etapa 2 de 4: Produto") and moves focus (the first control with a mouse or a keyboard, the `h2` on a touch screen); a step never changes on its own; the state of a step is never color alone; nothing moves between steps. The names are in the table below.

---

### Accessible names and small texts of the shared controls

Texts the shared components carry that are not on any screen's layout: accessible names, hidden descriptions, and short messages. They are confirmed here, so the components do not invent them. A visible word is always part of the accessible name (WCAG 2.5.3), compared without case.

| Control | Text | Rule |
|---|---|---|
| `DateInput`, the icon button of the calendar | "Abrir calendário" | `aria-label`, and the `Tooltip` on desktop |
| `QuantityInput`, the unit `Select` | "Unidade" | `aria-label` of the trigger, which shows the unit ("sc", "kg", "L", "un"); the visible suffix and the field's label give the rest of the context |
| The pager of a list (6.1) | "Paginação" | `aria-label` of its `nav` |
| A page number of the pager | "Página {n}" | `aria-label` of the link; the current one has `aria-current="page"` |
| Previous and next of the pager | visible "Anterior" and "Próxima"; names "Ir para a página anterior" and "Ir para a próxima página" | `aria-label`, which contains the visible word; on phones the visible text is "Anterior" and "Próxima" too |
| The ellipsis of the pager | "Mais páginas" | hidden text (`sr-only`) |
| The row checkbox of the permissions matrix (6.10) | "Marcar linha {recurso}" (for example, "Marcar linha Parceiros") | `aria-label`; the column button is "Marcar coluna {ação}" ("Marcar coluna Ver") |
| A required CEP, empty | "Informe o CEP." | the other CEP message stays "CEP inválido. Use 8 números." (incomplete; 7.8) |
| The sheet of the filters on phones (6.2) | title "Filtros"; hidden description "Escolha os filtros da lista." | the buttons are "Aplicar" and "Limpar" |
| The sheet of the period on phones (6.2) | title "Período"; hidden description "Escolha o período da lista." | the presets are the radio options of 6.2 |
| The sheet of a picker on phones (6.12) | title = the field's label ("Produto", "Parceiro", "Safra", "Município"), not the search label; hidden description "Digite para buscar e escolha uma opção." | the search field inside keeps its own label ("Buscar produto") |
| `Spinner` alone (an inline "salvando", or inside a region that loads) | "Carregando" | `role="status"` with that `aria-label`; the hidden text of a region that loads stays "Carregando…" |
| `Spinner` inside a button | no name | decorative (`aria-hidden`): the button's pending label ("Salvando…") is what is announced |
| The `nav` of a `Breadcrumb` (3.5) | "Trilha de navegação" | `aria-label` |
| An empty `HarvestSelect` (6.12) | "Nenhuma safra encontrada." | with the link "Cadastrar safra" for a member with `harvest:create` |
| A picker whose list the member may not read (6.12) | "Você não tem permissão para ver os produtos." · "…os parceiros." · "…as safras." | the finance and fiscal pickers name their own lists |
| The address block without the municipality list (`AddressFields`, `screens/party/partner-form.md`) | "Informe o município." · "Informe o código IBGE do município." | the messages of the fallback fields "Município" and "Código IBGE do município", when empty and the address is in use |
| Ending a session that was already over (`screens/auth/sessions.md`) | "Essa sessão já tinha terminado." | an info toast (6.8) |
| A name the scale left blank (7.10) | "Código {código}" | in place of the name, in `text-muted-foreground` |
| The comboboxes of the filters of the audit lists (`screens/audit/change-records.md`) | search "Buscar quem fez" · "Buscar registro" · "Buscar ação" · "Buscar resultado"; nothing found "Nada encontrado."; count "1 opção" · "{n} opções" | "Buscar" plus the filter's name in lowercase; the other local pickers use the table in 6.12 |
| The filter "Quem fez" when `quem` names someone the screen does not find | "Quem fez: Pessoa não encontrada" | never shown while the lists still load |
| The filters "Produtor", "Comprador", "Parceiro", and "Produto" of the finance lists (`screens/finance/contracts.md`, `purchases.md`, `sales.md`, `withdrawals.md`) when the URL names a record the screen does not find | "Produtor: Parceiro não encontrado" · "Comprador: Parceiro não encontrado" · "Parceiro: Parceiro não encontrado" · "Produto: Produto não encontrado" | shown only after the registry answers that the record does not exist, and only to a member who may read it; the list stays filtered by that id and "Limpar filtros" removes it; an unknown "Safra" is dropped from the URL with no message (Q106) |
| The copy button of the complete data (`screens/audit/change-record.md`) | visible "Copiar", then "Copiado" for 3 seconds; accessible name "Copiar {rótulo}" and "Copiado {rótulo}" ("Copiar Requisição") | the visible word is the start of the name (WCAG 2.5.3); the label tells which of the four identifiers it copies |
| The block "Notas fiscais" of an operation (`OperationInvoices`, `screens/fiscal/issue-invoice-dialog.md`) | menu button "Ações da nota {número}"; hidden caption "Notas fiscais desta venda" · "Notas fiscais desta compra" (grain or supplies) · "Notas fiscais deste frete"; empty line "Nenhuma nota anexada a esta compra." · "Nenhuma nota anexada a este frete."; polite status when a note settles "Situação da nota {número}: {situação}." | the words follow the kind of operation; {situação} is the word of 6.9 |
| The warning of a conta with a baixa in the estorno dialog (`SettledTitleNotice`, `screens/inventory/movement.md`) | "A conta a pagar desta compra tem baixa de R$ 10.980,00. Estorne a baixa antes, para a conta sair junto." and the link "Ver a conta a pagar" (a sale: "A conta a receber desta venda tem baixa…", "Ver a conta a receber") | without the amount the sentence ends at "tem baixa." |
| A 409 `conflict` when issuing a note | the API's message and, under it, "Tente de novo." | a sentence, not a button; the confirm button stays enabled |
| A filter chip (6.2) | "{texto} (remover filtro)" or "Remover o filtro: {texto em minúsculas}" | the visible text is part of the name |
| The period button (6.2) | hidden prefix "Período:" (or the list's `label`) | the visible text is the period alone |
| The list of steps of a form, desktop (6.20) | `nav` named "Etapas"; each item reads "{nome}, etapa {n} de {total}, {concluída \| atual \| com erro \| ainda não preenchida}" | the visible name comes first (2.5.3); the current item has `aria-current="step"`; a done step is a real button |
| The progress bar of a form, phone (6.20) | no name | `aria-hidden`: the text "Etapa {n} de {total}" says it |
| Each change of step (6.20) | "Etapa {n} de {total}: {nome da etapa}" | hidden `role="status"`, polite |
| Errors in a step, a return to a step, a change in the number of steps (6.20) | "Corrija 1 campo para continuar." · "Corrija {n} campos para continuar." · "Voltamos para a etapa {n}, {nome}: corrija o campo marcado." · "…corrija os campos marcados." · "Agora são {n} etapas." · "Agora é uma etapa só." · "Recuperamos o que você digitou. Etapa {n} de {total}: {nome}." (a draft restored) | the same hidden status; it names the fields, never their values |
| The notice of a restored draft (6.20) | `Alert` `info`, `role="status"`; "Recuperamos o que você digitou." with the time, the fields that were not kept, and the button "Começar de novo" | the button's visible words are its name; its dialog is the `simple` `ConfirmDialog` "Começar de novo?" |
| "Editar" in the review of a form (6.20) | "Editar etapa {nome}" | the visible word "Editar" starts the name |
| "Cancelar" of a step form (6.20) | no extra name | the visible word is the name; 44 px high on phones |
| The copy buttons of a payment account (7.10) | visible "Copiar" then "Copiado"; names "Copiar chave PIX", "Copiar agência", "Copiar número da conta" (copied: "Copiado chave PIX", "Copiado agência", "Copiado número da conta"); hidden status "Chave PIX copiada." · "Agência copiada." · "Número da conta copiado." | the visible word starts the name (2.5.3); the status never repeats the value |
| The menu of an account of a partner (`payment-accounts.md`) | "Ações da conta para pagamento {resumo}" | `{resumo}`: "PIX (celular)", "Conta bancária 001, agência 0101", "Boleto"... never the key |
| The order and removal buttons of a quality item (6.21) | "Subir o item {n}", "Descer o item {n}", "Remover o item {n}"; hidden status "Item {n} movido para a posição {m} de {total}." | the buttons are icon-only: the `aria-label` is the name and a `Tooltip` shows it on desktop |
| The fields of a quality item (6.21) | hidden labels "Nome do item {n}", "Tipo de limite do item {n}", "Limite do item {n}", "Unidade do item {n}", "Permitido no item {n}", "Texto do item {n}" | a visible label above the first row; the rows keep hidden ones that name the row |
| "Adicionar do laudo" of a quality standard (6.21) | the button's visible words; the popover or sheet is named "Adicionar do laudo" with the hidden description "Marque os itens do laudo que o padrão exige."; each suggestion is a checkbox named by the item ("Umidade"), a used one adds "Já está no padrão" and is disabled; the confirm button "Adicionar {n} itens"; hidden status "{n} itens adicionados." | the count of ticked items is in the button, so it is read when it changes |
| The checkboxes of a purchase's taxes (`WithholdingTaxesField`) | "{nome} · {percentual}%", with the line about the producer's default tied by `aria-describedby` | the percentage is part of the name; the sum of the rates is announced only as an error |
| The status of a withheld tax or a commission in a list | the word of the badge ("Retido", "Revertido", "Ganha", "Aguardando preço"…), with the explanation in `title` and, for Revertido and Revertida, also in the line under the table | never color alone |
| The `SectionNav` of a partner | `nav` named "Páginas do parceiro"; the current link has `aria-current="page"` | each page has its own `h1` and `<title>` |

---
