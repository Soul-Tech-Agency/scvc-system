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
- **Motion:** reduced motion turns off pulse, slide, and fade; nothing blinks; nothing moves on its own. The progress bar of an upload moves only by width; no other animation.
- **Names and abbreviations:** "sc" in tables has `title`/`abbr` "saca de 60 kg" the first time it appears on a page.
- **Redundant entry and help:** a value the user already gave in the same flow is not asked again (the contact between sign-up and the code step); help (support, explanations) sits in the same place on every screen.
- **Step forms (6.20):** the step is a `section` named by its `h2`; each change of step is announced politely ("Etapa 2 de 4: Produto") and moves focus (the first control with a mouse or a keyboard, the `h2` on a touch screen); a step never changes on its own; the state of a step is never color alone; nothing moves between steps. The names are in the table below.

---

### Accessible names and small texts of the shared controls

Texts the shared components carry that are not on any screen's layout: accessible names, hidden descriptions, and short messages. They are confirmed here, so the components do not invent them. A visible word is always part of the accessible name (WCAG 2.5.3), compared without case.

| Control | Text | Rule |
|---|---|---|
| `DateInput`, the icon button of the calendar | "Abrir calendário" | `aria-label`, and the `Tooltip` on desktop |
| `PagePreview` (#87) | the image: "Prévia da página do modelo {nome}, em branco" (builder), "Prévia da ficha com o que você preencheu" (fill); zoom `ToggleGroup`: "Zoom da página: ajustar à largura", "Zoom da página: 100%", "Zoom da página: 150%"; "Ampliar a página"; "Atualizar a prévia" | the page is an `img`, not a tab stop; the overlays are `aria-hidden` and `tabindex="-1"`; the same information is always in text (the block list, the form) |
| The form builder's repeated controls (#87) | "Subir o bloco {n}: {nome}", "Descer o bloco {n}: {nome}", "Ações do bloco {n}: {nome}", "Remover o bloco {nome}", "Renomear modelo", "Mais ações do modelo"; "Subir a opção {n}", "Descer a opção {n}", "Remover a opção {n}" (the same for "coluna" and "linha de assinatura"); "Bloco {n} movido para a posição {m} de {total}." | `Alt+↑` and `Alt+↓` move a block from its select button; no single-character shortcut (2.1.4); there is no dragging |
| The fill page's repeated controls (#87) | "{coluna}, linha {n}" for a cell of the table; "Alterar {coluna} da linha {n}"; "Limpar a escolha de {rótulo}"; "Calculado: {coluna}, linha {n}"; "Unidade" for the unit select | the visible word starts the name (2.5.3); a required field adds the word "obrigatório" to its label, never an asterisk |
| `ImageFileField` thumbnails (#87) | "Logotipo enviado em {data}, {largura} por {altura} pixels"; the company's box: role `img`, name "Logotipo da companhia", description "{largura} por {altura} pixels" | the system never sees what the picture shows, and file names are not kept |
| `QuantityInput`, the unit `Select` | "Unidade" | `aria-label` of the trigger, which shows the unit ("sc", "kg", "L", "un"; in the decimal mode of a purchase request, the unit's name; for a dose, "ml", "L", "g", "kg"); the visible suffix and the field's label give the rest of the context |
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
| The menu of an account of a partner (`payment-accounts.md`) | "Ações da conta para pagamento {resumo}" | `{resumo}`: "PIX (celular)", "Conta bancária 001, agência 0101", "Boleto"..., with " de {titular}" when someone else receives, and unique in the partner's list (", cadastrada em {data às hora}", then " ({n} de {total})" when still equal); never the key or the account number |
| The order and removal buttons of a quality item (6.21), and of every list of rows that can be reordered | "Subir o item {n}", "Descer o item {n}", "Remover o item {n}"; hidden status "Item {n} movido para a posição {m} de {total}." The checklist of a routine uses the same words; the cost categories of the drying cost name the row ("Subir a categoria Energia", "Descer a categoria Energia", "Remover a categoria Energia"; "Energia movida para a posição 1 de 4."); the products of an application have "Remover o item {n}" and "Item {n} adicionado." / "Item {n} removido. 1 item." ("{k} itens.") | the buttons are icon-only: the `aria-label` is the name and a `Tooltip` shows it on desktop |
| The fields of a quality item (6.21) | hidden labels "Nome do item {n}", "Tipo de limite do item {n}", "Limite do item {n}", "Unidade do item {n}", "Permitido no item {n}", "Texto do item {n}" | a visible label above the first row; the rows keep hidden ones that name the row |
| "Adicionar do laudo" of a quality standard (6.21) | the button's visible words; the popover or sheet is named "Adicionar do laudo" with the hidden description "Marque os itens do laudo que o padrão exige."; each suggestion is a checkbox named by the item ("Umidade"), a used one adds "Já está no padrão" and is disabled; the confirm button "Adicionar {n} itens"; hidden status "{n} itens adicionados." | the count of ticked items is in the button, so it is read when it changes |
| The checkboxes of a purchase's taxes (`WithholdingTaxesField`) | "{nome} · {percentual}%", with the line about the producer's default tied by `aria-describedby` | the percentage is part of the name; the sum of the rates is announced only as an error |
| The status of a withheld tax or a commission in a list | the word of the badge ("Retido", "Revertido", "Ganha", "Aguardando preço"…), with the explanation in `title` and, for Revertido and Revertida, also in the line under the table | never color alone |
| The `SectionNav` of a partner | `nav` named "Páginas do parceiro"; the current link has `aria-current="page"` | each page has its own `h1` and `<title>` |
| The other `SectionNav`s | `nav` named "Páginas de tarefas" and "Páginas de rotinas" (tasks), "Tipos de compra" (the items "Grão (produtores)" and "Pedidos de compra"), "Páginas de talhões e propriedades", "Páginas de secadores e silos", and "Pagamentos a funcionários" | each page has its own `h1` and `<title>`; the highlighted tab of Compras is semibold and has its icon, which the name does not repeat |
| The month navigators (`MonthNav` of the time sheet; the month control of the tasks summary) | "Mês anterior", "Próximo mês"; a polite status with the month and, where there are totals, them ("Outubro de 2026: 18 dias, 142h30." in the time sheet; "Outubro de 2026" in the summary) | a disabled button keeps its name |
| The day navigators (`DayNav` of `/ponto`; the date control of the daily report) | "Dia anterior", "Próximo dia"; the report's control is labelled "Dia do relatório"; polite "Ponto de 17/10/2026: 3 funcionários" and "Relatório de 16/10/2026" | |
| `MonthInput` | the button "Abrir os meses"; the year arrows "Ano anterior", "Próximo ano" | |
| `DaysInput` steppers | "Menos meio dia", "Mais meio dia"; a polite status "4,5 dias" | the field keeps its label "Dias pagos" |
| The chips of `MemberCombobox` | "Remover {nome}" | |
| `NameInput` | `combobox`; the count "1 sugestão" · "{n} sugestões" | the list never takes the focus from the input |
| The unit select of `AreaInput` | hidden label "Unidade da área"; each option "alq. paulista" with the second line "alqueire paulista, o alqueirinho (2,42 ha)" | the visible symbol is part of the name; the change is announced politely ("Unidade da área: hectare. Agora são 100,00 ha.") |
| The echo line of an area or a dose | "= 242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro" · "= 100 ml por alq. paulista" | plain text tied by `aria-describedby`; polite, at most once a second |
| `PlantingPicker` | the fields "Safra" and "Talhão"; polite "Talhão limpo: a safra mudou." | |
| The situation of an observation (`observation-form.md`) | a `fieldset` "Situação"; options named by the word; a polite explanation under the chosen one | selection is border, tint, and `Check`: never color alone |
| The weekday chips (`routine-form.md`) | a `fieldset` "Dias da semana"; each chip named by the whole day ("Segunda-feira") | |
| **Tasks** (`screens/tasks/`): the action button of a task card | visible "Iniciar" / "Concluir"; name "Iniciar a tarefa nº 1: Trocar lâmpada da moega" | the visible word starts the name |
| The sector row's button of the round | visible "Registrar observação"; name "Registrar observação em Galinheiro" | |
| The checklist of a run | `fieldset` "Marque o que você fez"; "2 de 3 marcados" polite | |
| The three buttons of the photos (`attachments.md`) | "Tirar foto", "Gravar vídeo", "Escolher da galeria" (phones); "Escolher arquivos" (desktop); the `fieldset` "Adicionar fotos e vídeos" | each is the visible label of its input |
| A file row | "Remover a foto 2 da lista", "Reenviar a foto 2"; polite statuses "Foto 2 enviada.", "Foto 2 não enviada.", "{n} de {total} arquivos enviados.", "Todos os arquivos foram enviados." | never one announcement per percent |
| A thumbnail | "Abrir foto 2 de 3" · "Abrir vídeo 1 de 1"; its menu "Ações da foto 2" | the observation's text is the text alternative of its media |
| The viewer | `dialog` titled "Foto 2 de 3 · 17/10/2026"; buttons "Foto anterior", "Próxima foto", "Fechar", "Tocar vídeo", "Baixar vídeo" | arrows move between files |
| **Staff** (`screens/staff/`): the punch button | "Registrar ponto"; described by the line "O próximo ponto será uma Saída." | the success `Alert` is `role="status"` and the failure `role="alert"`; focus stays on the button |
| A punch row | "Entrada às 07:58" | the role is a word, never only an icon |
| A day item of Meu ponto | "16 de outubro, quinta-feira, 8h04 trabalhadas, ajustado" | date, hours, marks |
| The buttons of the day's punches | "Alterar a marcação das 07:58", "Desconsiderar a marcação das 07:58" | the visible word starts the name |
| The group of diaristas of `/ponto` | "Mostrar os diaristas sem marcação neste dia (2)" | `aria-expanded` |
| The disclosure of an employee in the summary of payments | "Mostrar os tipos de José da Silva", "Ocultar os tipos de José da Silva" | `aria-expanded` |
| "Copiar endereço" (`employee-access-dialog.md`) | "Copiar endereço de cadastro", then "Copiado endereço de cadastro"; polite "Endereço copiado." | as 6.3 |
| The month block of an employee's page | an `Alert` `role="status"` whose title has the hidden prefix "Situação: "; buttons "Imprimir folha de outubro de 2026", "Fechar o mês de outubro de 2026", "Reabrir o mês de outubro de 2026" | |
| The sheet to print (6.23) | a `table` with the hidden caption "Marcações de José da Silva em outubro de 2026"; marks are words | the asterisk is explained by the legend |
| The channel group of the sign-up | polite "Campos do canal do código mostrados" and "Campos do canal do código ocultos" | 6.3's rule for fields that appear |
| **Procurement** (`screens/procurement/`): the menu of a request in the list | "Ações do pedido 012/2026" | `MoreHorizontal` button |
| The link to a request | name "Pedido 012/2026" (hidden prefix "Pedido ") | a list of links is not a list of bare numbers |
| The menu of the request's page; the menu of a quote | "Mais ações do pedido 012/2026"; "Ações da cotação {loja}" | |
| The row buttons of the quotes | "Marcar compra na {loja}", "Escolher a {loja}" | the visible word starts the name |
| The prices of a quote | "Preço do produto, por saco", "Preço da mão de obra, por saco" | the addon "por saco" is part of the name |
| The change of the cheapest store | polite "Menor preço: Loja B." · "Menor preço: Loja A e Loja B." | said only with two quotes or more |
| The filter "Solicitado por" | search label "Buscar quem pediu"; the count "1 nome" · "{n} nomes" | |
| The product that fills the item | polite "Item preenchido com o nome do produto." | |
| The wait for an expense | polite "Despesa lançada: Pago R$ 400,00." | at most once; the poll follows 6.13 |
| A form opened with `?pedido=` | notice `role="status"` "Despesa do pedido 012/2026" | on every step |
| The attention strip of the list of requests | `role="status"`, title "Pedidos que precisam de você" | as 6.16 |
| **Harvest** (`screens/finance/`): the operators of "A conta" (receiving capacity) | hidden words "Soma:" and "Subtrai:" at the start of the label; the "+" and "−" are `aria-hidden` | the table reads as an account |
| The alarm of the receiving capacity (6.25) | `role="alert"`, an `h2` "SEM CAIXA — NÃO RECEBA"; hidden polite statuses "Atenção: agora a capacidade está abaixo de zero. SEM CAIXA — NÃO RECEBA." · "A capacidade voltou a ser positiva." · "O painel não conseguiu atualizar. Os números são de 14:32." | announced once per change, never every minute |
| The time of a live figure | "Atualizado às 14:32" in plain text | not a live region |
| The button of a live read | visible "Atualizar"; pending "Atualizando…" | |
| The sacas rows of the capacity | "Soja: 4.683,33 sacas, 281.000 quilos, pela lousa de 120 reais por saca" | spoken as words; the line "(não some as linhas)" is part of the heading of the group |
| A loads checkbox (closing form) | "Incluir o ticket 1201"; header "Incluir todas as cargas de Soja" (state `mixed`) | polite "Sobra de Soja: 250,00 sc." at most once per second |
| A link that opens another tab | hidden words "abre em outra aba" | |
| The sócios list (settings) | each remove button "Remover o sócio {nome}"; polite "{nome} saiu da lista. Falta salvar." · "{nome} entrou na lista. Falta salvar." | focus goes to the next row's button, else to the combobox |
| The three save buttons of the settings | visible "Salvar", names "Salvar retirada", "Salvar sócios", "Salvar prazos" | the visible word starts the name |
| The reopening of a closing | the menu "Mais ações do fechamento"; the disabled item keeps "Espere o estoque responder." as text; polite "Fechamento reaberto. Você pode fechar a safra de novo." | |
| The status of a wait that settles (a sobra of a closing, an application, a ticket, 6.13) | the badge word ("Lançada no estoque") and a hidden polite status when it settles ("Sobra de Soja: lançada no estoque.", "Situação da aplicação: Lançada no estoque."); the status block of an application has an `h2` read as "Situação: Lançada no estoque" | never color alone |
| **Farming and drying** (`screens/farming/`, `screens/drying/`): the fields of a product of an application | hidden labels "Produto do item 2", "Dose do item 2", "Unidade da dose do item 2", "Quantidade usada do item 2" | as the quality items (6.21) |
| The cancel button of an application | visible "Cancelar aplicação"; the dialog's dismiss "Voltar" | the dismiss is not "Cancelar" (6.5) |
| The switch "É umidade" | role `switch`, name "É umidade: {desconto} (código {código})" with the word "Sim" or "Não" beside it | the word is the second signal |
| `ReadingTimeSelect` | label "Hora"; options "08:00", "00:30, 16/03"; a disabled option keeps its reason in its text ("Já tem leitura", "Ainda não chegou") | typed-ahead by the hour |
| A value of a reading | hidden label with the unit: "Umidade de entrada, em porcentagem"; "Temperatura 1, em graus Celsius"; the group "Valores da leitura" | the unit is in the name (7.14) |
| A row of the sheet without a reading | the time, "Sem leitura" (one cell across the values), the button "Adicionar leitura das 07:30"; a slot not yet arrived reads "08:30, ainda não chegou" | the button's visible word starts its name |
| The "Ver contas" menu of a category (drying cost) | visible "Ver contas"; name "Ver contas de Energia" | |

---
