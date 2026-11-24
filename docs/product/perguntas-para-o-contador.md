# Perguntas para o contador (23/11/2026)

O SCVC é o sistema de armazenagem e comercialização de grãos que estamos construindo para cerealistas e fazendas. Ele controla a balança, o estoque de cada produtor, as compras e vendas de grão, o financeiro e as notas fiscais.

Antes de liberar algumas partes, precisamos da sua orientação. Cada pergunta traz o contexto, o que o sistema faz hoje e, quando temos uma, a nossa sugestão. A palavra final é sua. Pode responder no próprio documento, embaixo de cada pergunta.

**Hoje, sobre notas, o sistema:**

- emite só a **NF-e de venda de grão** da cerealista (em homologação, ainda não em produção);
- guarda as notas recebidas (XML ou PDF) e as liga à compra correspondente;
- ainda não emite nenhuma outra nota: remessa, retorno, entrada, transferência, carta de correção, inutilização, contingência ou nota de serviço.

---

## 1. Funrural nas compras de grão de produtor

**Contexto:** o Luan pediu que o Funrural seja descontado automaticamente só nas compras de produtor que tenham a nota fiscal ligada à compra. Se só houver o pagamento, sem nota, nada é descontado.

**Hoje:** o sistema não desconta Funrural nenhum. O produtor recebe o valor cheio, e quem paga calcula à mão.

**O que vamos propor:** o desconto acontece na hora de cada pagamento ao produtor (quando a nota já está ligada à compra). O produtor recebe o valor líquido, a conta a pagar continua pelo valor bruto, e um relatório mensal lista o que foi retido, para você declarar e recolher.

Algumas perguntas são de regra de negócio (o Luan decide). Nas outras, precisamos que você confirme como a lei funciona. Cada uma diz de quem é.

| # | Pergunta | Nossa sugestão | Quem responde |
|---|---|---|---|
| 1.1 | Isto é novo no sistema: antes, o Funrural estava fora. Confirmamos que vai entrar? | sim | Luan |
| 1.2 | Quem retém: só a cerealista, ou qualquer empresa que compra grão de produtor, inclusive uma fazenda comprando de outro produtor? | qualquer empresa que compra (a lei olha quem compra, não o tipo da empresa no sistema) | **contador** confirma |
| 1.3 | A base do cálculo é o valor da compra no sistema ou o total da nota do produtor? | o valor da compra, com um aviso quando a nota tiver valor diferente | **contador** |
| 1.4 | Produtor com CNPJ (pessoa jurídica): retém ou não? | não retém (pelo que entendemos, ele recolhe o próprio) | **contador** |
| 1.5 | As alíquotas (INSS, RAT, SENAR; entendemos hoje 1,2% + 0,1% + 0,2% = 1,5% para pessoa física) ficam numa tabela com data de início, que o dono ou você digita? Quem pode digitar? | sim, tabela com data de início; quem digita: o Luan decide | **contador** confirma as alíquotas |
| 1.6 | O que conta como "nota ligada": só NF-e com XML, ou também nota em papel ou PDF? E uma nota emitida por outro CPF/CNPJ do mesmo produtor? | qualquer tipo de nota conta, inclusive de outro CPF/CNPJ do produtor (o sistema já avisa) | **contador** |
| 1.7 | Quando reter: em cada pagamento (se a nota já estiver ligada), quando a nota é ligada, ou quando a compra recebe o preço? | em cada pagamento | Luan |
| 1.8 | Produtor que optou por contribuir sobre a folha: retém só o SENAR? Guardamos a opção dele por ano? | sim, com uma marca por produtor e ano | **contador** |
| 1.9 | Produtor com liminar para não reter: uma marca "não reter" com motivo e validade? | sim, só o dono marca | **contador** confirma |
| 1.10 | Como aparece no pagamento: um campo próprio (o produtor recebe líquido e o custo da compra fica bruto), dividir a conta a pagar, ou usar o campo de desconto? | campo próprio (no campo de desconto, o Funrural pareceria desconto comercial e baixaria o custo da compra) | **contador** |
| 1.11 | A guia: basta um relatório mensal para você declarar (DCTFWeb / EFD-Reinf) e recolher, ou o sistema também cria uma conta a pagar "Funrural a recolher" todo mês (vencimento dia 20 do mês seguinte, como entendemos)? | relatório agora; a conta a pagar depois | **contador** |
| 1.12 | Compra paga antes de a nota chegar: nos pagamentos seguintes, retém o Funrural da compra toda (até o valor de cada pagamento), e o que não couber vai para uma lista "não retido"? | sim | **contador** |
| 1.13 | Compras e pagamentos de antes da mudança: nada retroativo? | nada retroativo | Luan, com o **contador** |
| 1.14 | Compra a fixar (o grão é entregue antes do preço, e cada fixação gera uma conta a pagar): a fixação retém quando todas as entregas que ela precificou têm nota ligada? | sim, até definirmos como o produtor emite a nota a fixar (pergunta 7.5) | **contador** |
| 1.15 | Se a nota for removida depois de uma retenção: o pagamento mantém a retenção, com um aviso na compra? | sim | Luan |

---

## 2. Notas do armazém no dia a dia

**Contexto:** a cerealista recebe grão de produtores para guardar (depósito), devolve esse grão quando o produtor retira, e às vezes compra o grão que já está guardado. Hoje o sistema não emite nenhuma dessas notas: controla só o estoque e o financeiro.

Precisamos saber quais notas a cerealista emite (ou recebe) no dia a dia, quem emite cada uma e com qual natureza de operação e CFOP.

| # | Situação | Pergunta |
|---|---|---|
| 2.1 | **Remessa para depósito**: o produtor traz o grão para guardar | Quem emite: o produtor (nota dele) ou a cerealista (nota de entrada)? Com qual CFOP? |
| 2.2 | **Retorno de depósito**: o produtor retira o grão dele | A cerealista emite a nota de retorno em toda retirada? Com qual CFOP e qual tributação? |
| 2.3 | **Compra de grão já depositado**: o produtor vende para a cerealista o grão que já está guardado nela | Precisa da nota de venda do produtor mais um **retorno simbólico** da cerealista? Quem emite o quê, e em que ordem? |
| 2.4 | **Nota de entrada** para o produtor pessoa física que não emite nota própria | A cerealista emite a nota de entrada no lugar dele? Em quais casos? |
| 2.5 | **Retirada maior que o depósito**: desde 23/11 o sistema deixa o produtor retirar mais grão do que depositou (o saldo dele fica negativo, e ele paga com as próximas entregas) | O que passa do depósito precisa de uma nota própria na hora da retirada (uma venda, ou uma remessa para devolver depois), já que não é retorno de mercadoria depositada? |

**Prioridade:** qual destas notas é a mais urgente para começar? Faz sentido ela vir antes da carta de correção, da inutilização de numeração e da emissão em contingência (falta de SEFAZ), que são mais raras?

---

## 3. Transferência entre empresas do mesmo dono

**Contexto:** no sistema, duas empresas são do mesmo dono quando têm o mesmo CPF ou a mesma raiz de CNPJ (matriz e filiais). Entre elas, o sistema já move grão de uma para a outra **sem nota nenhuma**. Entre donos diferentes, o movimento tem que ser uma venda com nota, e isso ainda não está pronto.

**Perguntas:**

1. Entre matriz e filial (mesma raiz de CNPJ), é obrigatória uma NF-e de transferência?
2. E entre dois cadastros do mesmo CPF (um produtor com inscrições estaduais diferentes, por exemplo uma por fazenda)?
3. Muda alguma coisa quando as duas empresas estão em estados diferentes?

**Se a resposta for "precisa de nota":** a transferência que o sistema já faz vai precisar emitir a nota antes de ir para produção.

---

## 4. Reforma tributária: crédito presumido na compra de produtor rural

**Contexto:** quando a cerealista compra de um produtor rural que não é contribuinte de IBS/CBS, entendemos que pode haver direito a crédito presumido. Hoje o sistema não calcula nem registra isso. Está anotado como um item futuro (#30).

**Perguntas:**

1. A cerealista tem direito ao crédito presumido nessas compras? Em quais casos?
2. Como se calcula (sobre qual valor, com qual percentual)?
3. Onde ele precisa aparecer: na nota de entrada, num livro, só na apuração?
4. O sistema também deve conferir os valores de IBS/CBS das notas que a cerealista recebe?

---

## 5. Reforma tributária: o que fazer quando o cálculo de IBS/CBS não está disponível

**Contexto:** a nota de venda calcula o IBS e a CBS pela calculadora oficial da Receita, que roda no nosso servidor. Também precisa das alíquotas do mês (do Simples Nacional ou, a partir de 2027, as de IBS e CBS). Hoje, se a calculadora estiver fora do ar ou faltar alguma alíquota, **o sistema recusa a nota**, e o caminhão fica parado no pátio até resolver. Decidimos não usar a calculadora on-line da Receita como alternativa.

**Perguntas:**

1. Em 2026, ano de transição, a nota pode sair sem os valores de IBS/CBS e ser acertada depois? Até quando?
2. Se não puder, que alternativa é aceitável para não parar o caminhão (por exemplo, emitir com valores calculados depois e corrigir com nota complementar)?
3. A nota precisa guardar qual versão da calculadora foi usada e o resultado dela?

**Se você disser que a nota pode sair e ser acertada depois:** a regra de "recusar a nota" muda, e o Luan decide a alternativa com base na sua resposta.

---

## 6. Taxa de retirada ou de armazenagem com nota de serviço (NFS-e)

**Contexto:** a cerealista cobra do produtor uma taxa de secagem e limpeza (hoje, na retirada do grão) e no futuro cobrará taxa de armazenagem. Hoje essas taxas viram só uma conta a receber, sem nota.

**Perguntas:**

1. Essas taxas exigem nota de serviço (NFS-e) da prefeitura?
2. Se a taxa for paga em grão (o produtor deixa uma parte do grão como pagamento), em vez de dinheiro, muda a nota?
3. Com a reforma, entra IBS/CBS sobre esse serviço?
4. A cerealista também presta serviço de limpeza e secagem de grão de terceiros, com contrato e medição (backlog #56): quais impostos incidem sobre essa receita (ISS, PIS/COFINS no Lucro Real) e ela exige NFS-e? Por enquanto o sistema só registra a receita.

---

## 7. Outras perguntas que já estavam abertas

| # | Assunto | Pergunta |
|---|---|---|
| 7.1 | Dados de cada nota | Para cada tipo de cliente e operação: CFOP, CST (regime normal) ou CSOSN (Simples), ICMS do milho (inclusive diferimento), PIS, COFINS e a classificação de IBS/CBS (CST e cClassTrib). Podemos acertar isso juntos nos testes de homologação? |
| 7.2 | Venda a fixar | O grão de um contrato de venda a fixar sai antes de ter preço. Como emitir a nota: com um preço estimado e depois uma nota complementar quando o preço for fixado, ou de outro jeito? |
| 7.3 | Simples Nacional | (a) A nota de uma empresa do Simples já leva valores de IBS/CBS em 2026 ou só a partir de 2027? (b) A empresa que passou do sublimite do Simples usa a calculadora do Simples? (c) De onde vem o código da atividade do Simples (que define o anexo)? |
| 7.4 | Local da operação | Para calcular o IBS de uma venda, vale o estado e o município da cerealista ou os do comprador? Se for o do comprador, vamos precisar das alíquotas de outros estados e municípios. |
| 7.5 | Nota do produtor no contrato de compra a fixar | O produtor entrega o grão antes do preço, e o preço vem em uma ou mais fixações. Como ele emite a nota: na entrega, com valor estimado, e uma nota complementar a cada fixação? Uma nota por fixação? Uma só no fim? E a nota se liga à entrega ou à fixação? |

---

## Onde isto entra no sistema

Para a equipe: cada resposta volta para o Product Owner, que escreve a regra no módulo certo.

- 1: backlog #31; spec `docs/product/features/funrural-withholding.md` (Q1 a Q15).
- 2: backlog #51 (e #19); `fiscal`, Pending 2 (2.5 é o #32 N14).
- 3: backlog #52; `inventory`, Transfer between companies.
- 4: backlog #30; spec `docs/product/features/tax-reform-calculator.md`.
- 5: backlog #53; `fiscal`, Pending 6; decisões T4 e T7 (22/11).
- 6: backlog #54; `fiscal`, Pending 8 (#26 T1).
- 7: `fiscal`, Pending 1 (7.1), 3 (7.2), 4 (7.3, com #26 T8 e o bloco L), 5 (7.4, bloco L) e 7 (7.5).
