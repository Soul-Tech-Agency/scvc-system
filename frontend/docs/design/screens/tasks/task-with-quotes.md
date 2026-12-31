# Uma tarefa, com cotações, arquivos, passos e histórico

**Status:** approved by the user on 2026-12-24, with its texts; built in the slices of the spec, in the new look · **Route:** `/tarefas/{id}` (the same page as [task.md](task.md), which stays the spec of what is built until then) · **Spec:** [tasks-with-quotes](../../../../../docs/product/features/tasks-with-quotes.md) · **Decision:** [ADR 0054](../../../../../docs/adr/0054-tasks-linked-to-purchase-requests.md)

The design is the "Tarefa" page of the app-look pilot (item 8 of the improvement round): one design of this screen, with that pilot's shapes and the colors of `globals.css` unchanged. Everything in it is fictitious.

## Order on the page

| Phone | Desktop |
|---|---|
| title, badges, deadline, responsibles | the same, with the actions beside the title |
| description, links clickable | the same |
| Cotações | Cotações, full width, as a table |
| Passos | left: Histórico with the comment field; right: Passos, Arquivos, Detalhes |
| Arquivos | |
| Histórico | |
| Detalhes | |
| fixed bar: camera, Comentar, Iniciar or Concluir | no bar |

A task without quotes shows one short card in the place of Cotações; on the desktop it goes to the end. "Registrar observação" moves to the "Mais ações" menu and works as today.

## Rules of the screen

- **One green button.** While a chosen quote waits for its next step, that step is the green one and "Concluir" is neutral. Otherwise "Iniciar" or "Concluir" is green.
- **The next step of the chosen quote:** "Transformar em compra", or "Enviar para aprovação" when a purchase of that total needs approval (every one, or from the amount in the settings on); then "Marcar compra" once approved; then "Lançar despesa"; then the expense's state, "Despesa lançada", "Pago em parte" or "Pago", with the link to the account (here and in Pedidos de compra; spec AC-14c). The window of the purchase may create the bill too (#181, `../procurement/choose-buy-dialog.md`). Each is shown only to who may do it; the others see the state.
- **Quotes** are ordered by total. "Menor preço" and "Escolhida" are badges with icon and word. The comparison is inside the model (spec AC-4): with a model in the filter, "Menor preço" and "{valor} a mais" look only at it; with "Todos os modelos" and more than one model, the lowest of each has "Menor preço do modelo". The confirmation of the choice and the purchase compare with the lowest of the item, any model, because that is what asks for the reason, and they name the cheaper quote. **The pilot still compares across models;** this is to be built from this text, not from the pilot.
- **The quote form** asks store, link, model, price and freight; the rest is in "Mais campos". The total updates while typing. The first quote of an item also asks what, how many and the unit.
- **A quote on the phone** opens in a sheet with every field and its actions. On the desktop, the row has "Escolher" and the link; the store's name opens the same sheet.
- **Known limit, Back with the sheet open:** the browser's or the phone's Back leaves the page, not only the sheet. During a sending it does not ask: the sending stops, and choosing the same file again goes on from where it stopped.
- **Who sees prices:** who has `quote:read`, and the responsible in their own task, who also adds, corrects and chooses quotes there. Anyone else does not see the section. The buttons to remove, send for approval, buy and record the expense show only to who has the permission.
- **The mark** falls when the chosen quote's store or total changes; the message says to choose again.
- **Several items:** one card per item, in the order they were created.
- **Steps** are checkboxes; the new step field keeps the focus after "Adicionar". A rename or a move sends what the screen showed; when it changed meanwhile, nothing is saved, the API's message shows and the list is read again. Who may put the steps in order keeps the block after removing the last one.
- **Notice:** what is new is a card in the bell, with a toast and the sound (BAL-52, user, 2026-12-29); what is due today or late, lines on top of "Minhas tarefas", which has the count of both in the menu and in the phone's bar. The entry is the one every member has, and it opens those tasks (**proposal**; AC-30 says Tarefas). "Avisos" left Resumo on 2026-12-26 (`../dashboard/home.md`), so the lines stay out of it.
- **States:** each block loads and fails on its own, with "Tentar de novo"; a failed Cotações never hides the task. A change made by someone else reloads the block (409). When sending a quote gets no answer, the dialog says so and the same quote may be sent again (`../procurement/quote-dialog.md`, "Sending again").
- **Accessibility:** the filter pills are pressed buttons; the total is announced politely; a dialog returns the focus to its button; nothing depends on color alone; no sideways scroll at 320 px.

## New texts

Approved by the user with the design. What is not here already exists in the system with the same words.

| Text | Where | What for |
|---|---|---|
| Cotações | Tarefa | Título do bloco; já existe em Pedidos de compra |
| Precisa comprar algo para esta tarefa? Registre o preço de cada loja e compare os totais aqui. | Tarefa sem cotação | Convite para a primeira cotação |
| Cotar outro item | Tarefa | Mais uma coisa a comprar na mesma tarefa |
| O que comprar · Produto ou modelo · Preço por unidade · Frete · Quantidade nesta loja · Anotação · Link | Cotação | Campos |
| Preencha só se for diferente, como em um kit. | Cotação | Ajuda de Quantidade nesta loja |
| Mais campos | Cotação e Nova tarefa | Abre os campos menos usados |
| Todos os modelos | Tarefa | Filtro das cotações |
| Escolher · Escolher esta · Escolher {loja}? | Cotação | Marca a cotação escolhida |
| Escolhida: {loja}, {total} · Motivo: {motivo} · É o menor preço. · {valor} a mais que o menor preço. | Tarefa | Resumo da escolha |
| Menor preço do modelo | Cotação | Selo da mais barata de cada modelo, quando há mais de um |
| Há uma mais barata: {loja}, {modelo}, {total}. | Escolher e Compra | Explica por que o motivo é pedido |
| Diferença para o menor preço | Escolher | Linha da confirmação |
| Escolher não compra nada. Dá para mudar até a compra. | Escolher | Explica que nada é gasto |
| Tirar a escolha | Cotação | Desfaz a marca |
| Transformar em compra | Tarefa | Leva a escolhida para a compra |
| Enviar para aprovação | Tarefa | No lugar do anterior, se a companhia exige aprovação |
| Por que não escolheu o menor preço? | Compra | Campo, só quando há uma mais barata |
| Total com frete | Compra | Linha do resumo |
| Cole um endereço que comece com http:// ou https://. | Cotação | Erro do link |
| O frete não pode ser negativo. | Cotação | Erro do frete |
| Da tarefa nº {n} | Pedido de compra | Link de volta para a tarefa |
| Despesa lançada: {valor} · Pago em parte · Pago: {valor} | Tarefa e Pedidos de compra | Situação da despesa: em aberto, paga em parte, paga por inteiro |
| Cotação corrigida. Como a loja ou o valor mudou, escolha de novo. | Aviso rápido | A cotação escolhida mudou de loja ou de valor |
| Item corrigido. Como o total da escolhida mudou, escolha de novo. | Aviso rápido | A quantidade do item mudou |
| Esta tarefa já tem 20 itens para comprar. / Este item já tem 30 cotações. | Cotação | Limite de quem não tem permissão de compras |
| Já preenchido com a cotação escolhida. | Lançar despesa | Aviso no alto do formulário |
| Passos · {n} de {total} · Novo passo | Tarefa | Lista de passos |
| Falta 1 passo. / Faltam {n} passos. | Concluir | Aviso, não impede |
| Não foi possível saber quantos passos faltam. · Tentar de novo | Concluir | A leitura dos passos falhou; não impede |
| Passo {n} de {total} | Passos | Só para o leitor de tela, depois de mover um passo |
| Nome atual: {nome} | Renomear o passo | O passo mudou enquanto o diálogo estava aberto (409); o nome digitado fica |
| Texto atual: {texto} | Editar comentário | O comentário mudou enquanto o diálogo estava aberto (409); o texto digitado fica |
| O pedido de compra {número} continua aberto em Compras. | Concluir e Cancelar | Aviso, não impede |
| Verificando se esta tarefa tem pedido de compra aberto… | Concluir e Cancelar | Enquanto lê os pedidos abertos |
| Não foi possível saber se esta tarefa tem pedido de compra aberto. · Tentar de novo | Concluir e Cancelar | A leitura falhou; não impede. Quem não pode ver os pedidos não vê aviso |
| Arquivos · Adicionar arquivo · Tirar foto · Escolher arquivo | Tarefa | Bloco e botões |
| Nenhum arquivo ainda. Envie PDF, foto, Word ou Excel. | Tarefa | Sem arquivos |
| PDF, foto, Word ou Excel. Fotos até 10 MB, os outros até 20 MB. | Adicionar arquivo | Limites |
| Envie PDF, foto (JPG, PNG ou WEBP), Word (DOCX) ou Excel (XLSX). | Adicionar arquivo | Arquivo recusado |
| Esta tarefa já tem 20 arquivos. / Esta cotação já tem 5 arquivos. | Adicionar arquivo | Limite |
| O arquivo passa de 20 MB. | Adicionar arquivo | Arquivo grande demais |
| Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP. | Adicionar arquivo | Foto danificada. Uma foto HEIC (iPhone) é aceita e vira JPG no aparelho |
| A internet está fraca e a foto não foi preparada. Tente de novo. Se não der, recarregue a página. | Adicionar arquivo | O conversor da foto HEIC não foi baixado; com “Tentar de novo” |
| Sair sem terminar o envio? · O envio para. Para continuar, abra esta tarefa de novo e escolha o mesmo arquivo. · Voltar · Sair desta tela | Tarefa | Sair ou trocar de companhia durante um envio, ou com um arquivo parado em “Tentar de novo” |
| Nenhum arquivo. | Cotação | Sem arquivos, para quem não pode enviar |
| Este arquivo já estava na tarefa. | Adicionar arquivo | A tarefa já tinha o mesmo arquivo; nada foi repetido |
| Este arquivo já estava na cotação. · O envio para. Para continuar, abra esta cotação de novo e escolha o mesmo arquivo. | Cotação | As mesmas situações, nos arquivos de uma cotação |
| Remover o arquivo “{nome}”? · Esta ação não pode ser desfeita. · Remover · Arquivo removido. | Tarefa | Confirmação e aviso |
| Histórico · Comentar · Escreva um comentário · Editado | Tarefa | Linha do tempo |
| Editar comentário · Detalhes · Mostrar mais · Fotos e vídeos ({n}) | Tarefa | the dialog's title, the block's title, the button for older items, the files of an observation |
| Escreva o comentário. · O comentário tem caracteres inválidos. · O comentário deve ter no máximo 2.000 caracteres. | Comentar | the refusals of the API |
| Tarefa criada · Tarefa concluída · Integração | Histórico | Tarefa antiga, sem o nome de quem fez; mudança feita por uma integração |
| criou a tarefa · mudou de {situação} para {situação} · concluiu a tarefa · adicionou o arquivo {nome} · adicionou uma foto · adicionou um arquivo (já removido) · removeu um arquivo · registrou uma observação | Histórico | Depois do nome de quem fez |
| Completar a tarefa | Tarefa criada só com o título | Abre a edição |
| Você fica como responsável. Prazo, área e o resto podem ser completados depois. | Nova tarefa | Explica o que falta |
| O que precisa ser feito | Nova tarefa | Exemplo dentro do campo |
| Criar tarefa | Nova tarefa | Botão |
| Sem área | Tarefa e Resumo do mês | Tarefa ainda sem área |
| Tarefa nova para você · Abra a tarefa para ver o que fazer / Tarefas novas para você · Abra cada uma para ver o que fazer | Sino | Aviso (the toast is the title) |
| {n} tarefa sua vence hoje / tarefas suas vencem hoje | Minhas tarefas | Aviso |
| {n} tarefa sua está atrasada / tarefas suas estão atrasadas | Minhas tarefas | Aviso |
| Ver minhas tarefas | Not used: it was the link of the notice in Resumo | Link do aviso |
| Nova | Minhas tarefas | Selo até a pessoa abrir a tarefa |
| {n} precisa de você / precisam de você | Leitor de tela | Número ao lado de Minhas tarefas |
| Cotação adicionada. · Cotação corrigida. · Cotação removida. · Cotação escolhida. · Escolha retirada. · Enviado para aprovação. · Compra marcada. · Compra marcada e conta criada. · Despesa lançada. · Arquivo adicionado. · Foto adicionada. · Comentário adicionado. · Tarefa criada. | Avisos rápidos | Confirmam a ação |
