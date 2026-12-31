# Voice and tone, glossary, and standard strings (section 11)

## 11. Voice and tone

The reader is a clerk, a scale operator, an owner, or a farm manager. They know their business and not the system's insides.

- **pt-BR, "você," sentence case.** Short sentences. One idea per sentence. Plain verbs: "Salvar", "Remover", "Adicionar".
- **Use the business's words.** Never IT words ("token", "sessão expirada por timeout", "payload", "erro 500", "registro" for a partner).
- **Buttons are verb + object** in the infinitive: "Cadastrar parceiro", "Adicionar membro", "Criar chave", "Receber código", "Entrar". An action keeps its name through the whole flow: the button "Remover", the dialog "Remover o parceiro…?", the toast "Parceiro removido.".
- **Errors say what to do,** not who erred: "Informe o nome." not "Nome obrigatório" or "Você esqueceu o nome". No apologies, no "Ops", no "Erro!", no exclamation marks, no emojis. An error with a cause and a fix says both: "Sem conexão com o servidor. Confira a internet e tente de novo."
- **Empty states are invitations:** what this is, why it is empty, the first step.
- **Confirmations state the consequence** and name the button after the action.
- **Success is brief:** "Alterações salvas." Not "Operação realizada com sucesso!".
- **Numbers with units, dates in the Brazilian form,** always.
- **A harvest's name inside a sentence is written with `harvestText`** (`src/lib/records/harvests.ts`), which leaves the word "safra" out when the name already starts with it: "Fechamento da safra Soja 2025/26", "Fechamento da Safra 2025/26". A label and its value ("Safra: Safra 2025/26") stay as they are.
- **Never reveal who has an account** on the public screens (the API answers the same either way; so does the text). One exception is the API's own contract (Q5): sign-up says which of the e-mail, the celular, or the document is already taken (`screens/party/sign-up.md`).
- **Placeholders** are examples ("nome@empresa.com.br", "(14) 99999-9999"), never instructions.
- **Time words:** "agora há pouco" is not used; show dates.
- **Two alarm texts are written in capitals, exactly as the owners asked (Q149):** "SEM CAIXA — NÃO RECEBA" and "RISCO — você paga antes de receber" (the receiving-capacity panel, 6.25). They are the only strings of the system in capitals; every other label, title, and button keeps sentence case (2.2). They are typed in capitals in the source, not made capital by CSS, and each stands for an action to stop or a risk to avoid.
- **A message that a screen starts is promised, not delivered.** A screen that starts a message says it **will be sent** ("O código será enviado por WhatsApp.") and never that it arrived; it names the recipient only when the response says who it is. A notice of the bell says where it shows and what a person needs to see it ("O aviso aparece no sininho do sistema, para quem aprova e pode ver os pedidos."), never the name of who gets it.

### Rules from the screen-text review of 2026-12-15 (user)

They hold for every text, current and future.

1. **"Não cobrado" is the record or status name; "Não cobrar" is the action** (button, dialog, permission). Always written with the capital N.
2. **"antes", not "primeiro",** when a text asks for a prior action: "Estorne o Não cobrado antes.", "Feche 10/2026 desta conta antes." ("Primeiro mês a fechar" is a label, not a request for a prior action, and stays).
3. **"mês", not "período",** in every text of the period close: "O mês {MM/AAAA} está fechado na empresa {nome}. Lançamentos entre empresas precisam do mês aberto nas duas."
4. **Quotes inside a text the user reads are curly, “ ”,** never « » (the docs' straight quotes only delimit a text in a spec).
5. **Every text with a number {n} has a singular form:** "1 diferença" / "3 diferenças", "1 ticket" / "3 tickets", "1 lançamento lido" / "5 lançamentos lidos".

### Glossary

| Use | Do not use | Notes |
|---|---|---|
| Companhia | empresa, conta (as in company) | in sentences about the person's own account, "conta" is right |
| Conta | usuário, login (as a noun) | "sua conta", "uma conta confirmada"; a person without e-mail has a conta with only the celular, so the screens never assume an e-mail |
| Pessoa, membro | usuário | "membro" when it is about the company |
| Dono | administrador, admin | |
| Restringido | limitado, comum | the role with chosen permissions |
| Permissão | acesso, privilégio | |
| Parceiro | contato, cliente/fornecedor (as a generic word) | types: Cliente, Produtor, Transportadora, Cerealista, Motorista, Corretor, Fornecedor, Funcionário |
| Fazenda, Cerealista | tipo de empresa, perfil | the company kind |
| Código de acesso, código | senha, token, OTP | there is no password |
| Sessão, sessões | login ativo | "Minhas sessões" |
| Sair | deslogar, logout | "Sair" ends this session; "Sair de todos os dispositivos" ends all |
| Deixar a companhia | sair da companhia | leaving a company; "Sair" is only for the account |
| Chave de integração | API key, token de API | "revogar" a key |
| Remover | excluir, deletar | partner, member, company, and the person's own account ("Remover minha conta"). "Apagar" is kept for a permanent erase (purge), which had no screen in the foundation and now has one for the company (see "Apagar a companhia" below) |
| Saca, sc | saco | 60 kg |
| Dividir entre contratos, "Dividir ticket", divisão; alocado, não alocado (quantities); the sale's status "Alocada", "Parcialmente alocada", "Não alocada"; "Acima do contrato"; "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão." (#121, approved 2026-12-01 17:40) | rateio, distribuição, split, alocação (on screen) | one ticket's sale split by quantity across sale contracts; "alocação" is the docs' and the API's word, the screen says "divisão" and "parte do contrato" |
| Safra, lousa, ticket, baixa, estorno | | as in the modules' glossaries |
| Vincular, vínculo, código da balança | associar, mapear, de-para, alias | linking what the scale registered (a producer, a product) to the system's registry |
| Lançar, relançar, desfazer o lançamento | postar, reprocessar, estornar (for a ticket) | what a ticket does in the stock; "estorno" stays for the stock's own reversal movement |
| Excluído na balança; estornar do estoque; manter no sistema; motivo da exclusão; refeito no ticket | cancelado, apagado, removido (for what the scale did), deletado | the user's words for a ticket the scale deleted: "excluído na balança" is the scale's act, "removido" stays the system's own remove (a person's action). Here "estornar do estoque" is the user's word for undoing the posting of such a ticket, as an exception to the row above; the other screens keep "desfazer o lançamento" |
| Pesagem avulsa | pesagem de terceiros | a third party's truck weighed by the company; never in the stock, never charged |
| Corrigir, Corrigido | editar o ticket, alterar o ticket | a ticket is corrected with a reason, and keeps the "Corrigido" mark |
| Tara, peso bruto, peso líquido, peso final | | final = net minus the discounts, exact to the gram; **the stock uses the final weight** ("líquido total" is the scale sheet's word and is not shown on screen); an exit has no discounts, so it takes its net weight; a ticket posted before the rule shows "Lançado pelo peso líquido (regra anterior)." |
| Conta a pagar, conta a receber | título, duplicata | `Title`; "Contas a pagar e a receber" when both |
| Parcela | prestação | one due date and one value of a conta |
| Número do contrato; sem número | código, referência, ID; sem código | the contract's number as the office writes it ("004/2026"), suggested by the system and changed by hand; "sem número" for a contract that existed before numbers and has not been given its real one (the system never invents it) |
| Corretor; comissão | agente, intermediário; taxa de corretagem, bônus | the partner who earns a commission on a contract (`broker`); what he earns. "Comissão por saca", "percentual", "valor fixo" are the three ways it is worked out. "A pagar, sem data" is a commission earned while no payment date is agreed |
| Imposto retido, retenção; Funrural | desconto, taxa, tributo (for what is withheld) | a tax the company withholds from what it pays a producer and pays to the government (the DARF); "retido na nota" is withheld and paid by the company, "na folha" is paid by the producer himself and the company withholds nothing. "Funrural" is the name the owner gives the tax |
| Padrão de classificação; laudo | tabela de qualidade, especificação | the limits the grain of a sale contract must respect, typed on each sale contract; the **laudo** is each load's own result, issued by the classifier, and is not the standard |
| Conta para pagamento; forma de pagamento; conta principal; titular | conta de recebimento, dados bancários (as the name of the record), conta padrão, beneficiário | one way to pay a partner (PIX, conta bancária, boleto, cheque, dinheiro), the one used by default, and who receives it when it is not the partner. Always "conta para pagamento", never the bare "conta", which is a conta a pagar or a receber |
| Etapa; Conferir | passo, fase, página; revisar, resumo (as the name of a step) | one screen of a form with steps (6.20), and its last look before saving. The two dialog flows of 6.4 still say "Passo" and change to "Etapa" in the conversion task (Q113) |
| Não cobrar, Não cobrado, estornar o Não cobrado; (a payable, W-2 (a)) dívida perdoada pelo credor (#140) | perdoar, anular, cancelar a conta, dar baixa sem pagar, quitado (for a conta not charged) | giving up a charge is the owner's decision, with a reason; it is not a baixa (no money, no account) |
| Registrar doação, Doação, estornar a doação (a quirera debt, #160) | não cobrar, perda | quirera owed that the owner gives up; the same act as Não cobrar, which stays the word for grain |
| Baixa, dar baixa, estornar a baixa | pagamento (as a record), liquidar | the settlement of a parcela; "estornar a baixa" undoes it |
| Conta de outra companhia; acerto entre companhias; "Contas entre companhias" | conta compartilhada, conta de outra empresa, conta intercompany | #78: an account another company of the same owner offers; the debt between the two companies that a payment with it creates |
| Conta bancária, caixa, cartão; "Contas e caixa" | cartão corporativo, conta cartão | where the money is (a cartão is the company's card, an account of kind `card`, #78); a "conta" with no more words is a conta a pagar or a receber, so the screens say "conta bancária" or "caixa" when they mean these |
| Lançamento | movimentação | money in or out of an account |
| Lousa, lançar a lousa; lousa de hoje | cotação, tabela de preço; cotação de hoje | the price per saca the company posts for a grain, from a moment on; "lousa de hoje" is the lousa in effect now. A **cotação** is a store's price quote of a purchase request (below), never the lousa |
| Adicional | ágio, prêmio | what is added over the lousa in a purchase, per saca |
| Contrato de compra, contrato de venda | pedido | each is for one safra |
| Preço fixo, a fixar | | a contract's pricing |
| A prazo, por fixação, sobre rodas | | a contract's payment modality |
| Fixação, fixar | | the producer (purchase) or the buyer (sale) closing a price |
| Coberto, descoberto, sem destino | | how much of a contract is linked to the other side; "sem destino" is the purchase contract's word |
| Mais venda do que compra; Mais compra do que venda; Equilibrado; sem venda | descoberto, excesso | the situation of the contracts' totals (#70): the sum of sale contracts against the sum of purchase contracts, per safra and product; not the coverage by links |
| R$ parcial; sem preço | incompleto | the reais figure that counts only the sacas that already have a price; the rest is named "{x} sc sem preço" |
| Margem bruta | lucro | gross: no freight, drying, taxes, or cost of the terms |
| Retirada | saída do produtor | the producer taking his own grain out of the warehouse |
| Taxa de secagem e limpeza; acréscimo da retirada | | the fee per saca of a withdrawal; what a producer pays over the lousa for grain he buys to withdraw |
| Contrato de serviço; "Contratos de prestação de serviço" (titles and the tab) | contrato de limpeza, contrato de secagem, contrato de armazenagem | #84 (provisional): what the company bills a client for cleaning and drying grain that is not its own. It is never a "Compra" nor a "Venda", and it is named "Contrato de serviço 001/2026 · Prado Cereais" with the badge **Serviço** |
| Medição; gerar medição; estornar a medição; confirmada, estornada | fatura, nota, boleto, fechamento; faturar | the bill of a set of tickets of a service contract, frozen when confirmed; each one makes a conta a receber. It is never a "nota" (that is the fiscal one) |
| Cobrar, cobrado, não cobrado; volume cobrado, valor cobrado, "A receber" (the open amount of a service contract) | faturado; "Em aberto" for that amount | "Aberto" is the situation of the contract, so its open amount is "A receber" |
| Cliente (of a service contract); vincular, desvincular, "Sugerir tickets" | tomador, contratante; associar, importar | the partner whose grain is cleaned and dried; "vincular" is the module's word for linking a ticket |
| Peso usado na cobrança: "Peso líquido, antes dos descontos" and "Peso final, depois dos descontos" | base de cálculo, peso base | which weight of the ticket a service contract bills |
| Por saca, por tonelada, por ponto de umidade; umidade base; pontos | tabela de umidade, faixa de umidade | how each service is charged; the points are the moisture above the base, proportional (18,5% over 14% is 4,5 pontos) |
| Isenção da taxa de secagem e limpeza (automatic since W1, 2026-12-01: "Sacas medidas", "Sacas retiradas isentas", "Saldo de isenção", "Isenção vale até", "Taxas de retirada a cobrar", "Aprovar", "Dispensar"; "Isenta taxa de retirada" and "Isenta até" are retired); "Reabrir contrato"; "Não cobrável" (a ticket whose moisture the system cannot bill) | sem taxa, desconto na retirada | the option that makes the client's withdrawals of the contract's product leave without the drying and cleaning fee |
| Compra de insumos; nota; conta a pagar (as the two kinds of expense) | compra de material; despesa de estoque | supplies bought from a supplier, from its nota. An input purchase enters the stock (gasoline into the farm's tank); a plain conta a pagar does not (gasoline into a car) |
| Frete, CIF, FOB | | the freight of a trip; who pays it |
| Categoria, despesa, receita | setor, centro de custo | what a conta or a lançamento is for |
| Nota fiscal, nota; NF-e, CT-e | fatura, documento fiscal (as a generic word) | "nota" in sentences, "nota fiscal" in titles; "emitida" is the one the company issues, "recebida" the one it keeps |
| Emitir nota fiscal | gerar nota, faturar | issuing the note of a sale; the button of a sale |
| Reenviar nota | reprocessar, retransmitir | sending a rejected note again, with the same number |
| Cancelar nota | anular | canceling an authorized note, with a reason; the dismiss button is "Voltar" |
| Rejeitada, Denegada, Autorizada, Processando | recusada (for a SEFAZ answer), em análise | the situations of an issued note; "a SEFAZ recusou" is allowed in a sentence |
| SEFAZ | receita, governo | the tax authority that authorizes the note |
| DANFE, XML, chave de acesso, protocolo | espelho, arquivo da nota (for the XML), código da nota | the files and identifiers of a note |
| Homologação, Produção | teste, ambiente de teste (as the name) | the environment of the notes; "nota de teste, sem valor fiscal" explains homologação |
| Certificado digital, certificado A1 | token, assinatura | the file (`.pfx`) that signs the notes; "certificado" alone in short sentences |
| Perfil fiscal (of the company), Perfil fiscal de cliente | tipo de cliente (as the name of the record) | the company as the issuer; and a kind of customer for taxes. The grid says "Tipo de cliente" as a column title |
| Regra fiscal, natureza da operação, CFOP, NCM | regra de imposto, tabela de impostos | the accountant's data for a note; the screens never suggest values |
| Dentro do estado, fora do estado | interna, interestadual | the destination of a sale for a tax rule |
| Apagar a companhia; apagar os dados | excluir, deletar | the permanent end of a company, after the .zip; "Remover a companhia" is the earlier step that keeps the data |
| Pedido para apagar | solicitação de exclusão | the request an owner makes and confirms with a code |
| Dados exportados, arquivo .zip | backup | the file with a company's data that the owner downloads for 30 days |
| Tarefa; número da tarefa (nº 12) | atividade, chamado, ticket | **"Ticket" is the scale's word.** A task is what someone must do, for whom, by when |
| Responsável; quem pediu | executor, solicitante, dono (for a task) | the people of a task; "dono" is the role of a member. In a purchase request the typed names are "Solicitado por" and "Quem comprou" (below) |
| Prazo; concluída em | deadline, data limite | a task's deadline. The **prazo do comprador** and the **prazo do produtor** (below) are the business days each side takes to pay: another thing |
| Status: A fazer, Em andamento, Concluída, Cancelada | pendente, aberta (as a status) | "Abertas" names A fazer and Em andamento together; "Pendente" is only for a routine's run of today |
| Situação: Em dia, Vence hoje, Atrasada, No prazo, Com atraso | vencida (for a task), em atraso | computed from the deadline; the days are written beside it ("Atrasada · 2 dias") |
| Cancelar tarefa; reabrir | excluir, apagar | a task is never deleted; canceling needs a reason; the dismiss button of that dialog is "Voltar" |
| Anotações | observações (for a task's notes) | the task's own notes, so they are not mixed with the observations of the vistoria (Q134) |
| Área; setor | grupo, local, departamento | in `tasks`, an área holds setores and the round goes by setor. "Área" is also the size of a talhão (`farming`, 7.13): the two never meet on a screen |
| Vistoria; observação; ponto | ronda, inspeção, ocorrência, local | "vistoria" is the daily walk and its report; an observação is what is recorded; the ponto is where in the setor ("telhado"). "Ponto" is also the time clock (`staff`, below) and the "pontos retirados" of the drying log: three meanings in three modules, never on one screen |
| Situação de uma observação: OK, Feito, Leve, Média, Grave | gravidade, prioridade, severidade | five words, as the sheet has them; "prioridade" belongs to tasks |
| Nota do setor ("Nota 3,5 de 5") | pontuação, score | starts at 5 and loses 0,5, 1, or 2 per Leve, Média, Grave, down to 1 |
| Falta visitar; visitado | pendente, atrasado | the setor passed its frequency without an observation |
| Rotina; execução; lista de itens | checklist, tarefa recorrente, instância | a rotina is made of itens; each day it is due is an execução |
| Pendente, Não feita, Feita | aberta, atrasada, concluída (for a run) | the states of an execução |
| Relatório do dia; quem recebe | boletim, resumo diário | the report of the vistoria and its recipients |
| Foto, vídeo; "Tirar foto", "Gravar vídeo", "Escolher da galeria" | imagem, mídia, anexo | |
| Funcionário | empregado, colaborador, trabalhador | the person who works for the company; his data is in Parceiros with the type Funcionário. The operator of a drying shift is a member of the company, not a funcionário record |
| Registrado (CLT); Diarista | CLT (alone), temporário, freelancer, avulso | the two kinds of funcionário; a diarista is paid per day worked. The kind never changes |
| Função | cargo | what he does ("Operador de secador"); not the sector (`tasks`) |
| Admissão; Início (a diarista) | contratação | the first day; a diarista's is his "Início" |
| Desligar; Desligado; Fim (a diarista) | demitir, dispensar, encerrar | the termination is recorded with his last day of work. A diarista is desligado only when he will not come back |
| Dar acesso; acesso pelo celular | convidar, liberar, criar login | giving the account of the person the access to the company; it isn't an invitation |
| Convidar para bater o ponto; Convidado, Cadastrado, Pronto para bater ponto; Liberar o ponto | convite enviado, pendente, ativar | only for an employee's time clock (`staff/time-clock-invite.md`): the manager sends the message himself, so no text says that it was sent or delivered |
| Ponto; marcação; Registrar ponto | batida, registro (for a punch), ponto eletrônico | "ponto" is the clock and "marcação" is each punch; the employee's button is "Registrar ponto" |
| Entrada; Saída (of a punch) | início, fim, chegada (for a punch) | the two ends of a pair; the system decides which, by order. The stock's Entrada and Saída (6.9) are other records |
| Jornada com mais de 12 horas | jornada excedente, hora extra | a pair over 12 hours: a mark to check, not an overtime and not an error |
| Marcação incompleta; Em andamento | falta, erro | an Entrada with no Saída: open for less than 24 hours is "Em andamento" |
| Ajustar; incluir, alterar, desconsiderar uma marcação; Ajustado; Desconsiderado | corrigir, editar, apagar, excluir (a punch) | a manager's change of the clock, always with a reason; the original stays |
| Folha de ponto; Fechar o mês; Reabrir o mês | espelho de ponto, REP, relógio de ponto, bloquear | the monthly sheet that is printed and signed; "REP" is never used (the system is an internal control, not a REP-P) |
| Declaro que as marcações acima correspondem à minha jornada de trabalho neste mês. | | the exact sentence on the sheet |
| Diária; dias pagos; meia diária | dia de serviço, jornada (for a payment) | a diarista's payment, with the days it pays; half days are allowed |
| Adiantamento (vale) | antecipação | an advance is a payment of its own; nothing is deducted |
| Pagamento a funcionário; mês de referência | folha de pagamento, holerite, contracheque | the system records what is paid and computes no payroll |
| Pedido de compra; número do pedido (012/2026) | requisição, solicitação, ordem de compra | what someone needs to be bought; **not** "Compra de grão" (the producer's) nor "Compra de insumos" (the supplier's nota). The menu entry "Compras" holds the first and the grain ones as two tabs |
| Solicitado por; quem comprou | requisitante, comprador (as a field name) | typed names, not members; the screen fills them with the member's name |
| Cotação; loja | orçamento, fornecedor (for the store) | a store's prices for the request, typed; the **fornecedor** is the partner of the expense. Never the lousa |
| Preço por unidade; mão de obra | preço do serviço (as the label), instalação | the two unit prices of a quote; "mão de obra" is the user's word for the service |
| Menor preço | melhor preço, mais barato | the quote with the lowest total, marked only with two quotes or more |
| Cotação não é obrigatória; compra sem cotação | compra direta, sem orçamento | a purchase or a choice with the store and the value typed |
| Escolher loja; marcar compra | selecionar, confirmar compra, comprar (as the button) | "escolher loja" sends the choice to approval; "marcar compra" says the purchase happened (the system does not buy) |
| Desfazer escolha; desfazer compra | cancelar escolha, estornar compra | "estornar" is the stock's word; a purchase is undone while it has no expense |
| Exigir aprovação; aprovar; não aprovar; Aprovado; Não aprovado | reprovar, rejeitar, recusar | the owner's rule and the approver's two answers |
| Cancelar o pedido; motivo do cancelamento | excluir, apagar | a request is never removed; **in this module "Cancelar" means only this**, so every dialog's dismiss button is "Voltar" |
| Falta lançar; Lançar despesa; Despesa desfeita | pendente, a lançar, registrar despesa | a bought request whose expense is not in finance; "lançar" here is the sheet's word for entering it, not a «lançamento» of an account |
| Pago; Cotado | despesa (as the value), lançado; orçado | "Pago" is the expense's value, always shown with what was bought: "Pago R$ 400,00 · Loja B, cotação de R$ 410,00" or "…, R$ 380,00, sem cotação"; "Cotado" is the quote's value of what was chosen |
| Posição da safra | relatório da safra, resumo da safra | the live result of one safra: what was bought and sold, at what average prices, the gain per saca, the coverage, and whose grain is in the silo |
| Comprado, vendido; sem preço | adquirido, faturado | "sem preço" is a purchase or sale still waiting for a price; it counts in the quantity and stays out of the average |
| Preço médio de compra, preço médio de venda, ganho por saca, resultado bruto | margem, lucro (for the safra) | gross: before the Funrural, without freight, drying, or commissions; a loss is "Prejuízo" |
| A entregar em contratos de venda, a receber em contratos de compra | | what the open contracts still have to deliver and to receive |
| Faltam X sc para cobrir as vendas; X sc sem destino; Coberto | descoberto (as a sentence) | the coverage of the sales; "sem destino" is grain beyond the sales |
| Da casa, terceiros | próprio, de fora | the owners of the grain in the silo: the company and the sócios, and everyone else |
| Sócio | dono (for the person who holds shares), acionista | a partner whose grain is the house's; the sócios are set in the finance settings |
| Fechar safra; fechamento; reabrir | encerrar a safra, fechar o ano | the closing keeps the position of a safra as it was; "reabrir" takes the closing out of force and keeps it in the history |
| Sobra técnica; sobra já lançada | quebra, diferença de estoque | the grain that went out beyond what the stock held (loads of the company's own stock the stock refused); "já lançada" is the sobra recorded by a closing that was reopened |
| Resultado parcial; Parcial | incompleto | a closing made with purchases or sales still without a price |
| Capacidade de recebimento; "Você ainda pode receber" | limite de compra, capacidade da balança | how much grain the company can still take from third parties with the money it has and will receive |
| Caixa; a receber; a pagar a produtores; grão de terceiros | saldo, contas (for the panel's four lines) | the four lines of the capacity |
| Folga; dia útil | margem de prazo; dia corrido | the difference between the buyer's term and the producer's, in business days (Monday to Friday, no holidays) |
| Prazo do comprador, prazo do produtor | prazo de recebimento, prazo de pagamento (alone) | the business days each side takes to pay (not a task's prazo) |
| Talhão | lote, gleba, pivô, área (as the plot) | a plot of the farm; "área" is its size (hectares, alqueires) |
| Propriedade; fazenda | sítio, unidade | a propriedade is optional; "Fazenda" is also the company kind, so the screens say "propriedade" for the part and "fazenda" only in sentences |
| Plantio; "o talhão numa safra" | cultivo, semeadura | one talhão in one safra: the thing applications, colheitas, and expenses point to |
| Safra; tipo da safra: 1ª safra (verão), 2ª safra (safrinha), 3ª safra (inverno) | colheita (for the safra), ciclo | the type is optional; "colheita" is the grain harvested |
| Aplicação; operação (Plantio, Adubação, Pulverização, Abastecimento, Outra) | pulverização (for any application), serviço | what was put on a talhão; the operation is optional |
| Dose; "dose por alqueire", "dose por hectare" | quantidade por área, taxa | the quantity per area, as typed; "Quantidade usada" is what leaves the stock |
| Bomba; área por bomba; dose por bomba | tanque, carga do pulverizador | one load of the sprayer; "Q/bomba" on their sheet |
| Alqueire paulista, "alq. paulista" (alqueirinho, 2,42 ha); alqueire mineiro, "alq. mineiro" (alqueirão, 4,84 ha); hectare, "ha" | alqueire (alone), geira | the nicknames are explained in the unit list, and the abbreviated form is used in the tables |
| Lançada no estoque; Lançar de novo; Cancelar aplicação | aprovada, reprocessar, estornar (for an application) | the word "lançar" of the stock row above, for an application; "estorno" is the stock's own movement; an application is canceled |
| Colheita (a carga); peso líquido, peso final | produção, romaneio | a load typed from the cerealista's ticket; the productivity uses the peso final |
| Produtividade; "sc/ha", "sc/alq. paulista"; custo por saca; custo do talhão | rendimento, performance | sacas of 60 kg per area; the cost of a talhão in a safra |
| Secagem; secador; silo | secadora, armazém | the cerealista's dryer and its silos |
| Custo da secagem e limpeza; "O que entra no custo" | gasto, despesa da secagem | the cost per saca of drying and cleaning, compared with the fee |
| Turno: Dia (07:00 às 19:00), Noite (19:00 às 07:00); ficha | período, plantão, folha | the two shifts and the sheet of a shift |
| Leitura; umidade de entrada, umidade de saída; pontos retirados; temperatura 1, 2, 3 | medição, registro (for a reading), pontos removidos | one line of the sheet; the points are the difference of the moistures |
| Operador; ajudante | funcionário, auxiliar | who ran the shift (a member of the company); the helper is a typed name |
| Lenha (metro estéreo) | madeira | firewood is bought by the metro estéreo; its bills go in an expense category |
| Câmera | câmera de segurança, CFTV, dispositivo | the module's UI name (A2); the menu group is "Monitoramento" |
| URL da câmera, URL para colar na câmera | link, endereço RTMP, stream URL | what is pasted in the camera's panel; it carries the key and is shown once |
| Chave da câmera; gerar nova chave | senha da câmera, token, segredo | the camera's own administrator password is "senha de administrador" (checklist), never the key |
| Online, Offline | conectada, desconectada, ligada, desligada | as the badges; "Offline há 25 min" |
| Ao vivo; assistir | stream, streaming, transmissão ao vivo (as a button) | "Assistir" is the button; "Ao vivo" the tab and the badge; "transmissão" only in "Transmissão" (the details) |
| Fluxo extra, fluxo principal | substream, sub stream, main stream | the camera's two streams, as the Intelbras panel names them |
| Servidor de vídeo | MediaMTX, media server, VPS | the system's side; "avise quem cuida do sistema" when it is down |

### Standard strings

| Context | Text |
|---|---|
| Save | "Salvar" · pending "Salvando…" · toast "Alterações salvas." |
| Cancel | "Cancelar" |
| Steps of a form (6.20) | "Etapa {n} de {total}" · "Voltar" · "Continuar" · "Conferir" · "Confira os dados. Ainda não foi salvo nada." · "Voltar à conferência" · "Recuperamos o que você digitou." · "Começar de novo" |
| Retry | "Tentar de novo" |
| Clear filters | "Limpar filtros" |
| Loading (hidden text) | "Carregando…" |
| Required field empty | "Informe {o/a} {campo}." |
| Not informed | "—" (hidden text "não informado") |
| A value too large to show | "Valor muito grande" (7.12) |
| Yes/no values | "Sim" / "Não" |
| Count | "1 parceiro" / "134 parceiros" |
| Page size | "Linhas por página" |
| Pager | "{início}–{fim} de {total}" · "Anterior" · "Próxima" · "Página {n} de {total}" |
| Menu | "Abrir ou fechar o menu" |
| Skip link | "Ir para o conteúdo" |
| Dismiss button of a confirmation whose action is named "Cancelar…" | "Voltar" |
| A figure read live | "Atualizado às 14:32" · button "Atualizar" · pending "Atualizando…" |
| A live read that failed, with old figures kept | "Não foi possível atualizar" · "Os números abaixo são de 14:32. Confira a internet e tente de novo." |
| Missing figure by cause (6.24) | "sem compras com preço" · "sem vendas com preço" · "sem preço de compra e de venda" · "Não calculado" |
| A person removed from the registry (a purged partner), as a name | "Pessoa removida" |
| Success of a registration or change (examples of 6.8's "brief" rule) | tasks: "Tarefa registrada." · "Tarefa iniciada." · "Tarefa concluída." · "Tarefa cancelada." · "Tarefa reaberta." · "Observação registrada." · "Rotina concluída." · "Foto removida." · "Vídeo removido." — staff: "Funcionário cadastrado." · "Funcionário desligado." · "Desligamento desfeito." · "Acesso dado a {nome}." · "Acesso removido." · "Vínculo desfeito." · "Funcionário removido." · "Marcação incluída." · "Marcação alterada." · "Marcação desconsiderada." · "Mês fechado." · "Mês reaberto." · "Pagamento registrado." · "Pagamento cancelado." · "E-mail adicionado." — procurement: "Pedido 012/2026 registrado." · "Cotação registrada." · "Cotação corrigida." · "Cotação removida." · "Loja escolhida." · "Compra marcada." · "Compra marcada e conta criada." · "Compra aprovada." · "Compra não aprovada." · "Escolha desfeita." · "Compra desfeita." · "Pedido cancelado." — harvest: "Safra fechada." · "Safra reaberta." — farming and drying: "Talhão cadastrado." · "Propriedade cadastrada." · "Plantio adicionado." · "Plantio removido." · "Aplicação registrada." · "Aplicação enviada de novo ao estoque." · "Cancelamento pedido ao estoque." · "Aplicação cancelada." · "Colheita registrada." · "Colheita removida." · "Secador cadastrado." · "Silo cadastrado." · "Turno aberto." · "Turno removido." · "Leitura salva." · "Leitura removida." · "Desconto marcado como umidade." · "Desconto desmarcado." |
