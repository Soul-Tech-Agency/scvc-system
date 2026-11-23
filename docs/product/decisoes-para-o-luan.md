# Decisões para o Luan — revisão das regras do SCVC (23/11/2026)

Origem: o relatório "Regras do SCVC" (22/11/2026), que comparou o sistema com Siagri, TOTVS Agro, Datacoper, Agrotis e Viasoft. Aqui estão só os pontos que pedem uma decisão sua. Nada disso foi mudado no sistema: cada item está como **PENDENTE** na documentação do módulo e no backlog, e o sistema continua com a regra de hoje até você decidir.

**Como ler cada item:** o que acontece hoje, as opções com prós e contras, a nossa recomendação, o que já está construído e seria afetado (quanto custa mudar agora e quanto custa depois) e, quando houver, a decisão anterior que o item reabre. No fim de cada um há um campo **Decisão:** para você preencher.

**Princípios que valem para todas as respostas:**

- Regra nova vale daqui para frente. Nada é recalculado para trás.
- O livro do estoque nunca é editado: um erro se corrige com um lançamento novo.
- O que dá para calcular a partir dos lançamentos não é guardado em separado.
- Nada some sem deixar registro na auditoria.

**Ordem sugerida:** o bloco B1 primeiro (muda o saldo de cada produtor), depois B2 (antes de construir os contratos, #10), depois B3 e B4.

---

## B1. O que entra no saldo do produtor (decidir primeiro)

### B1.1 Os descontos da classificação não mexem no estoque — backlog #33

**Hoje:** o saldo do produtor recebe o peso líquido (bruto menos tara). Os descontos que a balança calcula (umidade, impureza, ardidos, quebra) ficam só registrados no ticket. Exemplo: um caminhão de 30.000 kg líquidos com 1.500 kg de desconto credita 30.000 kg ao produtor. No mercado, o produtor fica com 28.500 kg.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | O saldo recebe o **peso final** (líquido menos os descontos) | um lançamento só por ticket; o extrato do produtor bate com o romaneio; o ticket continua guardando cada desconto | o extrato não mostra o desconto separado (só abrindo o ticket) |
| (b) | O saldo recebe o líquido e um **segundo lançamento de "quebra"** tira os descontos | o extrato mostra o desconto separado | dois lançamentos por ticket, e os dois precisam ser desfeitos juntos quando o ticket é desfeito |
| (c) | Manter como está | nada muda | o saldo do produtor fica maior que o real; a cerealista paga ou devolve grão que não existe |

**Recomendação:** (a). O sistema não recalcula descontos: usa os da balança, como já faz hoje.

**Perguntas que vêm junto:**

1. Vale só para tickets de entrada? Recomendação: sim. Na saída, o que sai é o líquido.
2. A partir de quando? Recomendação: pelos tickets pesados (2ª pesagem) a partir de uma data de corte que você escolhe. Tickets já lançados continuam como estão. Um ticket antigo desfeito e relançado segue a data da pesagem dele, não a do relançamento.
3. Na importação retroativa (tickets de antes do sistema), quer o peso final também? Recomendação: sim, se a cerealista já descontava na época. Nesse caso, a data de corte fica antes do primeiro ticket importado.

**O que já está construído e seria afetado:** `weighing`: a quantidade que vai para o estoque (`TicketStockRequested.quantity_grams`, hoje `net_weight_kg × 1000`), em `ticket/register.rs`, `stock/request.rs` e `ticket/repost.rs`. O peso final já existe (`final_weight_kg`, coluna calculada). Na opção (b), `inventory` ganharia uma origem de movimento nova, e `finance` continuaria ignorando perdas. Rotas: `POST /tickets`, `POST /tickets/{id}/repost`. **Custo agora:** pequeno (um campo e a data de corte). **Custo depois:** cada ticket lançado com o líquido fica para sempre no histórico com o saldo a mais, e acertar isso exige um ajuste manual por produtor.

**Relacionado:** no painel (#27, Q3), o card "Balança hoje" mostra o peso líquido dos tickets. Isso continua igual: o card é da balança, não do estoque.

**Decisão:**

---

### B1.2 A taxa de secagem e limpeza é cobrada na retirada, não no recebimento — backlog #34

**Hoje:** a taxa por saca é cobrada quando o produtor retira o grão dele, sobre toda a quantidade retirada. O produtor que vende o grão para a cerealista nunca paga a taxa. E o produtor que compra grão da cerealista para retirar paga a taxa sobre um grão que ele nunca secou (hoje o funcionário corrige o valor à mão na retirada).

**Mercado:** a taxa de recepção, secagem e limpeza é cobrada sobre todo grão recebido, muitas vezes descontada em kg, com tabela por faixa de umidade.

**Decisão anterior que o item reabre:** 23/11/2026, #32 N8: "taxa de secagem e limpeza sobre toda a quantidade retirada, como hoje. Fica aberta a subpergunta: a taxa é cobrada quando o grão entra ou quando sai (fica o comportamento atual)." A subpergunta é este item (finance, Pending 2). A opção (a) também muda a base decidida no N8 (de "quantidade retirada" para "quantidade recebida"). Por isso o item é uma **proposta de reabertura** do N8.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Cobrar **no recebimento**, por faixa de umidade, em kg (o grão da taxa passa do saldo do produtor para o estoque da empresa) ou em R$ (uma conta a receber por ticket) | todo grão recebido paga; quem vende também paga; resolve a taxa sobre o grão que o produtor comprou para retirar; em kg, não precisa cobrar ninguém | a tabela de umidade precisa ser cadastrada; o sistema precisa saber qual desconto da balança é a umidade |
| (b) | Manter na retirada e **cobrar também nas compras** (descontar a taxa do valor da compra) | muda menos | a taxa continua dividida entre dois momentos, e o grão comprado para retirar continua pagando |
| (c) | Manter como está | nada muda | a receita da taxa se perde em todo grão vendido |

**Recomendação:** (a), em kg. O grão da taxa passa para o estoque da empresa como uma transferência de tipo próprio, o mesmo caminho já previsto para a taxa de armazenagem (#24).

**Perguntas que vêm junto:**

1. Em kg ou em R$? Recomendação: kg.
2. A tabela por faixa de umidade fica por produto? Recomendação: sim, com data de início de cada tabela.
3. Como fica o grão que entrou antes da mudança? O saldo do produtor não é separado por ticket, então não dá para saber qual grão já pagou. Recomendação: separar por safra. Nas safras que começam depois da data de corte, a taxa é cobrada no recebimento e a retirada não cobra mais. Nas safras anteriores, a taxa continua sendo cobrada na retirada.

**O que já está construído e seria afetado:** `finance`: a criação da retirada com a taxa (`movement/apply.rs`, passo 4), os casos de uso de retirada (`withdrawal/update.rs`, `withdrawal/cancel.rs`) e a configuração `drying_cleaning_fee_per_sack` (`settings/update.rs`). Hoje, uma entrada de estoque não gera nada em `finance` (passo 6). A faixa de umidade exige que a umidade medida no ticket chegue até `finance`, que hoje não lê os descontos de `weighing`. `inventory` ganharia uma finalidade de transferência nova (só acrescenta). As retiradas e taxas já lançadas ficam como estão. Rotas: `/withdrawals`, `PATCH /finance/settings`. **Custo agora:** médio. **Custo depois:** a mesma obra, mais a perda de receita de cada safra que passar.

**Decisão:**

---

### B1.3 Quebra técnica sobre o grão de terceiros não existe — backlog #35

**Hoje:** não existe. O saldo do depositante nunca diminui com o tempo.

**Mercado:** um percentual por mês, combinado com o depositante, é descontado do saldo dele para cobrir a perda física do grão armazenado.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Taxa mensal configurável por produto, lançada todo mês como desconto no saldo de cada depositante | cobre a perda física | outra regra para especificar agora: sobre o saldo médio ou o do fim do mês, se o grão vai para a empresa ou some como perda, e o que fazer com saldo negativo (que pode existir desde o #32) |
| (b) | Não agora, mas sem bloquear (como a taxa de armazenagem, #24) | nada a construir; os lançamentos já guardam data e quantidade, então dá para calcular depois | enquanto isso, a perda física fica toda no estoque da empresa |

**Recomendação:** (b) agora, e especificar junto com a taxa de armazenagem (#24). As duas usam a mesma base: quanto grão cada depositante deixou guardado e por quanto tempo.

**O que já está construído e seria afetado:** nada. O livro do estoque (`inventory`) já guarda as datas reais e nunca é editado, e é isso que permite o cálculo depois. **Custo agora:** zero na opção (b). **Custo depois:** igual ao de agora, porque não se cobra quebra para trás.

**Decisão:**

---

## B2. Preço (decidir antes dos contratos, #10)

### B2.4 A lousa padrão de uma operação com data passada é a do fim do dia — backlog #36

**Hoje:** uma compra com a data de hoje já usa a lousa em vigor no momento. O problema está só na compra lançada com **data passada**: ela usa a lousa em vigor no fim daquele dia, e o funcionário pode escolher outra lousa do mesmo dia. A fixação de contrato a fixar (#29, ainda não construída) segue a mesma regra. A venda ao produtor (transferência) já usa o momento exato.

**Mercado:** vale o preço do momento em que o negócio fechou.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Manter (fim do dia, com a escolha de outra lousa do dia) | nada muda | quem lança no dia seguinte e esquece de escolher pega o último preço do dia, não o do negócio |
| (b) | A compra e a fixação ganham **data e hora** do negócio (padrão: agora); vale a lousa em vigor naquele momento, e continua sendo possível escolher outra do mesmo dia | bate com o mercado e com a venda ao produtor | um campo a mais na tela |
| (c) | Com data passada, nenhuma lousa vem escolhida: o funcionário é obrigado a escolher | sem erro silencioso | um passo a mais em toda compra lançada com atraso |

**Recomendação:** (b).

**O que já está construído e seria afetado:** `finance`: a compra só tem data (`finance.purchases.purchased_on`); seria uma coluna nova, opcional, de hora (só acrescenta). Também mudam `purchase/register.rs`, `purchase/update.rs` e a busca da lousa em vigor. As compras já lançadas guardam a lousa que usaram (`board_price_id`) e não mudam. Rotas: `POST /purchases`, `PATCH /purchases/{id}`. **Custo agora:** pequeno. **Custo depois:** pequeno também, mas cada compra atrasada até lá pode ter pegado o preço errado.

**Decisão:**

---

### B2.5 Adicional negativo (abaixo da lousa) — backlog #37

**Hoje:** o adicional sobre a lousa é sempre zero ou positivo, na compra pela lousa e no contrato a fixar.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Manter (adicional ≥ 0) | nada muda | o grão de qualidade pior ou com frete por conta da cerealista não tem como sair abaixo da lousa |
| (b) | Permitir adicional negativo nas compras pela lousa e nos contratos a fixar, só para quem tiver uma **permissão nova**; o preço final continua maior que zero | cobre o caso real com controle | uma permissão a mais para configurar |
| (c) | Permitir para todos | simples | qualquer funcionário compra abaixo da lousa |

**Recomendação:** (b). A auditoria já registra quem lançou e quando. Pergunta que vem junto: exigir um motivo escrito? Recomendação: não, porque o registro da auditoria basta.

**O que já está construído e seria afetado:** `finance`: a regra no código da compra (`enterprise/entities/purchase.rs`, `non_negative("premium")`) e a trava no banco `purchase_spot_prices_premium_check (premium >= 0)`. Afrouxar a trava não muda nenhuma linha existente. Também mudam `purchase/register.rs`, `purchase/update.rs` e o catálogo de permissões. O contrato a fixar ainda não foi construído (é só a documentação). **Custo agora:** pequeno.

**Decisão:**

---

### B2.6 O preço da fixação nunca pode ser digitado — backlog #38

**Hoje (decidido, não construído):** a fixação de um contrato de compra a fixar usa a lousa do momento mais o adicional do contrato, e nunca é digitada.

**Decisões anteriores que o item reabre:**

- 22/11/2026, #29 F2 (bloco J): "preço da fixação = a lousa do momento + o adicional do contrato, não digitado". Rejeitados na época: "preço negociado digitado; padrão editável".
- 22/11/2026, #29 G4 (bloco L): "fixar depois do prazo usa a lousa do dia + o adicional do contrato".
- Confirmado no spec de contratos: "nunca digitado (confirmado de novo para fixações parciais, #29 F2)".

Por isso o item é uma **proposta de reabertura**: você já escolheu a opção (a) e rejeitou a (b).

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Manter: lousa + adicional, sem digitar | nenhum preço fora da regra; nada a mudar | o preço negociado no balcão, diferente da lousa, não tem como entrar |
| (b) | A lousa + adicional continua sendo o padrão, mas quem tiver uma **permissão específica** pode digitar outro preço, com **motivo obrigatório** | cobre a negociação real; fica registrado quem fez e por quê | reabre uma decisão de ontem; a fixação digitada não fica ligada a nenhuma lousa |

**Recomendação:** (b), como exceção controlada, se a cerealista de fato negocia preço fora da lousa. Se não negocia, manter (a).

**O que já está construído e seria afetado:** nada no código (os contratos, #10, e as fixações, #29, ainda não foram construídos). Mudariam a documentação (`finance`, Fixation) e as telas já desenhadas do #29 (`frontend/docs/design/screens/finance/purchase-to-be-fixed.md`). **Custo agora:** só documentação. **Custo depois:** alto, porque mexe em fixações já lançadas e nos títulos delas.

**Decisão:**

---

### B2.7 Uma lousa só por produto, sem separar safra velha e safra nova — backlog #39

**Hoje:** uma lousa por produto. Isso já está registrado como decisão do #10 ("Lousa por safra: não agora; um campo opcional de safra na lousa pode vir depois", spec de contratos e `finance`, BoardPrice).

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Confirmar: uma lousa por produto | simples; a lousa é o preço do grão físico de hoje | na virada de safra, safra velha e nova com preços diferentes ficam sem como ser postadas |
| (b) | Lousa por safra agora: cada preço pode indicar a safra, e a compra pega a lousa da safra dela (ou a geral, se não houver) | cobre a virada de safra | mais um campo e mais uma regra de escolha |

**Recomendação:** (a) agora. A opção (b) só acrescenta uma coluna e pode vir depois sem mexer no que já foi lançado.

**O que já está construído e seria afetado:** `finance`: `finance.board_prices` e a busca da lousa em vigor (`board_price/register.rs`, `board_price/list.rs`). Na opção (b), seria uma coluna nova opcional. **Custo agora e depois:** parecidos.

**Decisão:**

---

### B2.8 Custo médio do grão do estoque próprio — backlog #40

**Hoje:** só os insumos têm custo médio. O grão não tem custo no sistema. Por isso não existe o custo do grão vendido, nem a margem real de cada venda, nem o valor do estoque próprio.

**O que complica:** a entrega de contrato a fixar entra no estoque da empresa sem preço (#29 F1), e o saldo próprio pode ficar negativo (#32 N2).

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Custo médio **calculado** em `finance` (um relatório), por produto e safra, a partir das compras com preço; o que ainda está a fixar entra estimado pela lousa do dia e marcado como parcial | nada guardado em dobro; aceita preço que chega depois | é um relatório, não um número gravado em cada saída |
| (b) | Custo guardado no estoque, lançamento a lançamento, como nos insumos | o custo de cada saída fica gravado | exige o preço no momento do lançamento, que não existe para entrega a fixar; mexe no livro do estoque já construído |
| (c) | Não agora, junto com a posição por safra (#21) | nada a construir agora | segue sem margem real |

**Recomendação:** (a), como parte da posição por safra (#21).

**O que já está construído e seria afetado:** opção (a): nada (é uma leitura nova em `finance`). Opção (b): `inventory` (o valor do saldo de grão hoje é sempre 0, `stock_balances.value`), os eventos de compra e `finance` `movement/apply.rs`. **Custo agora:** zero na (a). **Custo depois:** igual.

**Decisão:**

---

## B3. Operação

### B3.9 O ticket de saída tira da safra mais recente — backlog #41

**Hoje (construído em 23/11):** o ticket de saída tira da safra mais recente (que já tinha começado na data do ticket) em que o produtor tem saldo para a quantidade toda. Se nenhuma safra tem saldo, tira da mais recente e o saldo fica negativo. O funcionário pode escolher outra safra ao relançar.

**Mercado:** tira da safra mais antiga primeiro.

**Decisões anteriores que o item reabre:**

- 23/11/2026, #32 N4: "um ticket de saída que nenhuma safra cobre tira a quantidade toda da safra mais recente iniciada até a data dele (ou sem safra); uma linha só".
- 23/11/2026, Q-N2: "a safra sugerida para uma saída de grão continua sendo a mais recente iniciada até a data (N4)". Rejeitado: "preferir uma safra que cubra a quantidade".

A regra de "mais recente" já existia antes do #32. Por isso o item é uma **proposta de reabertura**.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Manter: a mais recente com saldo suficiente | já construído e com as telas aprovadas | o saldo antigo fica parado, e é ele que pesaria numa futura taxa de armazenagem |
| (b) | A **mais antiga** com saldo suficiente primeiro; se nenhuma tiver, a mais antiga com algum saldo (ou a mais recente, a decidir); o funcionário continua podendo escolher outra ao relançar | segue o costume do mercado (primeiro que entra, primeiro que sai) | muda uma regra decidida ontem, e o texto das telas da safra sugerida muda também |

**Recomendação:** (b), se a cerealista trabalha assim. Pergunta que vem junto: na (b), quando nenhuma safra tem saldo, de qual safra tirar? Recomendação: a mais antiga que ainda tem saldo positivo.

**O que já está construído e seria afetado:** `inventory`: `pick_outbound_harvest` (`enterprise/entities/stock_balance.rs`) e `choose_harvest` (`infra/database/movement_repository.rs`), além da sugestão de safra nas telas (design do #32). Os tickets já lançados não mudam. **Custo agora:** pequeno. **Custo depois:** pequeno também, mas cada saída até lá sai da safra "errada" e só se acerta com transferência manual.

**Decisão:**

---

### B3.10 Alerta de ticket rejeitado — backlog #42

**Hoje:** o responsável pela balança recebe um alerta por WhatsApp depois de 24 horas só para tickets "aguardando vínculos". Ticket rejeitado pelo estoque não gera alerta (aparece só no painel, #27, em "Precisam de atenção").

**Correção no pedido:** desde o #32, a saída de grão nunca é rejeitada por falta de saldo. O "saldo insuficiente" só acontece com produto que não é grão. As rejeições que sobram são: produto não encontrado, produto que não é medido em kg, parceiro não encontrado, safra não encontrada, quantidade inválida, cliente não cadastrado e saldo insuficiente de não-grão.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | O mesmo alerta de 24 horas passa a incluir os tickets **rejeitados** (qualquer motivo), com a contagem separada na mensagem | nenhum ticket fica parado sem ninguém saber | um texto de mensagem novo para aprovar |
| (b) | Manter (só no painel) | nada muda | quem não abre o painel não fica sabendo |

**Recomendação:** (a).

**O que já está construído e seria afetado:** `weighing`: `AlertAwaitingTicketsUseCase` (`alert/awaiting.rs`), o evento `TicketsAwaitingStockDetected` (ganha a contagem de rejeitados), o job de hora em hora em `app` e o texto da mensagem em `notification` (o designer escreve e você aprova). **Custo agora:** pequeno.

**Decisão:**

---

### B3.11 Ticket de saída sem participante "Produtor" — backlog #43

**Hoje:** a documentação diz que a balança sempre manda um "Produtor". Um ticket sem ele nunca vai para o estoque: fica "aguardando vínculos" com alertas até alguém excluir.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Confirmar com quem configura a automação da balança que o Produtor sempre vem (nada muda no sistema) | nada a construir | se a balança falhar, o ticket fica parado |
| (b) | Ticket de **saída** sem Produtor sai do **estoque próprio**, com uma marca no ticket ("Sem produtor: estoque próprio") | o ticket não fica parado | se o operador esqueceu o produtor, a saída vira uma **venda** da empresa (pendente de preço) em vez de uma retirada do produtor, sem ninguém perceber |
| (b') | Como (b), mas só quando o ticket tem um "Cliente" (um comprador); sem cliente, continua esperando | evita a venda silenciosa | regra um pouco mais longa |

**Recomendação:** (b'). O pedido recomendava (b), mas (b') evita o risco da venda silenciosa. Em qualquer caso, a marca no ticket aparece na tela e o ticket pode ser corrigido (desfazer, corrigir, relançar).

**O que já está construído e seria afetado:** `weighing`: a checagem de vínculos em `ticket/register.rs`, `stock/request.rs` e `ticket/repost.rs`, mais uma marca nova no ticket (coluna nova em `weighing.ticket_stock`, só acrescenta). O evento para o estoque já aceita "sem dono" (estoque próprio). **Custo agora:** pequeno.

**Decisão:**

---

### B3.12 Grão "sem safra" sem aviso — backlog #44

**Hoje:** um ticket de entrada cuja data não cai em nenhuma safra cadastrada entra "sem safra" sem nenhum aviso. Isso só se acerta com uma transferência de correção.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Aviso no ticket ("Lançado sem safra") e um número no painel: "Grão sem safra" (quantidade por produto) | o funcionário vê e cadastra a safra que falta | mais um card no painel (#27) |
| (b) | Manter | nada muda | o grão sem safra fica escondido e fica de fora dos contratos, que só aceitam a safra do contrato |

**Recomendação:** (a). Pergunta que vem junto: o responsável pela balança também recebe alerta? Recomendação: não. O aviso e o painel bastam.

**O que já está construído e seria afetado:** `inventory`: a escolha da safra da entrada não muda. O ticket hoje não sabe em qual safra entrou (o evento `TicketStockPosted` só traz o lançamento). O resumo do painel (`summary`, #27) ainda não foi construído. **Custo agora:** pequeno.

**Decisão:**

---

### B3.13 Apagar de vez um parceiro só olha o estoque — backlog #45

**Hoje:** apagar de vez (purge, só o dono) é bloqueado enquanto o parceiro tem saldo em estoque, positivo ou negativo (decisão 25 de 22/11 e #32 N12). Contas a pagar e a receber em aberto e contratos abertos não bloqueiam: ficam apontando para um parceiro que não existe mais.

**Isso não contradiz a decisão 25 nem o N12:** a pergunta 25 era só sobre o estoque. Este item acrescenta duas condições.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Bloquear também enquanto houver **títulos em aberto** (parcela não quitada) ou **contratos abertos** | ninguém some com dívida ou contrato pela metade | duas consultas novas entre módulos e dois textos de erro novos |
| (b) | Manter | nada muda | conta em aberto sem nome de parceiro |

**Recomendação:** (a). A LGPD permite guardar os dados enquanto houver obrigação de contrato. Excluir sem apagar (remove) continua livre.

**O que já está construído e seria afetado:** `party`: `partner/purge.rs` (rota `POST /partners/{id}/purge`), mais uma consulta nova em `finance` (títulos em aberto do parceiro). A consulta de contratos vem com o #10, que ainda não foi construído. A janela entre as duas checagens continua aceita como hoje (decisão de 22/11). **Custo agora:** pequeno.

**Decisão:**

---

### B3.14 Fazenda nunca pode ter balança, e o tipo da empresa nunca muda — backlog #46

**Hoje:** a balança é só para cerealista, e o tipo da empresa (Fazenda ou Cerealista) é fixo desde o cadastro. Uma fazenda com balança própria não consegue usar a balança. Relacionada: a decisão 36 de 22/11 (o sistema recusa permissões de módulos que não servem ao tipo da empresa).

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | A balança vira um **módulo que se liga por empresa** (a fazenda pode ligar) | atende a fazenda com balança sem mudar o tipo | muda a base da decisão 36 (de "tipo da empresa" para "módulos ligados") e precisa do Arquiteto |
| (b) | Manter | nada muda | a fazenda com balança fica de fora |
| (c) | Permitir mudar o tipo da empresa | simples de explicar | mudar o tipo liga e desliga vários módulos de uma vez, com dados já lançados |

**Recomendação:** (a).

**O que já está construído e seria afetado:** a trava de rotas por tipo em `app` (responde "não encontrado" para módulo que não serve ao tipo), `weighing::COMPANY_KINDS`, `party` `find_membership` (devolve o tipo), a checagem de permissão por tipo em `member/update.rs` (e no #1, cadastro de membro, e nas chaves de integração em `auth`) e o card da balança no painel (#27). **Custo agora:** médio. **Custo depois:** cresce a cada função nova presa ao tipo da empresa.

**Decisão:**

---

## B4. Dados, LGPD e guarda

### B4.15 Exportar os dados só quando a empresa é apagada — backlog #47

**Hoje (decidido, não construído, #14):** o .zip com todos os dados só é gerado no pedido de exclusão da empresa. Exportar sem apagar estava fora do escopo ("um próximo passo natural").

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | O dono pode pedir o .zip **quando quiser**, no mesmo formato, disponível por 30 dias | cópia de segurança e saída para outro sistema sem apagar nada | mais armazenamento; é preciso limitar a um pedido de cada vez |
| (b) | Só na exclusão | nada a mais | o cliente fica preso ao sistema |

**Recomendação:** (a). Um detalhe: a portabilidade da LGPD é um direito da pessoa (titular), não da empresa. Este .zip é mais uma garantia comercial do cliente. O pedido de uma pessoa sobre os próprios dados é outro assunto.

**O que já está construído e seria afetado:** nada (o módulo `data_export` ainda não foi construído). Na documentação, a exportação hoje sempre nasce de um pedido de exclusão (`purge_request_id`, único e obrigatório). **Custo agora:** só documentação. **Custo depois:** mexer em um módulo já em produção.

**Decisão:**

---

### B4.16 Só quem pediu baixa o .zip — backlog #48

**Hoje (decidido, não construído, #14):** só o dono que pediu a exclusão lista e baixa o .zip. Os outros donos recebem só um aviso.

**Decisão anterior que o item reabre:** o spec `company-data-export.md` (status pronto), na tabela de decisões: "Outros donos: só um aviso", e o AC-16: "Só o dono que pediu lista e baixa a exportação". A mesma regra está em `data_export` (`requested_by`: "o único que pode baixar"). Por isso o item é uma **proposta de reabertura**.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Manter: só quem pediu | menos gente com uma cópia de tudo | se quem pediu sair ou apagar a própria conta, o .zip se perde para todos |
| (b) | **Todos os donos** do momento da exportação baixam, por 30 dias | os sócios ficam protegidos | mais gente com uma cópia de tudo, inclusive os contatos dos membros |

**Recomendação:** (b), para os donos registrados quando a exportação começou (a lista já é guardada).

**O que já está construído e seria afetado:** nada (o `data_export` ainda não foi construído). **Custo agora:** só documentação.

**Decisão:**

---

### B4.17 A auditoria é guardada para sempre — backlog #49

**Hoje:** os registros de auditoria são guardados para sempre "por enquanto" (`audit`, Retention; backlog #4). Os registros de requisição crescem rápido e guardam IP e navegador, que são dados pessoais.

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | Alterações por **5 anos**, requisições por **1 ano** | segue o horizonte fiscal de 5 anos; menos dado pessoal guardado | apagar dado de produção pede a sua aprovação expressa (regra do projeto) |
| (b) | Para sempre | nada se perde | o banco cresce sem fim, e a LGPD pede guardar só o necessário |
| (c) | Outros prazos | | as requisições não devem ficar menos de 6 meses: o Marco Civil da Internet (art. 15) exige guardar os registros de acesso por esse tempo (confirmar com o advogado) |

**Recomendação:** (a), com o prazo confirmado pelo advogado ou pelo contador. A limpeza remove meses inteiros (a tabela já é dividida por mês) e deixa um registro na auditoria a cada vez, como já acontece com a limpeza das mensagens enviadas.

**O que já está construído e seria afetado:** `audit`: as tabelas mensais já existem (`EnsurePartitionsUseCase`). A limpeza seria um job novo em `app`. Nenhum registro é editado. **Custo agora:** pequeno. **Custo depois:** pequeno, mas o volume a remover cresce.

**Decisão:**

---

### B4.18 A margem do contrato é bruta, mas a tela diria só "margem" — backlog #50

**Hoje (decidido, não construído):** a margem dos contratos ligados é bruta: não desconta frete, secagem, impostos nem o custo do prazo (`finance`, ContractLink). Margem líquida está fora por enquanto (#26 Q13, provisório).

**Opções:**

| | Opção | Prós | Contras |
|---|---|---|---|
| (a) | A tela diz **"Margem bruta"**, com uma ajuda dizendo o que não entra; margem líquida fica para o futuro, no #21 | ninguém confunde bruta com lucro | nenhum |
| (b) | A tela diz só "Margem" | texto mais curto | parece lucro |

**Recomendação:** (a).

**O que já está construído e seria afetado:** nada (os contratos ainda não foram construídos). O texto final vem do designer. **Custo agora:** zero.

**Decisão:**
