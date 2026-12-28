# Perguntas para o Luan — 2026-12-10

Responda "ok para todas" e liste só as que mudar (ex.: "inventário Q-6: b"). As recomendações vêm dos POs e do Arquiteto; nada disso é implementado antes da resposta.

## A. #126 Encontro de contas (3)

| # | Pergunta | Recomendado | Opções |
|---|---|---|---|
| Q-16 | Ticket estornado na balança/estoque cujo título está num encontro de contas | (a) bloquear antes de mexer no estoque: "Estorne o encontro de contas primeiro."; o estorno automático da balança manda o ticket para revisão; se mesmo assim chegar (corrida), a operação fica "Revertida", título e encontro mantidos, e aparece para revisão | (a) / (b) só esse último comportamento, com aviso no título |
| Q-17 | Títulos de sócio no encontro de contas | recusar sempre: "Encontro de contas de sócio é feito na conta corrente do sócio." (encontros antigos ficam no histórico e podem ser estornados) | recusar sempre / permitir até existir a conta corrente / recusar só depois que ela existir |
| Q-18 | Período fechado, já que o encontro não tem conta bancária | vale o fechamento do mês da empresa, pela data do acordo; o estorno de um encontro num mês fechado também é recusado | mês fechado no lançamento e no estorno / só no lançamento |

## B. Conta corrente de sócio (15 + pendências)

| # | Pergunta | Recomendado | Opções |
|---|---|---|---|
| Q-1 | Converter dívida de grão em R$: por produto e safra? parcial? | um produto e safra por vez, saldo confirmado inteiro | por produto e safra / produto somando safras / permitir parte |
| Q-2 | "Pagamento por conta do sócio" debita quando? | quando a conta é paga, pelo valor pago | no pagamento / no cadastro da conta |
| Q-3 | Ex-sócio ainda recebe lançamentos? | só estornos e acertos em dinheiro, para zerar o saldo | isso / nada / tudo como antes |
| Q-4 | Limite e juros no saldo | sem limite, sem bloqueio, sem juros (contador pode dizer IOF/juros, A-3) | isso / aviso acima de um valor / juros |
| Q-5 | Corrigir erro de digitação | só estorno + novo lançamento | só estorno / correção no lugar com o mês aberto |
| Q-6 | Permissões e assistente | permissões novas "Ver" e "Lançar na conta corrente de sócios", dadas só pelo dono; preço da dívida de grão só o dono; assistente lê com permissão e grava com prévia | isso / tudo só o dono / reaproveitar permissões de títulos; assistente fechado / aberto com prévia |
| Q-7 | Extrato | tela + CSV e PDF para o escritório; o sócio não acessa o próprio agora | só tela / com CSV e PDF / acesso do sócio depois |
| Q-8 | Tipos de empresa | só cerealista | só cerealista / os dois |
| Q-9 | Como "pagamento por conta do sócio" fica fora das despesas | categoria de sistema "Por conta de sócio", fora dos relatórios (como as intercompany) | essa / sem categoria / categoria comum ignorada |
| Q-10 | Valor do grão que o sócio vende à empresa | o preço da própria compra (lousa + prêmio, ou contrato) | preço da compra / sempre a lousa / preço digitado |
| Q-11 | Quando credita | quando a compra é precificada | na precificação / no ticket com valor provisório |
| Q-12 | Funrural no grão do sócio | crédito pelo líquido, retendo como qualquer produtor, até o contador dizer outra coisa | líquido com retenção / bruto sem retenção / contador decide por sócio |
| Q-13 | Títulos que já existem com o sócio | baixa "contra a conta corrente", à mão, um por um | baixar contra a conta / manter como títulos / mover todos automático (depende de P-2) |
| Q-14 | Nome | sempre "Retirada de sócio" (dinheiro), nunca só "Retirada" (que é retirada de grão) | "Retirada de sócio" / "Distribuição ao sócio" / termo do contador |
| Q-15 | Aporte separado de acerto em dinheiro? | sim: tipos "Aporte" e "Acerto em dinheiro", ambos por conta | dois tipos / um tipo "Entrada do sócio" |
| #108 | O item #108 "Retirada de sócio" (26/11) abatia primeiro as compras de grão em aberto do sócio; conflita com a conta corrente | substituir o #108 pela conta corrente de sócio | substituir / manter os dois |

Pendentes com você e o contador (já anotados, não decididos): P-1 nota fiscal e tributação do milho da empresa entregue ao sócio; P-2 mover as contas antigas do Dr. Magno de despesa para a conta dele; aporte do Clovis (R$ 40.000,00) já está lançado em produção? como?
Para o contador: A-1 aporte é aumento de capital ou empréstimo (mútuo/AFAC)? retirada é lucro, pró-labore ou empréstimo? A-2 Funrural e NF no grão do sócio; A-3 IOF/juros em saldo devedor do sócio (Lucro Real).

## C. Conciliação bancária e fechamento de mês (22)

| # | Pergunta | Recomendado | Opções |
|---|---|---|---|
| Q-1 | Janela de conciliação automática | mesmo valor e sentido, data ±3 dias, um único candidato | mesmo dia / ±3 dias / configurável |
| Q-2 | Uma linha do extrato com vários lançamentos (e vice-versa) | sim, só à mão, com totais iguais | 1 para 1 / à mão / automático também |
| Q-2b | Botão "Lançar" para linha que falta no sistema (tarifa, rendimento) | sim, numa fatia 4 | fatia 4 / não |
| Q-3 | Contas sem extrato (caixa, cartão, "Sicredi - Magno Filho") | marcação por conta feita pelo dono; caixa e cartão "sem extrato" por padrão | pelo tipo da conta / marcação do dono |
| Q-4 | Saldo comparado (OFX costuma vir com saldo do dia do download) | o do OFX se for do último dia do mês, senão o funcionário digita o saldo do extrato | sempre digitado / só OFX / digitado como reserva |
| Q-5 | Limites do arquivo | 2 MB, 5.000 linhas, uma conta por arquivo, confere banco/agência/conta; você manda um OFX e um CSV de exemplo (sem dados sensíveis) | esses / outros |
| Q-6 | Para fechar | nenhuma diferença nas listas E saldo igual | só saldo / os dois |
| Q-7 | Fechar em ordem | sim: fechar M exige M−1 fechado; reabrir M reabre os seguintes | em ordem / qualquer mês |
| Q-8 | Primeiro mês a fechar | por conta, o mês que o dono escolher, depois das correções (ADR 0038, Dr. Magno, estoque) | desde a abertura / mês escolhido / só a partir de 12/2026 |
| Q-9 | Quais contas precisam fechar para o mês fechar | contas ativas no fim do mês + removidas com movimento no mês; conta nova com abertura num mês fechado é recusada | só ativas / a recomendação |
| Q-9b | NF atrasada: reabrir só o mês (fiscal, Funrural, estoque, folha) sem reabrir as contas? | sim, "Reabrir mês" com motivo e "Fechar mês" de novo pelo dono | só reabrindo uma conta / reabrir só o mês |
| Q-10 | Cancelamento na SEFAZ de nota de mês fechado | sempre registrar, avisar o dono e marcar o mês "alterado após fechamento" | registrar e avisar / recusar até reabrir |
| Q-10b | Ticket da balança com data num mês fechado | vai para a revisão da balança com motivo "Mês fechado no financeiro" e entra depois de reabrir | revisão / recusar / lançar no mês atual (não recomendado) |
| Q-11 | Estornar compra cuja competência está fechada | recusar; reabrir primeiro | recusar / permitir |
| Q-12 | Títulos, contratos etc. que não mexem em conta ficam travados? | não na v1 (só o Funrural); trocar categoria de título com baixa em mês fechado é recusado | travar tudo / nada / a recomendação |
| Q-12b | Intercompany: o que é "fechado" de cada lado | recusar se a conta de A estiver fechada OU o mês de B estiver fechado | só conta de A / os dois meses / a recomendação |
| Q-13 | Guarda do extrato (LGPD: tem nomes e CPFs de terceiros) | arquivo original + linhas por 5 anos; nunca vai para log nem para o assistente | só linhas / original + linhas / prazo menor |
| Q-14 | Avisar quando reabrir | e-mail e WhatsApp para todos os donos, com o motivo | ninguém / donos / donos e contador |
| Q-15 | Permissões além do dono | novas permissões para enviar e conciliar extrato; fechar e reabrir só o dono | tudo só o dono / a recomendação |
| Q-16 | Assistente | só lê o estado dos meses e contas; nunca envia extrato, lê linhas, fecha ou reabre | a recomendação / permitir envio |
| Q-17 | Folha | trava as folhas da competência; perfis de encargos e provisões continuam; o ponto tem fechamento próprio | travar tudo / a recomendação |
| Q-18 | Motivo da reabertura | 10 a 200 caracteres | ≥ 1 / ≥ 10 |
| Q-19 | Expurgos obrigatórios (retenção, LGPD, exclusão de empresa) | continuam rodando, auditados, fora da trava | liberar / bloquear |
| Q-20 | Textos de tela marcados como propostos | o designer propõe os finais e você aprova | isso / aprovar agora |

## D. #127 Estoque igual à realidade (27)

Nomes de pessoas físicas no documento aparecem como códigos (LGPD): P1 = Magno Filho, P2 = Anselmo, P3 = Palhares, S1 = Dr. Magno.

| # | Pergunta | Recomendado | Opções |
|---|---|---|---|
| Q-1 | Saída de grão de terceiro baixa do depositante; comprador e transportadora só como destino/transportadora | sim | sim / não |
| Q-2 | Como impedir transportadora/comprador virar dono na balança | (a) marcar o nome como "Não é depositante"; tickets de saída dele esperam correção | (a) / (b) lançar e avisar se o dono não tinha saldo / (c) sem checagem |
| Q-3 | Abater dívida de grão na próxima entrega | (a) ação que o funcionário confirma (transferência entre safras) | (a) / (b) automático / (c) não |
| Q-4 | Quem perdoa ("deixar de cobrar") | só o dono, com motivo | dono / permissão nova |
| Q-5 | Valor da perda perdoada | quantidade, com a lousa do dia registrada como referência | (a) / (b) despesa no financeiro pela lousa |
| Q-6 | Cobrar/perdoar quando o estoque próprio não tem o grão (S1 deve 2.846 sc; estoque próprio de milho ~1.214 sc) | recusar; corrigir antes o histórico que falta | recusar / deixar o estoque próprio ficar negativo nessa ação |
| Q-7 | Dr. Magno | segue a mesma regra, acertado pela conta corrente de sócio (seção B) | conta corrente de sócio / conta a receber comum |
| Q-8 | Permissão para cobrar dívida de grão | a de movimentação de estoque | movimentação / permissão nova / só dono |
| Q-9 | Desconto de impureza vira resíduo no estoque da empresa? (a taxa de retirada e a de limpeza já pagam a limpeza) | sim | sim / não |
| Q-10 | Quanto resíduo | 100% do peso da impureza, corrigido por perda em cada contagem física | 100% / rendimento % por produto |
| Q-11 | Em qual produto entra | um produto existente por grão, escolhido nas configurações | escolher / o sistema cria "Resíduo de {cultura}" |
| Q-12 | Impureza de cliente de serviço (Prado) | é da empresa | da empresa / do cliente |
| Q-13 | Estornar ticket cujo resíduo já foi vendido | deixar o resíduo ficar negativo só nesse estorno | permitir / recusar o estorno |
| Q-14 | Entrega acima do contrato (CTR9006 122%, CTR9012 117%) | recusar; o excesso vai para outro contrato ou venda avulsa (o que já passou fica como está) | recusar / manter "Acima do contrato" com confirmação (#121) |
| Q-15 | Um ticket com grão de vários donos | no #121 parte 2, quando houver um caso real | #121 / item separado / não precisa |
| Q-16 | "Pagamento por filial" | o devedor continua o parceiro; contas a receber mostram e filtram por filial (#124) | (a) / (b) cada filial é devedora |
| Q-17 | Serviço sem contrato | usar o contrato de serviço do #84 como tabela de preço, sem prazo, cobrança automática por ticket | (a) / (b) tabela nova por parceiro |
| Q-18 | Prado: cobrar na entrada ou na saída | entrada, R$ 78.930,00 (a limpeza é na entrada) | entrada / saída R$ 70.620,00 |
| Q-19 | Peso cobrado por ticket | líquido antes dos descontos | líquido / peso final |
| Q-20 | O que um pagamento parcial quita | as cobranças de serviço em aberto, mais antigas primeiro | (a) / (b) qualquer conta a receber do parceiro |
| Q-21 | Taxa de retirada do Prado | manter W1 (isenta até a quantidade medida) | manter / sempre cobrada |
| Q-22 | De quem são os ~512 sc (P1 ou empresa) e os 2,35 sc do P2 | — (você informa) | sua resposta |
| Q-23 | Os −2.846 sc de S1: quanto é histórico faltando e quanto é dívida | você informa a quantidade inicial; o resto é dívida | (a) / (b) tudo é dívida |
| Q-24 | Safra da soja do Prado | tudo em Soja verão 2026/27 | juntar / deixar dividido |
| Q-25 | Venda de semente ao P3 | venda do produto semente, com produto e preço que você informar | semente / soja pela lousa |
| Q-26 | Sobras de arredondamento | até 10 kg vão para o estoque próprio, sem dinheiro | mover / deixar |
| Q-27 | Resíduos negativos antigos | um ajuste por saldo até a contagem física | ajuste / recriar entradas antigas de resíduo |

## E. #124 Estabelecimentos do parceiro (spec + ADR 0040)

| # | Pergunta | Recomendado | Opções |
|---|---|---|---|
| Spec Q-1 | O que o parceiro mostra como CPF/CNPJ | raiz + CNPJ completo da unidade padrão | (a) / (b) só CNPJ da unidade padrão |
| Spec Q-2 | Unidades por parceiro | até 50 | 50 / sem limite |
| Spec Q-3 = ADR Q-5 | IE antiga que falha na validação do estado | manter e sinalizar; recusar só ao salvar ou na NF-e | (a) / (b) recusar sempre |
| Spec Q-4 + ADR Q-3 | Novo parceiro com raiz de CNPJ já cadastrada (spec recusa já; ADR só avisa até a fase D) | avisar e oferecer "Adicionar como estabelecimento" até as unificações; recusar depois (fase D) | recusar já / avisar e recusar depois / só avisar |
| Spec Q-5 | Parceiro sem documento e segunda unidade | pedir o documento antes | pedir / permitir |
| Spec Q-6 = ADR Q-4 | Nome na NF-e de filial | razão social do parceiro | razão social / "razão social – unidade" |
| Spec Q-7 | Perfil tributário manual | por unidade; os atuais vão para a unidade padrão | por unidade / por parceiro |
| Spec Q-8 + ADR Q-8 | Registrar a unidade também em compras e retiradas (spec: sim; ADR: não agora) | não nesta entrega; só vendas agora | agora / depois |
| Spec Q-9 | Nota para unidade de OUTRO parceiro transfere a dívida (como decidido no #71); unidades do mesmo parceiro nunca | sim | sim / não |
| Spec Q-10 | Trocar o "grupo de CNPJs" do #71 (fatia 4) por unidades + grupo econômico e fechar a fatia 4 do #71 | sim | sim / não |
| Spec Q-11 | Quem aprova e roda a unificação | o dono de cada empresa, numa tela, por grupo, com prévia e confirmação digitada | tela / migração a partir de lista aprovada no chat |
| ADR Q-1 | Unificar parceiros? | construir unidades primeiro, rodar simulação, unificar só os grupos aprovados, um primeiro | unificar / só unidades para casos novos |
| ADR Q-2 | Parceiro que fica num grupo unificado | a matriz /0001, senão o mais antigo, escolhível | isso / outra regra |
| Spec Q-12 | Dono incluir parceiros sem documento num grupo à mão | agora não | agora / depois |
| ADR Q-10 | Parceiros removidos ganham unidade arquivada e nunca são unificados | sim | sim / não |
| Spec Q-13 | Vínculo de fazenda (#61) aceita CNPJ de qualquer unidade | sim | sim / não |
| Spec Q-14 + ADR Q-11 | Desfazer unificação (spec: sem desfazer; ADR: desfazer enquanto não há registros novos) | desfazer só enquanto o parceiro unificado não tiver registros novos, com backup antes da primeira | sem desfazer / desfazer em 7 dias / a recomendação do ADR |
| ADR Q-7 | Conflitos que bloqueiam unificar (mesma safra fechada, contrato de parceria entre os dois, Funrural diferente) | bloquear e listar | bloquear / escolha automática |
| ADR Q-12 | Compradores adicionais que viram unidades saem do contrato | sim | sim / não |
| Spec Q-15 | Exposição de crédito | só mostrar agora; limite depois | mostrar / limite que avisa ou bloqueia |
| Spec Q-16 | Quem gerencia grupos econômicos | permissão de editar parceiro | editar parceiro / só dono |
| ADR Q-6 | Grupo econômico agora ou depois (spec planeja na fatia 5) | depois (S13) | agora / depois |
| ADR Q-9 | Assistente cadastra e edita unidades com confirmação, nunca unifica | sim | sim / não |

Divergências menores spec × ADR (o Arquiteto e o PO alinham sem você, salvo objeção): IE única por estado × chave (documento, IE); "removida" × "arquivada"; unidade de CPF com ou sem documento; nome da unidade padrão = nome do parceiro × "Principal".

## F. Confirmações rápidas

- #71: você falou "#71 (crédito do cliente)". No backlog, #71 é "contrato de venda com vários CNPJs compradores"; o crédito do cliente está na ADR 0024 (fatia do #71). Confirmo que é esse crédito do cliente da ADR 0024?
