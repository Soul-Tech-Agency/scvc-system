# Textos para aprovar (lista de 16/12/2026)

Todos os textos das telas marcados como "proposto" ou "(S)" que ainda não foram aprovados. Os números T-1, T-2... valem só para esta lista (já existe um "T-1" antigo, aprovado, no #126). Para responder: "aprovo todos", ou "aprovo todos menos T-x, T-y", com o texto novo dos que mudarem.

Entre chaves `{...}` fica o que o sistema preenche (nome, valor, data).

## 1. Encontro de contas: registrar (#126)

| Nº | Texto | Onde aparece |
|---|---|---|
| T-1 | "A partir de {data}, a emissão da conta mais nova." | dica sob "Data do acordo" |
| T-2 | "O valor passa do que está em aberto em uma das contas." | erro do campo Valor |
| T-3 | "A data do acordo não pode ser depois de hoje." | erro da data |
| T-4 | "A data do acordo não pode ser antes da emissão das contas." | erro da data |
| T-5 | "A foto passa de 10 MB. Escolha uma menor." | arquivo do acordo grande demais |
| T-6 | "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da empresa." | conta bloqueada para quem não é dono |
| T-7 | "Não se sabe quem lançou esta conta a pagar (ela é anterior a este controle). Este encontro de contas precisa ser feito por um dono da empresa." | conta bloqueada: autor desconhecido |
| T-8 | "Esta conta a pagar foi lançada por uma integração depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da empresa." | conta bloqueada: lançada por integração |
| T-9 | "Só um dono da empresa pode fazer este encontro de contas." | texto genérico de conta bloqueada |
| T-10 | "Obrigatório. Diga o que foi combinado. Se o acordo foi antes da data acima, escreva aqui quando foi. Não escreva dados pessoais." | ajuda do campo Motivo |
| T-11 | "Confira antes de registrar" | título da 2ª etapa |
| T-12 | "Registrar encontro" / "Registrando…" | botão de confirmar |
| T-13 | "Enviando o acordo…" | enquanto envia o arquivo |
| T-14 | "Encontro de contas registrado." | aviso de sucesso |
| T-15 | "Encontro de contas registrado e acordo anexado." | aviso de sucesso com arquivo |
| T-16 | "O encontro de contas foi registrado, mas o acordo não foi enviado. Tente de novo ou conclua e anexe o acordo depois." (enquanto não der para anexar depois: "…Tente de novo ou conclua.") | o arquivo falhou |
| T-17 | "Nenhuma conta para o encontro" / "{Parceiro} precisa ter uma conta a receber em aberto para um encontro com esta conta a pagar." (na conta a receber: "…uma conta a pagar em aberto para um encontro com esta conta a receber.") | nenhuma conta para compensar |
| T-18 | "Escolha uma data de um mês aberto ou peça a um dono para reabrir o mês." | data em mês fechado |
| T-19 | "Os dados deste parceiro foram excluídos a pedido do titular; não é possível fazer um encontro de contas com ele." | parceiro com dados excluídos (LGPD) |
| T-20 | "Você não tem permissão para fazer um encontro de contas." | sem permissão |
| T-21 | "Uma das contas mudou desde que você abriu. Atualize e tente de novo." | outra pessoa mexeu na conta |
| T-22 | "Uma das contas não existe mais." | conta removida enquanto a tela estava aberta |

## 2. Encontro de contas: estornar (#126)

| Nº | Texto | Onde aparece |
|---|---|---|
| T-23 | "As duas contas voltam a ficar em aberto em {R$}. O encontro continua no histórico, com o estorno." | corpo do diálogo, depois da frase já aprovada |
| T-24 | "Estornando…" | botão enquanto estorna |
| T-25 | "Encontro de contas estornado. As duas contas voltaram a ficar em aberto." | aviso de sucesso |
| T-26 | "Este encontro de contas já foi estornado." | alguém estornou antes |
| T-27 | "Só o dono da companhia pode estornar o encontro de contas." | sem permissão |
| T-28 | "O encontro é de {mês/ano}. Um dono precisa reabrir o mês antes de estornar." | mês fechado |
| T-29 | "O parceiro pediu a exclusão dos dados. O motivo que você escrever não será guardado: o estorno fica registrado com "Removido a pedido do titular"." | aviso, parceiro com dados excluídos |
| T-30 | "Dados de parceiro excluídos a pedido do titular" | nome da ação no histórico |

## 3. Encontro de contas: na página da conta (#126)

| Nº | Texto | Onde aparece |
|---|---|---|
| T-31 | "Encontro de contas: {R$}" | selo no topo da conta |
| T-32 | "dos quais por encontro de contas: {R$}" | linha sob "Pago" / "Recebido" |
| T-33 | "inclui {R$} por encontro" | linha na parcela |
| T-34 | "Pago por encontro de contas: {R$}" | parcela, no celular |
| T-35 | "Compensado com outra conta" | quando a pessoa não pode ver a outra conta |
| T-36 | "Encontro de contas não movimenta conta bancária nem caixa." | nota sob a tabela de baixas |
| T-37 | "Anexar acordo" / "Acordo: ver ({n})" | baixa do encontro |
| T-38 | "Operação desfeita no estoque com encontro de contas ativo: confira o encontro." | aviso na conta e em cada item de "Para conferir" |

## 4. Encontros de contas: aba "Para conferir" (#126)

| Nº | Texto | Onde aparece |
|---|---|---|
| T-39 | "{n} operação desfeita no estoque tem encontro de contas ativo. Veja em Para conferir." / "{n} operações desfeitas no estoque têm encontro de contas ativo." | aviso na aba Encontros |
| T-40 | "Operações desfeitas no estoque cuja conta tem encontro de contas ativo. Nada foi estornado sozinho: confira o encontro e, se for o caso, peça a um dono para estornar." | descrição da aba |
| T-41 | "Ver o encontro" | botão de cada item |
| T-42 | "Conferido" | botão do dono e selo |
| T-43 | "Marcar como conferido?" / "Fica registrado com o seu nome e a data. A operação sai desta lista. O encontro e as contas não mudam." | diálogo |
| T-44 | "Marcar como conferido" / "Marcando…" | botão do diálogo |
| T-45 | "Operação marcada como conferida." | aviso de sucesso |
| T-46 | "Conferido por {nome} em {data}." | item já conferido |
| T-47 | "Nada para conferir" / "Quando o estoque desfizer uma operação cuja conta tem encontro de contas ativo, ela aparece aqui." | lista vazia |
| T-48 | "Nenhuma operação conferida ainda." | filtro "Conferidos" vazio |

## 5. Encontros de contas: a lista (#126)

| Nº | Texto | Onde aparece |
|---|---|---|
| T-49 | "Encontros de contas" | item do menu lateral, em Financeiro |
| T-50 | "Conta a pagar lançada por outra pessoa" · "Conta a pagar lançada pela mesma pessoa que fez o encontro" · "Autor desconhecido" · "Sistema" · "Integração" | opções do filtro "Encontros por autor" |
| T-51 | "Mesma pessoa: só um dono pode fazer este encontro. Autor desconhecido: a conta é anterior ao registro de quem a lançou." | ajuda sob o filtro |
| T-52 | "Mesma pessoa" (para leitor de tela: "A mesma pessoa lançou a conta a pagar e fez o encontro") | selo na linha |
| T-53 | "Nenhum encontro de contas ainda" / "Quando um parceiro deve e tem a receber da companhia, você pode acertar uma conta contra a outra, sem mexer em conta bancária. Abra a conta do parceiro e escolha Mais ações, Encontro de contas." | lista vazia |
| T-54 | "Nenhum encontro de contas com estes filtros" | lista vazia com filtros |
| T-55 | "Exportando…" / "Arquivo exportado." / "Não foi possível exportar. Tente de novo." | exportar CSV |
| T-56 | "encontros-de-contas-{AAAA-MM-DD}.csv" | nome do arquivo |
| T-57 | "Você não tem permissão para ver os encontros de contas." | sem permissão |

## 6. Relatório de gastos: "Perdoado pelo credor" (#140)

Já aprovados e fora desta lista: o título "Perdoado pelo credor", a linha de ajuda e "Fora do total".

| Nº | Texto | Onde aparece |
|---|---|---|
| T-58 | "R$ {valor} no período" | valor do bloco no resumo |
| T-59 | "…, que não teve perdão" (com "—" no percentual) | comparação quando o período anterior não teve perdão |
| T-60 | "Por categoria, na tabela abaixo." | fim do bloco no resumo (tela) |
| T-61 | "Perdoado pelo credor, por categoria" | título da tabela |
| T-62 | "Perdoado no período" (impressão: "Perdoado (R$)") | coluna da tabela |
| T-63 | "Total perdoado" / "Total perdoado, sem pessoal" | linha de total |
| T-64 | "Compras de grão e impostos retidos perdoados não entram no total acima, como nos gastos." | frase sob "Fora do total" (tela e impressão) |
| T-65 | "Por categoria, na página 2." | fim do bloco no resumo (impressão) |

## 7. Revisão da balança (#126)

| Nº | Texto | Onde aparece |
|---|---|---|
| T-66 | "Encontro de contas" | etiqueta no ticket que tem encontro de contas |

## 8. Fechamento: lista dos meses (#129)

| Nº | Texto | Onde aparece |
|---|---|---|
| T-67 | "Último mês fechado no financeiro: {mês por extenso}" | descrição da página |
| T-68 | "Nenhuma conta para fechar" / "O fechamento confere cada conta com o extrato do banco, mês a mês. Cadastre as contas da companhia para começar." | página vazia |
| T-69 | "Meses do fechamento, do mais recente para o mais antigo" / "Abrir {mês por extenso}" | leitor de tela: tabela e link do mês |
| T-70 | "{n} meses." / "1 mês." | leitor de tela, ao trocar o ano |

## 9. Fechamento de um mês (#129)

| Nº | Texto | Onde aparece |
|---|---|---|
| T-71 | "Neste mês o estoque ainda não fica travado." | aviso (também no diálogo de fechar) |
| T-72 | "Depois do fechamento de {mm/aaaa}, uma nota deste mês foi cancelada na SEFAZ. O mês continua fechado. Avise o contador se a apuração dele precisa mudar." | aviso "Alterado após o fechamento" |
| T-73 | "Este mês está reaberto: notas, Funrural e folha voltam a aceitar alterações." (fazenda: sem "Funrural") | aviso de mês reaberto |
| T-74 | "Entra no fechamento a partir de {mm/aaaa}." | conta ainda não exigida |
| T-75 | "Falta o dono fechar." | conta pronta, para quem não é dono (também na conciliação) |
| T-76 | "(removida)" | conta removida que ainda entra no mês |
| T-77 | "Escolha o primeiro mês a fechar desta conta." | motivo do botão Fechar desligado (também na conciliação) |
| T-78 | Quadro "O que este mês trava", com mês fechado / aberto: Dinheiro das contas: "Travado: lançamentos, baixas e transferências de cada conta fechada" / "Trava conta por conta, quando a conta fecha"; Notas fiscais recebidas: "Travado: anexar, importar, alterar e remover notas deste mês" / "Trava quando o mês fecha"; Funrural: "Travado: a competência deste mês"; Folha de pagamento: "Travado: lançar ou corrigir a folha desta competência"; Encontros de contas e pagamentos entre companhias: "Travado: com data neste mês"; Estoque: "Travado: movimentos, tickets e aplicações deste mês" | quadro da página do mês |
| T-79 | "Nada foi fechado nem reaberto neste mês ainda." | histórico vazio |
| T-80 | "Nenhuma conta exigida neste mês" / "Nenhuma conta estava ativa em {mês por extenso}. Não há o que fechar." | mês sem contas |
| T-81 | "Contas exigidas em {mês por extenso}" | leitor de tela: tabela |
| T-82 | "Conta {conta} fechada." / "Mês fechado." | leitor de tela, depois da ação |

## 10. Conciliação de uma conta (#129)

| Nº | Texto | Onde aparece |
|---|---|---|
| T-83 | "Extrato enviado em {dd/mm/aaaa} por {nome} · {n} lançamentos" (um: "· 1 lançamento") | linha do extrato no topo |
| T-84 | "Informe o saldo do extrato." | botão Fechar desligado e erro do campo |
| T-85 | "Envie o extrato para conciliar." | botão Fechar desligado |
| T-86 | "Fechada em {dd/mm/aaaa} por {nome}." | conta fechada (também no diálogo de reabrir) |
| T-87 | "Saldos iguais" / "Não bate" | quadro "Diferença" |
| T-88 | "Do arquivo" | saldo do extrato lido do arquivo |
| T-89 | "Sugestão: {n} lançamentos" | linha com sugestões automáticas |
| T-90 | "{n} lançamentos repetidos no arquivo foram ignorados." (um: "1 lançamento repetido no arquivo foi ignorado.") | depois de enviar o extrato |
| T-91 | "Extrato {valor} · Sistema {valor}" | barra de conciliar |
| T-92 | "Escolha também um lançamento do sistema." / "Escolha também uma linha do extrato." | barra de conciliar |
| T-93 | "Escolha uma linha de um lado e uma ou mais do outro. Não dá para conciliar várias com várias." | barra de conciliar |
| T-94 | "Dá para conciliar até 50 de cada vez. Você escolheu {n} {no extrato / no sistema}." | barra de conciliar |
| T-95 | "Pode conciliar: extrato {valor}, sistema {valor}." | leitor de tela |
| T-96 | "Falta o dono contar." | conta sem extrato, para quem não é dono |
| T-97 | "Sem movimentos em {mês por extenso}" / "Nenhum lançamento nesta conta no mês. Se o saldo contado for igual ao saldo do sistema, você pode fechar." | conta sem movimentos |
| T-98 | "Só contas bancárias recebem extrato." | caixa e cartão (também no diálogo de configurar) |
| T-99 | "Informe o saldo contado." | erro do campo |
| T-100 | "Conciliado: {n} linhas do extrato com {m} lançamentos. Diferença {valor}." (um: "1 linha do extrato", "1 lançamento") | leitor de tela, depois de conciliar |
| T-101 | "Uma conciliação foi desfeita porque o lançamento mudou." | aviso ao recarregar |
| T-102 | "Use o arquivo OFX do Sicredi. O sistema compara com os lançamentos da conta e mostra o que falta." / sem permissão de enviar: "Peça a quem pode enviar extratos para enviar o arquivo." | conta ainda sem extrato |
| T-103 | "Tudo conciliado. Saldos iguais." | tudo conciliado |
| T-104 | "Nada falta no sistema." / "Nada falta no extrato." | um dos lados vazio |

## 11. Fechamento: os diálogos (#129)

| Nº | Texto | Onde aparece |
|---|---|---|
| T-105 | "Sem conexão com o servidor. Confira a internet e tente de novo." | falha de rede (o mesmo texto já é usado em outras telas) |
| T-106 | "Escolha o arquivo do extrato." | enviar extrato sem arquivo |
| T-107 | "Este extrato troca o que já foi enviado. As conciliações feitas à mão continuam quando a linha for a mesma no novo arquivo." | substituir extrato |
| T-108 | "Extrato enviado." / "Extrato substituído." | aviso de sucesso |
| T-109 | "{n} lançamentos lidos · {m} conciliados sozinhos" (um: "1 lançamento lido · 1 conciliado sozinho") | primeira visão depois do envio |
| T-110 | "Confirmo que este extrato é da conta {conta}" | caixa de confirmação do extrato em CSV (etapa 3) |
| T-111 | "Saldo do sistema e do extrato: {valor}." / "Saldo contado e do sistema: {valor}." | resumo no diálogo de fechar a conta |
| T-112 | "Isto também reabre:" e os itens ("{conta} em {mm/aaaa}", "O mês {mm/aaaa} (notas fiscais, Funrural, folha)") | reabrir a conta |
| T-113 | "Fica registrado quem reabriu e o motivo." | reabrir, quando só existe um dono |
| T-114 | "Conta reaberta." | aviso de sucesso |
| T-115 | "Essa conta já tinha sido reaberta." | alguém reabriu antes |
| T-116 | "Fechado em {dd/mm/aaaa}." | descrição de reabrir o mês |
| T-117 | "Esse mês já tinha sido reaberto." | alguém reabriu antes |
| T-118 | "Configurar o fechamento de {conta}" | título do diálogo |
| T-119 | "Escolha como a conta é conferida." | erro do campo |
| T-120 | "Os meses antes deste também ficam travados enquanto a conta tiver mês fechado. Feche os seguintes em ordem." | ajuda do "Primeiro mês a fechar" |
| T-121 | "A conta só é exigida a partir deste mês." | segunda frase da ajuda |
| T-122 | "Não dá para mudar com meses fechados. Reabra a conta antes." | campos travados |
| T-123 | "Salvar" / "Configuração salva." | botão e aviso de sucesso |
| T-124 | "Escolha depois de acertar os lançamentos antigos." | dica sobre o primeiro mês |

## 12. Ticket manual (#132)

Nenhum texto das telas do ticket manual está marcado como proposto: não há o que aprovar aqui.

## Pontos para olhar ao aprovar

1. **"dono da empresa" x "dono da companhia".** T-6 a T-9 dizem "dono da empresa"; T-27 diz "dono da companhia". Sugiro padronizar em um dos dois.
2. **T-102 cita o Sicredi.** Uma empresa com outro banco leria "Sicredi". Sugiro "Use o arquivo OFX do banco." ou o nome do banco da conta.
3. **"Estorne o encontro de contas antes."** já foi aprovado em 15/12 (Q-22 (encontro)), mas a tela da revisão da balança ainda o marca como proposto; não entra na lista.
