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
- **Never reveal who has an account** on the public screens (the API answers the same either way; so does the text). One exception is the API's own contract (Q5): sign-up says which of the e-mail, the celular, or the document is already taken (`screens/party/sign-up.md`).
- **Placeholders** are examples ("nome@empresa.com.br", "(14) 99999-9999"), never instructions.
- **Time words:** "agora há pouco" is not used; show dates.

### Glossary

| Use | Do not use | Notes |
|---|---|---|
| Companhia | empresa, conta (as in company) | in sentences about the person's own account, "conta" is right |
| Conta | usuário, login (as a noun) | "sua conta", "uma conta confirmada" |
| Pessoa, membro | usuário | "membro" when it is about the company |
| Dono | administrador, admin | |
| Restringido | limitado, comum | the role with chosen permissions |
| Permissão | acesso, privilégio | |
| Parceiro | contato, cliente/fornecedor (as a generic word) | types: Cliente, Produtor, Transportadora, Cerealista, Motorista |
| Fazenda, Cerealista | tipo de empresa, perfil | the company kind |
| Código de acesso, código | senha, token, OTP | there is no password |
| Sessão, sessões | login ativo | "Minhas sessões" |
| Sair | deslogar, logout | "Sair" ends this session; "Sair de todos os dispositivos" ends all |
| Deixar a companhia | sair da companhia | leaving a company; "Sair" is only for the account |
| Chave de integração | API key, token de API | "revogar" a key |
| Remover | excluir, deletar | partner, member, company, and the person's own account ("Remover minha conta"). "Apagar" is kept for a permanent erase (purge), which had no screen in the foundation and now has one for the company (see "Apagar a companhia" below) |
| Saca, sc | saco | 60 kg |
| Safra, lousa, ticket, baixa, estorno | | as in the modules' glossaries |
| Vincular, vínculo, código da balança | associar, mapear, de-para, alias | linking what the scale registered (a producer, a product) to the system's registry |
| Lançar, relançar, desfazer o lançamento | postar, reprocessar, estornar (for a ticket) | what a ticket does in the stock; "estorno" stays for the stock's own reversal movement |
| Pesagem avulsa | pesagem de terceiros | a third party's truck weighed by the company; never in the stock, never charged |
| Corrigir, Corrigido | editar o ticket, alterar o ticket | a ticket is corrected with a reason, and keeps the "Corrigido" mark |
| Tara, peso bruto, peso líquido, peso final | | final = net minus the discounts; the stock uses the net |
| Conta a pagar, conta a receber | título, duplicata | `Title`; "Contas a pagar e a receber" when both |
| Parcela | prestação | one due date and one value of a conta |
| Número do contrato; sem número | código, referência, ID; sem código | the contract's number as the office writes it ("004/2026"), suggested by the system and changed by hand; "sem número" for a contract that existed before numbers and has not been given its real one (the system never invents it) |
| Corretor; comissão | agente, intermediário; taxa de corretagem, bônus | the partner who earns a commission on a contract (`broker`); what he earns. "Comissão por saca", "percentual", "valor fixo" are the three ways it is worked out. "A pagar, sem data" is a commission earned while no payment date is agreed |
| Imposto retido, retenção; Funrural | desconto, taxa, tributo (for what is withheld) | a tax the company withholds from what it pays a producer and pays to the government (the DARF); "retido na nota" is withheld and paid by the company, "na folha" is paid by the producer himself and the company withholds nothing. "Funrural" is the name the owner gives the tax |
| Padrão de classificação; laudo | tabela de qualidade, especificação | the limits the grain of a sale contract must respect, kept per product and copied to each new sale contract; the **laudo** is each load's own result, issued by the classifier, and is not the standard |
| Conta para pagamento; forma de pagamento; conta principal; titular | conta de recebimento, dados bancários (as the name of the record), conta padrão, beneficiário | one way to pay a partner (PIX, conta bancária, boleto, cheque, dinheiro), the one used by default, and who receives it when it is not the partner. Always "conta para pagamento", never the bare "conta", which is a conta a pagar or a receber |
| Etapa; Conferir | passo, fase, página; revisar, resumo (as the name of a step) | one screen of a form with steps (6.20), and its last look before saving. The two dialog flows of 6.4 still say "Passo" and change to "Etapa" in the conversion task (Q113) |
| Baixa, dar baixa, estornar a baixa | pagamento (as a record), liquidar | the settlement of a parcela; "estornar a baixa" undoes it |
| Conta bancária, caixa; "Contas e caixa" | | where the money is; a "conta" with no more words is a conta a pagar or a receber, so the screens say "conta bancária" or "caixa" when they mean these |
| Lançamento | movimentação | money in or out of an account |
| Lousa, lançar a lousa | cotação, tabela de preço | the price per saca the company posts for a grain, from a moment on |
| Adicional | ágio, prêmio | what is added over the lousa in a purchase, per saca |
| Contrato de compra, contrato de venda | pedido | each is for one safra |
| Preço fixo, a fixar | | a contract's pricing |
| A prazo, por fixação, sobre rodas | | a contract's payment modality |
| Fixação, fixar | | the producer (purchase) or the buyer (sale) closing a price |
| Coberto, descoberto, sem destino | | how much of a contract is linked to the other side; "sem destino" is the purchase contract's word |
| Margem | lucro | gross: no freight, drying, taxes, or cost of the terms |
| Retirada | saída do produtor | the producer taking his own grain out of the warehouse |
| Taxa de secagem e limpeza; acréscimo da retirada | | the fee per saca of a withdrawal; what a producer pays over the lousa for grain he buys to withdraw |
| Compra de insumos; nota | compra de material | supplies bought from a supplier, from its nota |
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
