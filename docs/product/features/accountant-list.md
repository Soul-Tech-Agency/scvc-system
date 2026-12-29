# The accountant's list (2026-12-16)

## Primeiras perguntas ao contador (2026-12-29)

These are open and are asked first; the first two change the tax amounts ([fiscal, Pending 9](../../../backend/crates/fiscal/docs/pending.md)). The values themselves stay settings. The text below is the one sent.

**Palavras usadas aqui**
- **Base (de cálculo):** o valor sobre o qual a alíquota (a porcentagem do imposto) é aplicada.
- **CST:** o código de dois ou três números que diz como o imposto incide naquela venda (tributada, isenta, com redução etc.).
- **Desoneração:** o imposto que deixou de ser cobrado por um benefício da lei; a nota informa o motivo e, em alguns casos, o valor.
- **Diferimento:** o imposto não é pago nesta venda; fica para uma etapa seguinte.
- **CSOSN:** o código que as empresas do Simples Nacional usam no lugar do CST do ICMS.

**1. O ICMS entra na base do PIS e da COFINS?** Exemplo inventado: item de R$ 10.000,00, com ICMS de 12% (R$ 1.200,00) e PIS de 1,65%. Com o ICMS dentro, a base é R$ 10.000,00 e o PIS é R$ 165,00; com o ICMS fora, a base é R$ 8.800,00 e o PIS é R$ 145,20.

**2. A base do IBS e da CBS é o valor do item menos o ICMS, o PIS e a COFINS?** No mesmo exemplo, com o ICMS dentro da base do PIS e da COFINS, COFINS de 7,6% (R$ 760,00) e CBS de 0,9%: descontando os três, a base é R$ 7.875,00 e a CBS é R$ 70,88; sem descontar nada, a base é R$ 10.000,00 e a CBS é R$ 90,00.

**3. Quando a regra tem motivo de desoneração, como se calcula o valor do ICMS desonerado?** Exemplo: em uma venda isenta de R$ 10.000,00 que pagaria 12%, o valor informado é R$ 1.200,00 ou é outro cálculo? Até a resposta, o sistema não emite nota com esse motivo.

**4. Pode ir um só meio de pagamento em todas as notas da empresa?** Hoje o dono escolhe um meio no Perfil fiscal, e ele vai em todas as notas, seja qual for o pagamento de verdade. Exemplo: com "Boleto" escolhido, uma venda de R$ 10.000,00 paga por PIX também sai como "Boleto". Isso é aceitável, ou cada nota precisa mostrar como aquela venda foi paga? E a lista está completa: dinheiro, cheque, boleto, depósito, PIX dinâmico, PIX estático, transferência e sem pagamento?

**5. Alguma das empresas é do Simples Nacional ou MEI?** Exemplo: se a fazenda fosse do Simples, a nota usaria o CSOSN no lugar do CST, e hoje o sistema não emite nota nesse regime.

**6. No ICMS com CST 51 (diferimento) ou 90 (outros casos), a nota pode sair só com o código?** Exemplo: uma venda de R$ 10.000,00 com CST 51 pode ir sem base, alíquota e diferimento, ou precisa mostrar os R$ 1.200,00 de ICMS diferido?

## The list of 2026-12-16

**Not to be sent (user, 2026-12-17).** NF-e issuing is configurable: tax values and the like are settings the accountant fills in the system, never asked of him before building ([fiscal, Configurable NF-e issuing](../../../backend/crates/fiscal/docs/tax-rules.md#configurable-nf-e-issuing)). So:
- **Part A** stays as the guide of what the accountant fills on screen once he has access ([accountant-tax-rules](accountant-tax-rules.md)); nothing in it is asked.
- **Part B, values, now settings (no longer asked):** A-8 (the production counter the owner sets before the first production note), A-12 (IBS/CBS values and dates: versions of a rule), A-14 (payment means: the fiscal profile's default), A-15 (the regime: the fiscal profile's), A-16 (the farm: its own company, profile and grid; only a regime other than normal stays open).
- **Part B, flows and notes, now product questions for the user** ([fiscal, Pending](../../../backend/crates/fiscal/docs/pending.md)): A2, A3, A4 (the NFS-e flow; its codes and rates are settings), A5, V1, V2, V3, A-6, A-7, A-9, A-10, A-11, A-17.

The text below is kept as the record of what was prepared on 2026-12-16.

What the system needs from the company's accountant, in two parts, ready to send. Part A he fills in himself on the screen, once he has access ([accountant-tax-rules](accountant-tax-rules.md)); Part B needs his written answer. The text to send is in pt-BR below; the codes keep their suffix so they are never confused with other lists. Each answer goes back to the PO, who writes it into the module docs (`fiscal/docs/pending.md`, `tax-rules.md`, `issuing.md`).

Revised with the user's answers of 2026-12-16: A-8 asks for the series and last number in use (homologation and production number independently, nothing is voided for the tests); A-13 is merged into A-12 (one question on IBS/CBS from 2026 to 2027); A-15 (the regime), A-16 (the farm), and A-17 (plates on a sale without freight; meanwhile such notes carry no plates) are added.

Sources: [fiscal, Pending](../../../backend/crates/fiscal/docs/pending.md) items 1, 2, 3, 5, 6; [nfe-correction-letter](nfe-correction-letter.md), [nfe-number-voiding](nfe-number-voiding.md), [nfe-contingency](nfe-contingency.md); backlog #104.

---

## Texto para enviar ao contador

Olá! Estamos colocando a emissão de NF-e da empresa em produção. A empresa (a cerealista) está no Paraná e vende grãos (milho e soja, principalmente); pelo que temos, é do Lucro Real (CRT 3) — confirme, por favor (A-15 (nfe)). Dividimos o que precisamos em duas partes.

### Parte A: o que você preenche direto no sistema

Você vai receber um acesso só às regras fiscais (não vê financeiro, estoque nem nada mais da empresa). Na tela **Fiscal > Regras fiscais** há uma grade: para cada **operação** (hoje, Venda), cada **tipo de cliente** e cada **destino** (dentro do Paraná / fora do Paraná), uma regra. Se uma cultura tiver tributação diferente, você cria a regra só para o NCM dela; a regra sem NCM vale para os demais produtos.

Para cada célula da grade, preencha:

1. **Natureza da operação** (até 60 caracteres).
2. **CFOP**.
3. **Texto legal da nota** (dados adicionais), quando a operação pedir: base legal do diferimento, da suspensão etc.
4. **ICMS:** CST (00, 20, 40, 41, 50, 51 ou 90; se precisar de outro, nos avise), origem da mercadoria, modalidade da base de cálculo, redução da base (se houver), alíquota, percentual do diferimento (CST 51) e motivo da desoneração (se houver).
5. **PIS:** CST e alíquota (se tributado).
6. **COFINS:** CST e alíquota (se tributado).
7. **IBS e CBS:** CST, classificação tributária (cClassTrib) e alíquotas (veja a pergunta A-12 (nfe) da Parte B).
8. **Vale a partir de:** a data em que a regra começa a valer. Quando os tributos mudarem (por exemplo, na transição do IBS e da CBS), você cria uma **nova vigência** da mesma regra com a data da mudança, com antecedência; as notas passam a usá-la sozinhas a partir daquele dia, e as notas antigas continuam com a regra que usaram.

Os tipos de cliente que o sistema já tem são: **Produtor rural** (CPF com IE), **Empresa contribuinte do ICMS** (CNPJ com IE) e **Não contribuinte** (sem IE ou ISENTO). Se precisar de outro (por exemplo, Cooperativa ou Agroindústria com suspensão de PIS/COFINS), você mesmo cria em **Tipos de cliente** e nos avisa quais clientes entram nele.

Em **Dados fiscais dos produtos**, confira o **NCM** e a unidade (KG) de cada produto vendido. Em **Perfil fiscal** você vê (sem alterar) a IE, o regime, a série e o próximo número da empresa.

**A fazenda:** se a fazenda também emite NF-e (A-16 (nfe)), ela é outra empresa no sistema, com o seu próprio perfil fiscal, regime e grade. Você recebe um acesso também nela e preenche a grade dela do mesmo jeito.

Depois de preencher, emitimos notas de teste no ambiente de **homologação** da SEFAZ com os seus valores, para você conferir o XML antes de irmos para produção.

### Parte B: o que precisamos que você responda por escrito

**Notas que ainda não emitimos (perguntas de 27/11, continuam abertas)**

- **A2 (contador). Notas do armazém:** quem emite, com qual CFOP e tributação, em cada caso: remessa para depósito; retorno na retirada; compra de grão já depositado (inclusive a fixação de um contrato a fixar); nota de entrada para produtor pessoa física sem nota própria; retirada acima do saldo (hoje registrada como venda da diferença ao produtor). E qual delas fazer primeiro.
- **A3 (contador). Transferências entre empresas do mesmo dono:** precisa de NF-e entre matriz e filial? E entre inscrições do mesmo CPF? Muda entre estados? Hoje o sistema move o grão sem nota.
- **A4 (contador). NFS-e da limpeza e secagem (contratos de serviço):** o município, o código do serviço, a alíquota do ISS e se há retenção; padrão nacional ou sistema da prefeitura; PIS/COFINS no Lucro Real sobre essa receita; e se a taxa de secagem cobrada na retirada também precisa de NFS-e.
- **A5 (contador). Venda a fixar:** o grão sai antes de o preço ser fixado. O que o Paraná aceita: (a) nota de venda a um preço de referência e depois nota complementar (ou de devolução/crédito se o preço fixado for menor); ou (b) nota de remessa para venda a fixar e, a cada fixação, a nota de venda referenciando as remessas? Com quais CFOPs e tributação?

**Vendas divididas e casos especiais (lista de 01/12)**

- **V1 (contador). Uma NF-e por carga dividida:** quando uma carga é dividida entre dois contratos de venda do mesmo comprador, hoje sai uma só nota para a carga. Está certo, ou deve sair uma nota por contrato?
- **V2 (contador). Venda direta ou venda à ordem:** quando a empresa compra a carga de um produtor e a vende ao comprador do contrato dela, qual nota e qual modalidade?
- **V3 (contador). Acerto Nutrimel / Magno Filho:** o contrato 036 foi vendido em nome do Magno Filho com dinheiro da empresa; registramos como um título ligado à venda do produtor. Qual o documento por trás disso e o tratamento tributário?

**Novas perguntas da emissão de NF-e**

- **A-6 (nfe). Contingência:** quando a SEFAZ do Paraná sai do ar, qual modalidade a empresa deve usar? (a) **SVC-RS**: a nota é autorizada online por outro autorizador, sem papel especial (nossa preferência, porque o sistema é online); (b) **EPEC**: evento prévio no ambiente nacional, DANFE em papel comum, nota enviada depois; (c) **FS-DA**: DANFE em formulário de segurança comprado pela empresa. Precisa de série separada para contingência?
- **A-7 (nfe). Nota enviada sem resposta antes da contingência:** se uma nota ficou "em processamento" e a carga sair com outra nota em contingência, o que fazer com a primeira quando a SEFAZ voltar? Nossa proposta: consultar; se tiver sido autorizada, cancelar; se a SEFAZ não a tiver, inutilizar o número.
- **A-8 (nfe).** A empresa já emite NF-e hoje? Em qual série e qual o último número usado?
- **A-9 (nfe). Prazo da inutilização:** qual o prazo para inutilizar os números não usados de um mês? Quer que o sistema avise antes dele?
- **A-10 (nfe). Carta de correção (não bloqueia):** há alguma regra do Paraná além da nacional (prazo, o que pode corrigir)? O cliente precisa receber a carta por e-mail, ou basta guardá-la?
- **A-11 (nfe). Placas na nota:** a placa do caminhão (e das carretas) deve ir na nota também em venda para fora do Paraná? Em venda sem pesagem (sem ticket de balança), a nota precisa de placa? (Por enquanto, sem ticket a nota sai sem placa.)
- **A-12 (nfe). IBS e CBS de 2026 a 2027:** a empresa já deve preencher o grupo de IBS/CBS nas notas de 2026? E em 2027: em que datas mudam os tributos das notas de venda (CBS no lugar de PIS e COFINS, IBS), e com quais valores (CST, cClassTrib e alíquotas) em cada período? Com isso você registra as vigências com antecedência (item 8 da Parte A).
- **A-14 (nfe). Meio de pagamento na nota:** que meio de pagamento informar nas parcelas da nota (boleto, depósito, PIX, sem pagamento...)? Ele fica como padrão da empresa, no perfil fiscal.
- **A-15 (nfe). Regime tributário:** confirme que a cerealista é do Lucro Real (CRT 3, regime normal, com CST).
- **A-16 (nfe). A fazenda:** a fazenda também emite NF-e? Se emite, com qual documento (CNPJ ou CPF do produtor), qual regime tributário, em qual série e qual o último número usado? A grade dela é preenchida à parte (Parte A).
- **A-17 (nfe). Placas em venda sem frete:** quando a venda não tem frete contratado (o comprador busca a carga), a nota deve levar as placas do caminhão? (Por enquanto, nota sem frete sai sem placa.)

Obrigado!
