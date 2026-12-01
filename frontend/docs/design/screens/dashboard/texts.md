# #80 Dashboard: every pt-BR text

One table of the texts the member reads on the home, the cards, the editor, and the suggestions. **Source** says where the text already exists: **user** = given by the user's decisions of 2026-11-26 (use exactly), **spec** = in `custom-dashboard.md`, **adr** = in ADR 0030 or its OpenAPI fragment (provisional there: "the Designer finalizes"), **system** = existing standard string, **new** = written by the designer and **needs the user's approval** (marked "approve"). Under the policy of `docs/ops/delivery-and-resources.md` §4 the PO approves the texts of secondary screens: the editor, the formula builder and the suggestions are marked "approved (PO, 2026-12-01)" (`docs/product/reviews/2026-12-01-text-approvals.md`, section 1); the home and the card are main screens, approved by the user on 2026-12-01 with the PO's changes H-21, H-22, C-10, C-11 and C-12 (same file, section 4; `docs/delivery/decisions.md`) and marked "approved (user, 2026-12-01)". The voice follows `voice-tone.md`: short, direct, the business's words, a period at the end of sentences, no exclamation marks.

## The home

| Where | Text | Source |
|---|---|---|
| Menu entry | Resumo | system |
| `h1` | Resumo | system |
| Section | Avisos | spec (rename of "Precisa de atenção") |
| Section | Meu painel | spec |
| Count | 5 de 24 cards | approved (user, 2026-12-01) |
| Refresh time | Atualizado às 14:32 | system / spec |
| Button | Atualizar · pending: Atualizando… | system |
| Button | Adicionar card | spec |
| ⋯ menu name | Mais ações do painel | approved (user, 2026-12-01) |
| Menu items | Organizar cards · Limpar painel | approved (user, 2026-12-01) |
| At the limit | O painel tem o máximo de 24 cards. Remova um para adicionar outro. | approved (user, 2026-12-01) |
| Empty title | Seu painel está vazio | approved (user, 2026-12-01) |
| Empty sentence | Monte seu painel com os números que você acompanha. | spec |
| Empty buttons | Começar com sugestões · Adicionar card | spec |
| Empty help | As sugestões seguem o que a sua companhia usa e o que você pode ver. Você muda ou remove qualquer uma depois. | approved (user, 2026-12-01) |
| No data to read: title | Você ainda não pode ver dados no painel | approved (user, 2026-12-01) |
| No data to read: text | Peça a um dono da companhia para liberar o acesso. | system (6.7) |
| Layout failed | Não foi possível carregar o seu painel. | approved (user, 2026-12-01) |
| Catalog failed | Não foi possível carregar os dados do painel. | approved (user, 2026-12-01) |
| All values failed | Não foi possível calcular os números do painel. | approved (user, 2026-12-01) |
| Retry | Tentar de novo | system |
| Busy | O painel está ocupado. Tente de novo em instantes. | adr / user |
| Refresh failed (toast) | Não foi possível atualizar o painel. | approved (user, 2026-12-01) |
| Too heavy (422 `cards`) | O painel tem dados demais para calcular de uma vez. Remova alguns cards. | user |
| Card menu name | Ações do card {título} | approved (user, 2026-12-01) |
| Card menu items | Editar · Remover | approved (user, 2026-12-01) |
| Remove dialog title | Remover o card {título}? | system pattern |
| Remove dialog body | Ele sai do seu painel. Os outros cards e os avisos não mudam. Esta ação não pode ser desfeita. | approved (user, 2026-12-01) |
| Remove toast | Card removido. | system pattern |
| Clear dialog title | Limpar o painel? | approved (user, 2026-12-01) |
| Clear dialog body | Todos os {n} cards saem do seu painel. Os avisos de cima não mudam. Esta ação não pode ser desfeita. · with 1 card: O card sai do seu painel. Os avisos de cima não mudam. Esta ação não pode ser desfeita. | approved (user, 2026-12-01) |
| Clear button · pending · toast | Limpar painel · Limpando… · Painel limpo. | approved (user, 2026-12-01) |
| Organize help | Use Subir e Descer para mudar a ordem. | approved (user, 2026-12-01) |
| Organize buttons | Salvar ordem · Cancelar | approved (user, 2026-12-01) |
| Organize order buttons | Subir o card {título} · Descer o card {título} | system pattern (6.21) |
| Organize status | {título} movido para a posição 2 de 5. | system pattern |
| Organize discard | Descartar a nova ordem? · A ordem dos cards volta a ser a de antes. · Voltar · Descartar | approved (user, 2026-12-01) |
| Organize toast | Ordem salva. | approved (user, 2026-12-01) |
| Conflict title | O painel foi alterado em outra tela | approved (user, 2026-12-01) |
| Conflict body | Recarregue para ver a versão atual. | approved (user, 2026-12-01) |
| Conflict, reorder line | A nova ordem não foi salva. | approved (user, 2026-12-01) |
| Conflict button | Recarregar painel | approved (user, 2026-12-01) |
| Refreshed (status) | Painel atualizado às 14:32. | approved (user, 2026-12-01) |

## A card

| State | Text | Source |
|---|---|---|
| `no_permission`, one measure | Sem permissão para ver este dado. | spec (AC-16) |
| `no_permission`, formula | Sem permissão para ver um dos dados deste card. | spec (AC-14) |
| `no_permission`, second line | Peça a um dono da companhia para liberar o acesso. | approved (user, 2026-12-01) |
| `unavailable` | Este dado não está disponível agora. | approved (user, 2026-12-01) |
| `unavailable`, second line, `not_found` | Produto ou safra não encontrado. | adr (D3, D4) |
| `unavailable`, second line, `no_board_price` | Falta a lousa de {produto}. · Falta a lousa deste produto. (without `product:read`) | adr (D3) / approved (user, 2026-12-01) ("deste produto") |
| `unavailable`, second line, `not_served` | Este dado não é usado pela sua companhia. Troque o número do card ou remova-o. | approved (user, 2026-12-01) |
| `unavailable`, second line, no `reason` | O produto ou a safra pode ter sido removido, ou falta a lousa do produto. Edite o card. | approved (user, 2026-12-01) (fallback only) |
| Format "Porcentagem" refused | Use porcentagem só em uma divisão entre valores da mesma unidade. | approved (user, 2026-12-01) (ADR 0030 D2 leaves the text to the designer) |
| `unavailable` button | Editar card | approved (user, 2026-12-01) |
| `no_current_harvest` | Nenhuma safra em andamento | user |
| `no_current_harvest`, second line | Quando uma safra começar, o valor aparece aqui. | approved (user, 2026-12-01) |
| `failed` | Não foi possível calcular. | spec (AC-6) |
| `failed` button · pending | Tentar de novo · Tentando… | system |
| `division_by_zero` | — and "Divisão por zero." | spec (AC-12) |
| `too_large` | Valor grande demais para mostrar. | adr |
| Value too large for the browser | Valor muito grande | system (7.12) |
| Units warning | Atenção: este card combina unidades diferentes (R$ e sc). | spec (AC-11) |
| Current harvest (one) | Safra atual: Soja 2026/27 | spec (AC-8) |
| Current harvests (formula) | Safras usadas: Soja 2026/27 · Milho safrinha 2027 | adr (D3) / approved (user, 2026-12-01) |
| Fixed harvest | Safra: Soja 2025/26 | approved (user, 2026-12-01) |
| Account filter | Todas as contas e caixas · Conta: {nome} | approved (user, 2026-12-01) |
| Due filter | Todos os vencimentos · Vencimento até 31/12/2026 | approved (user, 2026-12-01) |
| Owner filter | Estoque da companhia · Estoque de terceiros | approved (user, 2026-12-01) |
| Unit filter | Em quilos · Em toneladas | approved (user, 2026-12-01) |
| Capacity filter | Total em reais · Capacidade de {produto}, em sacas | approved (user, 2026-12-01) |
| Titles (suggestions) | {medida} · {produto} (e.g. "Estoque · Soja") | spec / user |

## The editor

| Where | Text | Source |
|---|---|---|
| Page title | Novo card · Editar card | approved (PO, 2026-12-01) |
| Description (new) | Escolha o que o card mostra. Você vê o resultado ao lado enquanto monta. | approved (PO, 2026-12-01) |
| Description (edit) | Mude o que o card mostra ou como ele aparece. | approved (PO, 2026-12-01) |
| Title field | Título · 21/60 | approved (PO, 2026-12-01) |
| Title help | Os títulos dos cards entram na exportação dos dados da companhia. | approved (PO, 2026-12-01) (the note the user asked for) |
| Title errors | Informe o título do card. · O título pode ter até 60 caracteres. | approved (PO, 2026-12-01) |
| Suggested title link | Usar o título sugerido | approved (PO, 2026-12-01) |
| Block | O que mostrar | approved (PO, 2026-12-01) |
| Size | Tamanho · Pequeno (1 de 3 colunas) · Médio (2 de 3 colunas) · Largo (a linha toda) | approved (PO, 2026-12-01) |
| Size phone hint | No celular, todos os cards ocupam a linha toda. | approved (PO, 2026-12-01) |
| Appearance fieldset | Aparência | approved (PO, 2026-12-01) |
| Format | Formato · Automático (pela unidade) · Número · Número inteiro · Porcentagem | approved (PO, 2026-12-01) |
| Percent help | Mostra 0,25 como 25,00 %. Use em contas que dividem uma coisa por outra da mesma unidade. | approved (PO, 2026-12-01) |
| Preview heading | Prévia | approved (PO, 2026-12-01) |
| Preview region name | Prévia do card | approved (PO, 2026-12-01) |
| Preview time | Calculado às {HH:MM} | approved (PO, 2026-12-01) |
| Preview waiting | Preencha o que falta para ver o resultado. | approved (PO, 2026-12-01) |
| Preview announce | Prévia: R$ 182.340,55 | approved (PO, 2026-12-01) |
| Save · pending · toast | Salvar card · Salvando… · Card salvo. | system pattern |
| Dirty summary | Há alterações não salvas | approved (PO, 2026-12-01) |
| Discard dialog | Descartar as alterações? · O que você mudou neste card não será salvo. · Continuar editando · Descartar | approved (PO, 2026-12-01) |
| Invalid fields (status) | Corrija os campos marcados. | system |
| Save failed (toast) | Não foi possível salvar o card. Tente de novo. | approved (PO, 2026-12-01) |
| Not found | Card não encontrado · Ele pode ter sido removido. Volte ao painel e tente de novo. · Voltar ao painel | system pattern (6.7) |
| Editor conflict | O painel mudou em outra tela. O que você digitou foi mantido: confira e salve de novo. | approved (PO, 2026-12-01) |
| Card removed elsewhere | Este card foi removido em outra tela. Ao salvar, ele volta ao fim do painel. | approved (PO, 2026-12-01) |
| Gone product / harvest | Este produto não existe mais. Escolha outro. · Esta safra não existe mais. Escolha outra. | approved (PO, 2026-12-01) |

## The formula builder

| Where | Text | Source |
|---|---|---|
| Term types | Número do sistema · Valor fixo · Grupo entre parênteses | approved (PO, 2026-12-01) |
| Measure trigger | Escolha o número | approved (PO, 2026-12-01) |
| Measure required | Escolha o número que o card mostra. | approved (PO, 2026-12-01) |
| Groups | Dinheiro · Estoque · Contratos · Posição da safra · Recebimento e lousa | approved (PO, 2026-12-01) |
| Combine menu | Combinar com… · Outro número do sistema · Valor fixo · Grupo entre parênteses | approved (PO, 2026-12-01) |
| Operations | + mais · − menos · × vezes · ÷ dividido por | approved (PO, 2026-12-01) |
| Readout | Como a conta é lida | approved (PO, 2026-12-01) |
| Counter | 3 de 12 números · A conta chegou ao máximo de 12 números. | approved (PO, 2026-12-01) |
| Group limit | A conta chegou ao máximo de níveis de grupo. | approved (PO, 2026-12-01) |
| Row buttons | Subir o número 2 · Descer o número 2 · Remover o número 2 | system pattern |
| Row status | Número 2 movido para a posição 1 de 3. | system pattern |
| Account | Conta bancária ou caixa · Todas as contas e caixas | approved (PO, 2026-12-01) |
| Due until | Vencimento até · Deixe em branco para somar tudo que está em aberto. | approved (PO, 2026-12-01) |
| Product | Produto · Escolha o produto. | system / approved (PO, 2026-12-01) |
| Capacity product | Produto (opcional) · Sem produto, mostra o total em reais. Com produto, mostra as sacas. | approved (PO, 2026-12-01) |
| Harvest | Safra · Safra atual · Muda sozinha quando a safra seguinte começa. · Escolha a safra. | approved (PO, 2026-12-01) |
| Type | Tipo da safra · Todas as safras em andamento · 1ª safra (verão) · 2ª safra (safrinha) · 3ª safra (inverno) · Sem tipo | spec / approved (PO, 2026-12-01) |
| Type, today | Hoje: Soja 2026/27. · Hoje: nenhuma safra em andamento. | approved (PO, 2026-12-01) |
| Type required | Escolha o tipo de safra para {produto}. | user |
| "Sem tipo" help | Para a safra cadastrada sem tipo. O card continua lendo essa safra mesmo quando começar outra do mesmo produto. | approved (PO, 2026-12-01) |
| Owner | De quem é o estoque · Da companhia · De terceiros | approved (PO, 2026-12-01) |
| Unit | Unidade · Sacas (sc) · Quilos (kg) · Toneladas (t) | approved (PO, 2026-12-01) |
| Non-grain unit | Em {unit_label}. | approved (PO, 2026-12-01) |
| No filters | Sem filtros. | approved (PO, 2026-12-01) |
| No product permission | Você não tem permissão para escolher produtos. | approved (PO, 2026-12-01) |
| Stored measure, no permission | Você não pode ver este dado agora. | approved (PO, 2026-12-01) |
| Fixed number | Valor fixo · Por exemplo 0,10 para dez por cento, ou 2 para dobrar. | approved (PO, 2026-12-01) |
| Fixed number errors | Informe o valor fixo. · Digite um número, por exemplo 0,10. · Use até 13 dígitos antes da vírgula e até 6 depois. | approved (PO, 2026-12-01) |
| Incomplete | Fórmula incompleta: falta um número depois de ×. · Fórmula incompleta: o grupo está vazio. | spec (shape) / approved (PO, 2026-12-01) |
| Limits | A conta tem números demais. O máximo é 12. · A conta tem grupos demais dentro de grupos. · Não dá para somar mais de 8 números de uma vez. Use um grupo. | approved (PO, 2026-12-01) (the API's example "A conta tem números demais." is provisional; the "5 níveis" was dropped because the limit is the tree's depth, not a count of groups) |
| No harvest on this product (API 422 backup) | Este produto não tem safra. | adr (D3) |

## The suggestions

| Where | Text | Source |
|---|---|---|
| Pending | Montando seu painel… | approved (PO, 2026-12-01) |
| Done (toast) | {n} cards adicionados. · 1 card adicionado. | approved (PO, 2026-12-01) |
| Not all fit | Nem todas as sugestões couberam: o painel tem limite de cards e de dados. Remova alguns cards para adicionar outros. | approved (PO, 2026-12-01) (the notice the spec leaves to the designer; changed in the reconciliation: `truncated` also covers the 48-read cap, so no "24") |
| Dismiss | Entendi | approved (PO, 2026-12-01) |
| Nothing | Não há sugestões para o que você pode ver agora. Use “Adicionar card” para montar o seu painel. | approved (PO, 2026-12-01) |
| Not empty (toast) | Seu painel já tem cards. | approved (PO, 2026-12-01) |
| Failed (toast) | Não foi possível montar o painel. Tente de novo. | approved (PO, 2026-12-01) |

## New or changed in the reconciliation with ADR 0030 Delta 3 (numbered for approval)

| # | Where | Text |
|---|---|---|
| D1 | Card `unavailable`, `not_served` | Este dado não é usado pela sua companhia. Troque o número do card ou remova-o. |
| D2 | Card `unavailable`, `no_board_price` without `product:read` | Falta a lousa deste produto. |
| D3 | Editor, format "Porcentagem" refused (field error and the option's description) | Use porcentagem só em uma divisão entre valores da mesma unidade. (approved (PO, 2026-12-01)) |
| D4 | Formula limit (changed: "O máximo é 5 níveis." removed) | A conta tem grupos demais dentro de grupos. (approved (PO, 2026-12-01)) |
| D5 | Suggestions, not all fit (changed: "até 24 cards" removed) | Nem todas as sugestões couberam: o painel tem limite de cards e de dados. Remova alguns cards para adicionar outros. (approved (PO, 2026-12-01)) |

The home and card rows (the main screens) were approved by the user on 2026-12-01 with the PO's changes H-21, H-22, C-10, C-11 and C-12.

## Texts the user gave (do not change)

"Nenhuma safra em andamento" · "Escolha o tipo de safra para {produto}." · "O painel tem dados demais para calcular de uma vez. Remova alguns cards." · "{medida} · {produto}" · "Sem tipo" · "Avisos" · "Meu painel" · the card states' base texts above (AC-11, AC-12, AC-14, AC-16, AC-6).
