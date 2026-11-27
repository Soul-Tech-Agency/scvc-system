# #80 Dashboard: every pt-BR text

One table of the texts the member reads on the home, the cards, the editor, and the suggestions. **Source** says where the text already exists: **user** = given by the user's decisions of 2026-11-26 (use exactly), **spec** = in `custom-dashboard.md`, **adr** = in ADR 0030 or its OpenAPI fragment (provisional there: "the Designer finalizes"), **system** = existing standard string, **new** = written by the designer and **needs the user's approval** (marked "approve"). The voice follows `voice-tone.md`: short, direct, the business's words, a period at the end of sentences, no exclamation marks.

## The home

| Where | Text | Source |
|---|---|---|
| Menu entry | Resumo | system |
| `h1` | Resumo | system |
| Section | Avisos | spec (rename of "Precisa de atenção") |
| Section | Meu painel | spec |
| Count | 5 de 24 cards | approve |
| Refresh time | Atualizado às 14:32 | system / spec |
| Button | Atualizar · pending: Atualizando… | system |
| Button | Adicionar card | spec |
| ⋯ menu name | Mais ações do painel | approve |
| Menu items | Organizar cards · Limpar painel | approve |
| At the limit | O painel tem o máximo de 24 cards. Remova um para adicionar outro. | approve |
| Empty title | Seu painel está vazio | approve |
| Empty sentence | Monte seu painel com os números que você acompanha. | spec |
| Empty buttons | Começar com sugestões · Adicionar card | spec |
| Empty help | As sugestões seguem o que a sua companhia usa e o que você pode ver. Você muda ou remove qualquer uma depois. | approve |
| No data to read: title | Você ainda não pode ver dados no painel | approve |
| No data to read: text | Peça a um dono da companhia para liberar o acesso. | system (6.7) |
| Layout failed | Não foi possível carregar o seu painel. | approve |
| Catalog failed | Não foi possível carregar os dados do painel. | approve |
| All values failed | Não foi possível calcular os números do painel. | approve |
| Retry | Tentar de novo | system |
| Busy | O painel está ocupado. Tente de novo em instantes. | adr / user |
| Refresh failed (toast) | Não foi possível atualizar o painel. | approve |
| Too heavy (422 `cards`) | O painel tem dados demais para calcular de uma vez. Remova alguns cards. | user |
| Card menu name | Ações do card {título} | approve |
| Card menu items | Editar · Remover | approve |
| Remove dialog title | Remover o card {título}? | system pattern |
| Remove dialog body | Ele sai do seu painel. Os outros cards e os avisos não mudam. Esta ação não pode ser desfeita. | approve |
| Remove toast | Card removido. | system pattern |
| Clear dialog title | Limpar o painel? | approve |
| Clear dialog body | Todos os {n} cards saem do seu painel. Os avisos de cima não mudam. Esta ação não pode ser desfeita. | approve |
| Clear button · pending · toast | Limpar painel · Limpando… · Painel limpo. | approve |
| Organize help | Use Subir e Descer para mudar a ordem. | approve |
| Organize buttons | Salvar ordem · Cancelar | approve |
| Organize order buttons | Subir o card {título} · Descer o card {título} | system pattern (6.21) |
| Organize status | {título} movido para a posição 2 de 5. | system pattern |
| Organize discard | Descartar a nova ordem? · A ordem dos cards volta a ser a de antes. · Voltar · Descartar | approve |
| Organize toast | Ordem salva. | approve |
| Conflict title | O painel foi alterado em outra tela | approve |
| Conflict body | O painel foi alterado em outra tela. Recarregue para ver a versão atual. | adr (API message) |
| Conflict, reorder line | A nova ordem não foi salva. | approve |
| Conflict button | Recarregar painel | approve |
| Refreshed (status) | Painel atualizado às 14:32. | approve |

## A card

| State | Text | Source |
|---|---|---|
| `no_permission`, one measure | Sem permissão para ver este dado. | spec (AC-16) |
| `no_permission`, formula | Sem permissão para ver um dos dados deste card. | spec (AC-14) |
| `no_permission`, second line | Peça a um dono da companhia para liberar o acesso. | approve |
| `unavailable` | Este dado não está disponível agora. | approve |
| `unavailable`, second line, `not_found` | Produto ou safra não encontrado. | adr (D3, D4) |
| `unavailable`, second line, `no_board_price` | Falta a lousa de {produto}. · Falta a lousa deste produto. (without `product:read`) | adr (D3) / approve ("deste produto") |
| `unavailable`, second line, `not_served` | Este dado não é usado pela sua companhia. Troque o número do card ou remova-o. | approve |
| `unavailable`, second line, no `reason` | O produto ou a safra pode ter sido removido, ou falta a lousa do produto. Edite o card. | approve (fallback only) |
| Format "Porcentagem" refused | Use porcentagem só em uma divisão entre valores da mesma unidade. | approve (ADR 0030 D2 leaves the text to the designer) |
| `unavailable` button | Editar card | approve |
| `no_current_harvest` | Nenhuma safra em andamento | user |
| `no_current_harvest`, second line | Quando uma safra começar, o valor aparece aqui. | approve |
| `failed` | Não foi possível calcular. | spec (AC-6) |
| `failed` button · pending | Tentar de novo · Tentando… | system |
| `division_by_zero` | — and "Divisão por zero." | spec (AC-12) |
| `too_large` | Valor grande demais para mostrar. | adr |
| Value too large for the browser | Valor muito grande | system (7.12) |
| Units warning | Atenção: este card combina unidades diferentes (R$ e sc). | spec (AC-11) |
| Current harvest (one) | Safra atual: Soja 2026/27 | spec (AC-8) |
| Current harvests (formula) | Safras usadas: Soja 2026/27 · Milho safrinha 2027 | adr (D3) / approve |
| Fixed harvest | Safra: Soja 2025/26 | approve |
| Account filter | Todas as contas · Conta: {nome} | approve |
| Due filter | Sem data limite · Vencimento até 31/12/2026 | approve |
| Owner filter | Do estoque da companhia · Estoque de terceiros | approve |
| Unit filter | Em quilos · Em toneladas | approve |
| Capacity filter | Total em reais · Capacidade de {produto}, em sacas | approve |
| Titles (suggestions) | {medida} · {produto} (e.g. "Estoque · Soja") | spec / user |

## The editor

| Where | Text | Source |
|---|---|---|
| Page title | Novo card · Editar card | approve |
| Description (new) | Escolha o que o card mostra. Você vê o resultado ao lado enquanto monta. | approve |
| Description (edit) | Mude o que o card mostra ou como ele aparece. | approve |
| Title field | Título · 21/60 | approve |
| Title help | Os títulos dos cards entram na exportação dos dados da companhia. | approve (the note the user asked for) |
| Title errors | Dê um título ao card. · O título pode ter até 60 caracteres. | approve |
| Suggested title link | Usar o título sugerido | approve |
| Block | O que mostrar | approve |
| Size | Tamanho · Pequeno (1 de 3 colunas) · Médio (2 de 3 colunas) · Largo (a linha toda) | approve |
| Size phone hint | No celular, todos os cards ocupam a linha toda. | approve |
| Format | Formato · Automático (pela unidade) · Número · Número inteiro · Porcentagem | approve |
| Percent help | Mostra 0,25 como 25,00 %. Use em contas que dividem uma coisa por outra da mesma unidade. | approve |
| Preview heading | Prévia | approve |
| Preview waiting | Preencha o que falta para ver o resultado. | approve |
| Preview announce | Prévia: R$ 182.340,55 | approve |
| Save · pending · toast | Salvar card · Salvando… · Card salvo. | system pattern |
| Dirty summary | Há alterações não salvas | approve |
| Discard dialog | Descartar as alterações? · O que você mudou neste card não será salvo. · Continuar editando · Descartar | approve |
| Invalid fields (status) | Corrija os campos marcados. | system |
| Save failed (toast) | Não foi possível salvar o card. Tente de novo. | approve |
| Not found | Card não encontrado · Ele pode ter sido removido. Volte ao painel e tente de novo. · Voltar ao painel | system pattern (6.7) |
| Editor conflict | O painel mudou em outra tela. O que você digitou foi mantido: confira e salve de novo. | approve |
| Card removed elsewhere | Este card foi removido em outra tela. Ao salvar, ele volta ao fim do painel. | approve |
| Gone product / harvest | Este produto não existe mais. Escolha outro. · Esta safra não existe mais. Escolha outra. | approve |

## The formula builder

| Where | Text | Source |
|---|---|---|
| Measure trigger | Escolha o número | approve |
| Measure required | Escolha o número que o card mostra. | approve |
| Groups | Dinheiro · Estoque · Contratos · Posição da safra · Recebimento e lousa | approve |
| Combine menu | Combinar com… · Outro número do sistema · Valor fixo · Grupo entre parênteses | approve |
| Operations | + mais · − menos · × vezes · ÷ dividido por | approve |
| Readout | Como a conta é lida | approve |
| Counter | 3 de 12 números · A conta chegou ao máximo de 12 números. | approve |
| Group limit | A conta chegou ao máximo de níveis de grupo. | approve |
| Row buttons | Subir o número 2 · Descer o número 2 · Remover o número 2 | system pattern |
| Row status | Número 2 movido para a posição 1 de 3. | system pattern |
| Account | Conta · Todas as contas | approve |
| Due until | Vencimento até · Deixe em branco para somar tudo que está em aberto. | approve |
| Product | Produto · Escolha o produto. | system / approve |
| Capacity product | Produto (opcional) · Sem produto, mostra o total em reais. Com produto, mostra as sacas. | approve |
| Harvest | Safra · Safra atual · Muda sozinha quando a safra seguinte começa. · Escolha a safra. | approve |
| Type | Tipo da safra · Todas as safras em andamento · 1ª safra (verão) · 2ª safra (safrinha) · 3ª safra · Sem tipo | spec / approve |
| Type, today | Hoje: Soja 2026/27. · Hoje: nenhuma safra em andamento. | approve |
| Type required | Escolha o tipo de safra para {produto}. | user |
| "Sem tipo" help | Para a safra cadastrada sem tipo. O card continua lendo essa safra mesmo quando começar outra do mesmo produto. | approve |
| Owner | De quem é o estoque · Da companhia · De terceiros | approve |
| Unit | Unidade · Sacas (sc) · Quilos (kg) · Toneladas (t) | approve |
| Non-grain unit | Em {unit_label}. | approve |
| No filters | Sem filtros. | approve |
| No product permission | Você não tem permissão para escolher produtos. | approve |
| Stored measure, no permission | Você não pode ver este dado agora. | approve |
| Fixed number | Valor fixo · Por exemplo 0,10 para dez por cento, ou 2 para dobrar. | approve |
| Fixed number errors | Digite o valor fixo. · Digite um número, por exemplo 0,10. · Use até 13 dígitos antes da vírgula e até 6 depois. | approve |
| Incomplete | Fórmula incompleta: falta um número depois de ×. · Fórmula incompleta: o grupo está vazio. | spec (shape) / approve |
| Limits | A conta tem números demais. O máximo é 12. · A conta tem grupos demais dentro de grupos. · Não dá para somar mais de 8 números de uma vez. Use um grupo. | approve (the API's example "A conta tem números demais." is provisional; the "5 níveis" was dropped because the limit is the tree's depth, not a count of groups) |
| No harvest on this product (API 422 backup) | Este produto não tem safra. | adr (D3) |

## The suggestions

| Where | Text | Source |
|---|---|---|
| Pending | Montando seu painel… | approve |
| Done (toast) | {n} cards adicionados. · 1 card adicionado. | approve |
| Not all fit | Nem todas as sugestões couberam: o painel tem limite de cards e de dados. Remova alguns cards para adicionar outros. | approve (the notice the spec leaves to the designer; changed in the reconciliation: `truncated` also covers the 48-read cap, so no "24") |
| Dismiss | Entendi | approve |
| Nothing | Não há sugestões para o que você pode ver agora. Use “Adicionar card” para montar o seu painel. | approve |
| Not empty (toast) | Seu painel já tem cards. | approve |
| Failed (toast) | Não foi possível montar o painel. Tente de novo. | approve |

## New or changed in the reconciliation with ADR 0030 Delta 3 (numbered for approval)

| # | Where | Text |
|---|---|---|
| D1 | Card `unavailable`, `not_served` | Este dado não é usado pela sua companhia. Troque o número do card ou remova-o. |
| D2 | Card `unavailable`, `no_board_price` without `product:read` | Falta a lousa deste produto. |
| D3 | Editor, format "Porcentagem" refused (field error and the option's description) | Use porcentagem só em uma divisão entre valores da mesma unidade. |
| D4 | Formula limit (changed: "O máximo é 5 níveis." removed) | A conta tem grupos demais dentro de grupos. |
| D5 | Suggestions, not all fit (changed: "até 24 cards" removed) | Nem todas as sugestões couberam: o painel tem limite de cards e de dados. Remova alguns cards para adicionar outros. |

Every other row marked "approve" above is still waiting for the user, as before.

## Texts the user gave (do not change)

"Nenhuma safra em andamento" · "Escolha o tipo de safra para {produto}." · "O painel tem dados demais para calcular de uma vez. Remova alguns cards." · "{medida} · {produto}" · "Sem tipo" · "Avisos" · "Meu painel" · the card states' base texts above (AC-11, AC-12, AC-14, AC-16, AC-6).
