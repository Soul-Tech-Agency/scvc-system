# #80 Dashboard: every pt-BR text

One table of the texts the member reads on the home, the cards, the editor, and the suggestions. **Source** says where the text already exists: **user** = given by the user's decisions of 2026-11-26 (use exactly), **spec** = in `custom-dashboard.md`, **adr** = in ADR 0030 or its OpenAPI fragment (provisional there: "the Designer finalizes"), **system** = existing standard string, **new** = written by the designer and **needs the user's approval** (marked "approve"). The voice follows `voice-tone.md`: short, direct, the business's words, a period at the end of sentences, no exclamation marks.

## The home

| Where | Text | Source |
|---|---|---|
| Menu entry | Dashboard | approve |
| `h1` | Dashboard | approve |
| Section | Avisos | spec (rename of "Precisa de atenção") |
| Section | Cards | approve |
| Loading · loading again | Carregando o dashboard… · Recarregando… | user, 2026-12-24 |
| Count | 5 de 24 cards | approve |
| Refresh time | Atualizado às 14:32 | system / spec |
| Button | Atualizar · pending: Atualizando… | system |
| Button | Adicionar card | spec |
| ⋯ menu name | Mais ações do dashboard | approve |
| Menu items | Voltar ao dashboard pronto | approve |
| At the limit | O dashboard tem o máximo de 24 cards. Remova um para adicionar outro. | approve |
| After the last card left | Na próxima vez que você abrir, o dashboard pronto volta. · Se preferir, volte a ele agora ou adicione um card. | approve |
| Buttons there | Voltar ao dashboard pronto · Adicionar card | approve |
| No data to read: title | Você ainda não pode ver dados no dashboard. | approve |
| No data to read: text | Peça a um dono da companhia para liberar o acesso. | system (6.7) |
| Layout failed | Não foi possível carregar o seu dashboard. | approve |
| Catalog failed | Não foi possível carregar os dados do dashboard. | approve |
| All values failed | Não foi possível calcular os números do dashboard. | approve |
| Retry | Tentar de novo | system |
| Busy | O dashboard está ocupado. Tente de novo em instantes. | approve |
| Refresh failed (toast) | Não foi possível atualizar o dashboard. | approve |
| Too heavy (422 `cards`) | O dashboard tem dados demais para calcular de uma vez. Remova alguns cards. | approve |
| Card menu name | Ações do card {título} | approve |
| Card menu items | Editar · Remover | approve |
| Remove dialog title | Remover o card {título}? | system pattern |
| Remove dialog body | Ele sai do seu dashboard. Os outros cards e os avisos não mudam. Esta ação não pode ser desfeita. | approve |
| Remove dialog body, used by others | Ele sai do seu dashboard. 1 card usa este na fórmula e vai parar de mostrar o valor: {título}. Esta ação não pode ser desfeita. · {n} cards usam este na fórmula e vão parar de mostrar o valor: {títulos}. | approve |
| Remove dialog body, last card | Este é o último card. Na próxima vez que você abrir, o dashboard pronto volta. Esta ação não pode ser desfeita. (without the last sentence in "Editar", where "Desfazer" brings it back) | approve |
| Remove dialog body, used by others | Ele sai do seu dashboard. 1 card usa este na fórmula e vai parar de mostrar o valor: {título}. Esta ação não pode ser desfeita. · {n} cards usam este na fórmula e vão parar de mostrar o valor: {títulos}. | approve |
| Remove toast | Card removido. | system pattern |
| Start over: dialog title | Voltar ao dashboard pronto? | approve |
| Start over: dialog body | Todos os seus cards saem e o dashboard pronto entra no lugar. Esta ação não pode ser desfeita. | approve |
| Start over: nothing to suggest · failed (toasts) | Ainda não há números para o dashboard pronto. Seus cards continuam aqui. · Não foi possível voltar ao dashboard pronto. Seus cards continuam aqui. | approve |
| Start over: failed, and the cards could not be read (toast) | Não foi possível voltar ao dashboard pronto. Recarregue a página para conferir seus cards. | approve |
| Start over: button · pending | Voltar ao dashboard pronto · Montando seu dashboard… | approve |
| Edit on the phone, order buttons | Subir o card {título} · Descer o card {título} | system pattern (6.21) |
| Edit on the phone, status | {título} movido para a posição 2 de 5. · {título}, 5 de 5 | system pattern |
| Edit on the phone, size | O tamanho se muda no computador. | the user's list in the spec |
| Edit buttons | Editar · Salvar · Salvando… · Cancelar · Desfazer | spec |
| Edit help | Pelo teclado: Enter pega o card, as setas movem, Shift com as setas muda o tamanho, Enter solta e Esc desfaz. | approve |
| Edit, handle of a card | Mover: {título} | approve |
| Edit, arrows | Mover para a esquerda · Mover para a direita · Mover para cima · Mover para baixo | approve |
| Edit, size | Tamanho · Pequeno · Médio · Largo · Mais estreito · Mais largo · Mais baixo · Mais alto | the four steps: approve |
| Edit status | {título}, coluna {n}, linha {n}, {largura} por {altura} | spec |
| Edit discard | Descartar as alterações? · O que você mudou no dashboard não será salvo. · Voltar · Descartar | the second: approve |
| Edit, list of elements | Adicionar · Buscar número ou gráfico · Fórmula · Fechar · Nenhum número ou gráfico encontrado. · group "Compras e vendas" · "gráfico" at the right of a chart | |
| Edit, model | Modelo · precisa de {largura} por {altura} | spec |
| Edit, charts | Detalhes do gráfico | |
| Edit, panel of an element | Detalhes do número | approve (suggested in place of "Filtros") |
| Edit, choice missing | Falta escolher o produto em {título}. | the user's list in the spec |
| Conflict, edit | Se você recarregar, esta edição será perdida. · Voltar · Recarregar | the first: approve |
| Conflict title | O dashboard foi alterado em outra tela | approve |
| Conflict body | O dashboard foi alterado em outra tela. Recarregue para ver a versão atual. | adr (API message) |
| Conflict, reorder line | A nova ordem não foi salva. | approve |
| Conflict button | Recarregar dashboard | approve |
| Refreshed (status) | Dashboard atualizado às 14:32. | approve |

## A card

| State | Text | Source |
|---|---|---|
| `no_permission`, one measure | Sem permissão para ver este dado. | spec (AC-16) |
| `no_permission`, formula | Sem permissão para ver um dos dados deste card. | spec (AC-14) |
| `no_permission`, second line | Peça a um dono da companhia para liberar o acesso. | approve |
| `unavailable` | Este dado não está disponível agora. | approve |
| `unavailable`, second line | O produto ou a safra pode ter sido removido, ou falta a lousa do produto. Edite o card. | approve (the API's own texts "Produto ou safra não encontrado." and "Falta a lousa de {produto}." are in ADR 0030 D3 and D4, and the answer's `reason` says which one applies: Q-H6) |
| `unavailable`, `no_priced_purchase` · `no_priced_sale` | Nenhuma compra com preço nesta safra. · Nenhuma venda com preço nesta safra. | user |
| `unavailable` button | Editar card | approve |
| `no_current_harvest` | Nenhuma safra em andamento | user |
| `no_current_harvest`, second line | Quando uma safra começar, o valor aparece aqui. | approve |
| `failed` | Não foi possível calcular. | spec (AC-6) |
| `failed` button · pending | Tentar de novo · Tentando… | system |
| `division_by_zero` | — and "Divisão por zero." | spec (AC-12) |
| `too_large` | Valor grande demais para mostrar. | adr |
| A card this version does not know | Esta versão do sistema não mostra este card. Recarregue a página. O card continua salvo. | approved by the user, 2026-12-24 |
| The same card without a title · two or more of them | Card sem título · Card sem título (posição 2) | approve |
| The names of a card without a title | Ações do card sem título · Remover o card sem título? · Subir o card sem título · Descer o card sem título | approve |
| What does not fit in the card: button · its name | Ver tudo · Ver tudo: {título} | approve |
| Shortened number | {n} mil · {n} mi · {n} bi · {n} trilhões (R$ 1,2 trilhão) | approve |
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
| Formula field | Fórmula | user, 2026-12-25 |
| Size | Tamanho · Pequeno (1 de 3 colunas) · Médio (2 de 3 colunas) · Largo (a linha toda) | approve |
| Size phone hint | No celular, todos os cards ocupam a linha toda. | approve |
| Format | Formato · Automático (pela unidade) · Número · Número inteiro · Porcentagem | approve |
| Percent help | Mostra 0,25 como 25,00 %. Use em fórmulas que dividem uma coisa por outra da mesma unidade. | approve |
| Preview heading | Prévia | approve |
| Preview waiting | Preencha o que falta para ver o resultado. | approve |
| Preview announce | Prévia: R$ 182.340,55 | approve |
| Save · pending · toast | Salvar card · Salvando… · Card salvo. | system pattern |
| Dirty summary | Há alterações não salvas | approve |
| Discard dialog | Descartar as alterações? · O que você mudou neste card não será salvo. · Continuar editando · Descartar | approve |
| Invalid fields (status) | Corrija os campos marcados. | system |
| Save failed (toast) | Não foi possível salvar o card. Tente de novo. | approve |
| Remove dialog, last card | O card sai do seu dashboard. Os avisos de cima não mudam. Esta ação não pode ser desfeita. | user, 2026-12-24 |
| Not found | Card não encontrado · Ele pode ter sido removido. Volte ao dashboard e tente de novo. · Voltar ao dashboard | system pattern (6.7) |
| Editor conflict | O dashboard mudou em outra tela. O que você digitou foi mantido: confira e salve de novo. | approve |
| Card removed elsewhere | Este card foi removido em outra tela. Ao salvar, ele volta ao fim do dashboard. | approve |

## The formula bar

| Where | Text | Source |
|---|---|---|
| Buttons | Número · Detalhes do número · Ir para o erro | approve |
| List | Escolha o número, a função ou o card · Nenhum número encontrado. · {n} opções | approve |
| Names in the bar | Card: {título} · não encontrado · sem permissão · nome oculto · sem tipo de safra · até {data} | approve |
| Hidden name | Você não tem permissão para ver este nome. Peça a um dono da companhia para liberar o acesso. | approve |
| Problems of the formula | the messages of `lib/formula-text/texts.ts` (`FORMULA_ERRORS`), one per case of AC-89 | spec / approve |
| Card used was removed | O card usado nesta fórmula foi removido. | spec |
| Groups | Dinheiro · Estoque · Contratos · Posição da safra · Recebimento e lousa | approve |
| Account | Conta · Todas as contas | approve |
| Account trigger | Escolha a conta | user, 2026-12-24 |
| Due until | Vencimento até · Deixe em branco para somar tudo que está em aberto. | approve |
| Product | Produto · Escolha o produto. | system / approve |
| Capacity product | Produto (opcional) · Sem produto, mostra o total em reais. Com produto, mostra as sacas. | approve |
| Harvest | Safra · Safra atual · Muda sozinha quando a safra seguinte começa. · Escolha a safra. | approve |
| Type | Tipo da safra · Todas as safras em andamento · 1ª safra (verão) · 2ª safra (safrinha) · 3ª safra · Sem tipo | spec / approve |
| Type, today | Hoje: Soja 2026/27. · Hoje: nenhuma safra em andamento. | approve |
| Type required | Escolha o tipo de safra para {produto}. | user |
| Type trigger | Escolha o tipo | user, 2026-12-24 |
| "Sem tipo" help | Para a safra cadastrada sem tipo. O card continua lendo essa safra mesmo quando começar outra do mesmo produto. | approve |
| Owner | De quem é o estoque · Da companhia · De terceiros | approve |
| Unit | Unidade · Sacas (sc) · Quilos (kg) · Toneladas (t) | approve |
| Non-grain unit | Em {unit_label}. | approve |
| No filters | Sem filtros. | approve |
| No product permission | Você não tem permissão para escolher produtos. | approve |
| Stored measure, no permission | Você não pode ver este dado agora. | approve |

## Charts

| Where | Text | Source |
|---|---|---|
| Kind of card | O que mostrar · Número · Gráfico | "O que mostrar": approve |
| Which chart | Qual gráfico | approve |
| Nothing to offer | Não há gráficos para o que você pode ver agora. | spec |
| Category | Categoria · Escolha a categoria. | spec |
| Category that no longer exists | Esta categoria não existe mais. Escolha outra. | approve |
| Period | Período · Últimos 6 meses · Últimos 12 meses · Este mês · Mês passado · Este ano | spec |
| Suggested title | {gráfico} · {conta} · {categoria} por mês · {gráfico} · {produto} · {safra} | spec |
| Harvest of a chart | Todas as safras | spec |
| Model | Modelo · Só o número · Número e explicação · Número e comparação · Número e gráfico · Resumido · Gráfico · Gráfico e tabela · Maiores · Barras | spec |
| Partner that no longer exists | Parceiro removido | approve |

The others are in `charts.md`.

## The ready-made dashboard

| Where | Text | Source |
|---|---|---|
| Filling | Montando seu dashboard… | approve |
| Not all fit | Nem todas as sugestões couberam: o dashboard aceita até 24 cards. Remova alguns cards para adicionar outros. | approve |
| Dismiss | Entendi | approve |
| Nothing has a value yet | Ainda não há números para mostrar. · Eles aparecem quando a companhia tiver registros. | approve |
| Failed | Não foi possível montar o seu dashboard. · Tentar de novo | approve |

## Texts the user gave (do not change)

"Nenhuma safra em andamento" · "Escolha o tipo de safra para {produto}." · "O dashboard tem dados demais para calcular de uma vez. Remova alguns cards." · "{medida} · {produto}" · "Sem tipo" · "Avisos" · the card states' base texts above (AC-11, AC-12, AC-14, AC-16, AC-6).
