# Correção: dono x destino nas saídas de soja (dezembro de 2026)

Plano para corrigir as saídas de soja de um depositante que ficaram no saldo de um parceiro logístico. Nada aqui foi aplicado. Nenhum passo muda a produção antes de você dizer **"pode aplicar"**, e tudo é feito pelas telas (ou pela API) do próprio sistema: nada de SQL de escrita.

Referências: spec "Inventory matches reality" (`docs/product/features/inventory-reality.md`, AC-1 a AC-4, DF-4, AC-32 a AC-35, na branch `agent/po-inventory`), ADR 0046 (D5 e D10, na branch `agent/arch-inventory`), regras do módulo de pesagem (`backend/crates/weighing/docs/stock.md` e `corrections.md`).

## 1. O que aconteceu

- O depositante traz a soja com o código dele na balança: a soja entra no saldo **dele**. Certo.
- Na saída, o operador escolheu como **Produtor** o código de um comprador (o destino da carga). Esses códigos de comprador estão vinculados, como produtor, ao **parceiro logístico**.
- O sistema sempre tira o grão do saldo de quem está como Produtor no ticket. Então cada carga saiu do saldo do parceiro logístico, e não do depositante.
- Resultado: o saldo do depositante só cresce, o do parceiro logístico fica muito negativo, e a taxa de retirada de cada carga foi gerada para o parceiro logístico.

O dono do grão que saiu é o depositante. Os compradores são só o destino, e o parceiro logístico não é dono de nada nessas cargas.

## 2. O que a correção faz

Para cada carga errada:

1. **Desfaz o lançamento** da saída no estoque. A soja volta ao saldo do parceiro logístico, e a retirada dele (com a taxa) é cancelada sozinha.
2. **Corrige o ticket**: troca o Produtor para o código do depositante na mesma balança, com o motivo da correção.
3. **Relança o ticket no estoque**: a saída agora sai do saldo do depositante, e a retirada nasce no nome dele (com a isenção do contrato de serviço, se ele tiver uma que cubra a data, ou com a taxa normal).

Quando todas as cargas estiverem corrigidas:

- o saldo do parceiro logístico volta para perto de zero (só fica o que ele tem de outros movimentos, que a prévia mostra);
- o saldo do depositante diminui exatamente o que saiu;
- o total de soja no armazém não muda: só muda de dono.

## 3. O que já existe hoje no sistema

Tudo o que a correção precisa já existe na versão em produção. Não há ferramenta em lote: é ticket por ticket.

| Passo | Na tela do ticket | Quem pode |
|---|---|---|
| Desfazer | botão "Desfazer lançamento", confirmar; esperar a situação ficar "Estornado" (segundos) | dono da empresa ou quem tem permissão de corrigir tickets |
| Corrigir | "Corrigir ticket": no campo Produtor, escolher o código do depositante; "Motivo da correção"; salvar | o mesmo (só uma pessoa, nunca a chave da balança) |
| Relançar | "Relançar no estoque": escolher a safra; confirmar | o mesmo |

São uns **11 cliques e um texto por ticket**, cerca de 2 minutos. Se forem 40 a 50 cargas (a prévia diz o número exato), de uma a duas horas de trabalho, que pode ser dividido em dias (cada ticket fica certo sozinho; não há meio-termo perigoso entre um ticket e outro).

## 4. Antes de começar: o que a prévia mostra e o que você decide

A prévia (`docs/ops/checks/owner-vs-destination-preview.sql`) só lê. Ela recebe a empresa, o depositante, o parceiro logístico, o produto, a lista de códigos dos compradores e, opcionalmente, a safra em que todos os relançamentos vão cair. Ela mostra:

- **Seção 2:** cada código informado, em que balança, em que papel e a quem está vinculado. Um código que também aparece em **entradas** como produtor não é só destino: confira antes.
- **Seção 3:** os códigos de produtor do depositante em cada balança. A correção só pode escolher um código **da mesma balança do ticket**. Se o depositante não tem código numa balança, os tickets dela ficam bloqueados (só a balança cria códigos: ele precisa ser cadastrado lá e passar numa pesagem).
- **Seção 4:** cada ticket, com data, peso, safra, dono hoje, retirada e taxa, cobrança e quanto já foi pago, nota fiscal, o novo dono, a safra do relançamento, a ação, os **bloqueios** e os **avisos**, e o saldo do depositante naquela safra depois de cada ticket.
- **Seção 5:** o resumo: quantos tickets em cada grupo (corrigir, bloqueados, só corrigir, nada a fazer).
- **Seção 6:** os saldos por safra **antes e depois**, para os dois parceiros.
- **Seção 7:** o que fica no saldo do parceiro logístico depois, e as vendas de soja feitas a ele para cobrir o negativo.
- **Seção 8:** outros códigos que parecem estar no mesmo caso (produtor só em saídas, parceiro que nunca trouxe soja ou está negativo). São candidatos: você confirma cada um.
- **Seção 9:** a conferência depois de aplicar (ver passo 6).

### Bloqueios: o ticket fica de fora até você decidir

| Bloqueio | Por quê | O que você decide |
|---|---|---|
| O depositante não tem código de produtor nesta balança | a correção só aceita um código da mesma balança | cadastrar o depositante nessa balança e esperar a primeira pesagem dele, ou deixar o ticket como está |
| A taxa da retirada já tem pagamento | desfazer não apaga uma cobrança paga: a retirada fica "Estornada" e a cobrança continua, para acerto à mão | devolver ao parceiro logístico, ou estornar a baixa antes (se o pagamento era na verdade do depositante), ou outro acerto |
| Nota fiscal ligada à cobrança ou à venda do ticket | um documento fiscal já saiu com o nome errado | o tratamento fiscal (cancelar, carta de correção ou manter) é com o contador |
| Venda ligada ao ticket | o ticket gerou uma venda, não uma retirada | ver caso a caso |
| A saída não está no saldo do parceiro logístico | o ticket já foi lançado em outro dono | ver caso a caso |
| Retirada já marcada "Estornada" | já houve uma tentativa anterior com cobrança paga | ver caso a caso |

### Avisos: não bloqueiam, mas você deve saber

- A safra do lançamento, ou a safra de destino, tem **fechamento em vigor**: a correção muda os números de uma safra fechada. Recomendado reabrir o fechamento antes (e fechar de novo depois), ou deixar esses tickets para depois.
- "Sem safra" não se escolhe ao relançar: sem uma safra informada, o estoque escolhe pela regra (a mais recente com saldo). Por isso a recomendação abaixo é informar uma safra.
- Retirada ligada a um contrato do parceiro: essa retirada será cancelada; confira o contrato antes.
- Frete ligado ao ticket: o frete não muda com a correção.

### Decisões que são suas (perguntas no fim)

1. **Em que safra relançar.** Recomendação: **todas na Soja verão 2025/26**, a mesma safra que você decidiu para a soja recebida em novembro de 2026 (Q-24). Assim a correção de safra das entradas do depositante (DF-3) só precisa mover as entradas, e no fim tudo fica numa safra só. Enquanto o DF-3 não roda, o saldo do depositante na 2025/26 aparece negativo e o das outras safras positivo; o total dele já fica certo. A alternativa é relançar cada saída na mesma safra em que está hoje; aí a prévia mostra em que safras o depositante fica negativo. Rode a prévia das duas formas e escolha olhando a seção 6.
2. **Cliente e transportadora no ticket.** A correção pode, no mesmo passo, pôr o comprador como **Cliente** (o destino, se ele tiver código de cliente naquela balança) e o parceiro logístico como **Transportadora**. Não muda saldo; só deixa o ticket e a retirada mostrando o destino certo. Recomendação: sim, quando o código existir na balança.
3. **Os tickets bloqueados**, um por um (tabela acima).
4. **As vendas de cobertura** da seção 7, se houver: o negativo que elas cobriram deixa de existir. Estornar a transferência pelo sistema cancela a venda e a cobrança (se não tiver pagamento), ou mantê-la.
5. **Os candidatos da seção 8.**

## 5. Ordem dos passos

1. **Prévia.** Rodar a prévia com os ids e os códigos (e com a safra escolhida). Mandar o resultado na conversa.
2. **Suas respostas** às decisões acima, e a confirmação dos números com a planilha (AC-32, AC-34).
3. **"pode aplicar"** para esta correção.
4. **Aplicar**, ticket por ticket, na ordem de data (a mais antiga primeiro; a isenção do contrato de serviço do depositante é consumida na ordem em que os relançamentos acontecem):
   - "Desfazer lançamento" → esperar "Estornado";
   - "Corrigir ticket" → Produtor = código do depositante naquela balança (seção 4, coluna `codigo_do_depositante_na_balanca`); Cliente e Transportadora se decidido; motivo: **"Ajuste da conciliação com a planilha de {data}: o dono da carga é o depositante; o comprador é o destino."**;
   - "Relançar no estoque" → a safra decidida.
   - Os tickets do grupo "fora do estoque hoje" só precisam de "Corrigir ticket" (e "Relançar no estoque" se estiverem "Estornado" ou "Recusado"). Os bloqueados não são tocados.
5. **Conferir** (passo 6).
6. **Só depois de conferido**, evitar que se repita (seção 7 deste plano). Não antes: a prévia acha os tickets pelos códigos vinculados ao parceiro logístico; se o vínculo mudar antes, ela não acha mais nada.

## 6. Conferir

Rodar a prévia de novo, com as mesmas variáveis:

- **Seção 4/5:** os tickets corrigidos não aparecem mais (o Produtor deles agora é o depositante). Sobram só os bloqueados e os que você deixou de fora.
- **Seção 6:** o **ANTES** da nova prévia tem de ser igual ao **DEPOIS** da prévia aprovada, safra por safra. Diferença = parar e olhar (AC-34: diferenças são relatadas, não ajustadas).
- **Seção 9:** cada ticket corrigido aparece com `dono_agora = depositante`, a retirada antiga "Cancelada" e a nova criada (isenta pelo contrato de serviço, ou com taxa). "safra diferente da prévia" aponta um relançamento numa safra diferente da escolhida. Um ticket ainda "reverted" foi desfeito e falta relançar.
- Comparar o saldo final do depositante com a planilha.

## 7. Evitar que se repita

Hoje ainda não existe a marca "Não é depositante" (fatia S1 do #127, decidida e não construída). Até ela existir, cada carga nova com o código de um comprador como Produtor sai de novo do parceiro logístico. Opções:

| Opção | Como | A favor | Contra |
|---|---|---|---|
| **A. Desvincular os códigos dos compradores como produtor** (recomendada) | na tela de vínculos da balança, tirar o vínculo de cada código de comprador do papel **Produtor** (os códigos de Cliente não mudam) | uma carga nova com esse código não entra no estoque de ninguém: fica "Aguardando vínculo", com o alerta de WhatsApp de ticket parado; quem corrige escolhe o Produtor certo e o ticket vai para o estoque sozinho. É o comportamento da futura "Dono a confirmar", já hoje | alertas a mais; o escritório precisa saber que a solução é **corrigir o ticket**, nunca vincular o código de novo a alguém |
| B. Vincular os códigos dos compradores ao depositante | mesma tela, vincular ao depositante | as cargas novas já saem do depositante, sem trabalho | se um comprador levar soja de outro depositante, ou da própria empresa, sai do depositante errado sem ninguém ver; o ticket continua mostrando o comprador como Produtor |
| C. Deixar como está e corrigir toda semana com a prévia | rodar a prévia e corrigir | nada muda na balança | o parceiro logístico continua recebendo taxas que não são dele até a correção; mais trabalho e mais estornos no histórico |

**Recomendação: A**, logo depois da conferência. O melhor de tudo é o operador da balança escolher o código do depositante como Produtor e o do comprador como Cliente; a opção A garante que, quando isso não acontecer, nada entra no saldo errado. Quando a S1 existir, os códigos dos compradores passam a ser marcados "Não é depositante" (ADR 0046 D10: marcar só depois da correção).

## 8. O que não dá para desfazer

- **O histórico fica.** Cada ticket fica com a marca "Corrigido", a correção com o motivo, e a auditoria de quem desfez, corrigiu e relançou. No estoque ficam a saída antiga, o estorno e a saída nova: nada é apagado.
- **As retiradas canceladas do parceiro logístico e as cobranças removidas** não voltam. Para voltar atrás, seria preciso desfazer, corrigir de volta e relançar cada ticket de novo, criando retiradas novas.
- **A isenção do contrato de serviço do depositante** é consumida pelas retiradas novas; ela não volta sozinha se você mudar de ideia depois.
- **O registro de "saldo negativo"** que cada ticket antigo guardava é limpo no estorno.
- **O que já saiu do sistema** (um boleto enviado, uma cobrança feita por fora, uma nota fiscal emitida) não é desfeito pela correção: por isso esses tickets ficam bloqueados.

## 9. Ferramenta em lote

Não é necessária para este caso: a prévia deve listar algumas dezenas de cargas, e o trabalho manual cabe em uma a duas horas. Se a prévia mostrar **mais de 100 tickets**, vale uma ferramenta em lote (uma rotina do sistema que, para cada ticket da lista aprovada, desfaz, espera o estorno, corrige e relança, parando nos bloqueios e gerando o mesmo relatório da seção 9). Estimativa: 1 a 2 dias de backend, mais QA e revisão de segurança. Não foi construída.

## 10. Perguntas para você

1. Em que safra relançar as saídas: **Soja verão 2025/26** para todas (recomendado), ou a mesma safra de cada saída?
2. Na correção, pôr também o comprador como Cliente e o parceiro logístico como Transportadora, quando os códigos existirem na balança? (recomendado: sim)
3. Os tickets bloqueados que a prévia listar: o que fazer com cada um (taxa paga, nota fiscal, sem código do depositante na balança)?
4. Se a seção 7 mostrar vendas de soja ao parceiro logístico para cobrir o negativo: estornar ou manter?
5. Para depois da correção: opção **A** (desvincular os códigos dos compradores como produtor, recomendada), B ou C?
6. Os candidatos da seção 8: algum é o mesmo caso?

---

## Técnico

### Prévia

```
psql -X -v ON_ERROR_STOP=1 \
  -v company_id=<uuid da companhia> \
  -v depositor_id=<uuid do depositante> \
  -v logistics_id=<uuid do parceiro logístico> \
  -v product_id=<uuid da soja> \
  -v codes=<código1>,<código2>,... \
  [-v target_harvest_id=<uuid da safra do relançamento>] \
  -f docs/ops/checks/owner-vs-destination-preview.sql "service=<nome>"
```

- Role somente leitura com `SELECT` em `party`, `inventory`, `weighing` e `finance`; senha fora da linha de comando (`~/.pgpass` ou entrada de serviço). Não rodar durante deploy ou migração.
- `BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY` … `ROLLBACK`; `statement_timeout` 120 s, `lock_timeout` 2 s; tudo filtrado por `company_id`; ids validados como uuid, partes e produto conferidos na companhia antes de ler; `codes` entra só como literal (`:'codes'`), de 1 a 200 códigos de até 200 caracteres, sem caracteres de controle; documentos (CPF/CNPJ) e chaves de nota nunca impressos. O resultado é só para o usuário: nunca no repositório.
- "Códigos errados" = `weighing.participant_aliases` com `external_id` na lista, `partner_type = 'producer'`, `own_stock = false`, `partner_id = logistics_id`. "Tickets" = saídas cujo participante `Producer` é um desses códigos e cujo produto é o informado.
- "Simulado" = `posted`, não removido, linha do movimento atual no parceiro logístico, sem bloqueio. O DEPOIS devolve cada saída ao parceiro logístico na safra da linha (o estorno espelha as linhas) e tira do depositante em `target_harvest_id`, ou na mesma safra.

### Caminho no sistema (existe em `main`)

Por ticket, como AC-4 e DF-4 (`stock.md`: "revert it, correct it, then repost it"):

1. `POST /tickets/{id}/revert` (`RevertTicketUseCase`, `ticket:update`): `ReversalRequested`, `TicketStockReversalRequested`; `inventory` registra o `Reversal` e responde `TicketStockReversed` → `Reverted`. Em `finance`, o `MovementRegistered` do estorno cancela a retirada e remove a cobrança (passo 5 de "Applying a movement"); com baixa, marca `Reverted`.
2. `GET /tickets/{id}` até `stock_status = reverted`.
3. `PATCH /tickets/{id}` (`UpdateTicketUseCase`, só usuário) com `reason` e `participants: { producer: <alias do depositante na mesma balança> }` (e, se decidido, `customer`, `carrier`). Fora do estoque, o Produtor pode mudar; dentro, `ticket_in_stock`.
4. `POST /tickets/{id}/repost` (`RepostTicketUseCase`) com `{ "harvest_id": <safra> }`: `Requested`, `TicketStockRequested` com `owner_id` = depositante; `inventory` registra a `Exit`; `finance` cria a `Withdrawal` do depositante (isenção W1 ou taxa das configurações).

Um ticket `awaiting_links` corrigido passa pela checagem do `register` e vai a `Requested` sozinho; `rejected`/`reverted` precisam do `repost`.

### Ordem e interações

- ADR 0046 D10: marcar os códigos (`not_depositor`, quando existir) só depois da correção. O mesmo vale para desvincular (opção A): a prévia acha os tickets por `partner_id = logistics_id`.
- DF-3 (safra das entradas do depositante) roda depois desta correção, a partir do DEPOIS aprovado.
- `repost` sem `harvest_id` deixa o `inventory` escolher (regra (a) a (f) de `tickets-and-purchases.md`); "sem safra" não pode ser fixada. Com `harvest_id`, o resultado é o da prévia.
- O estorno de ticket não passa pela trava de fechamento de safra (só estornos manuais passam); a prévia avisa quando a safra tem fechamento em vigor.

### Verificação desta prévia

Validada num Postgres local descartável com todas as migrações de `main` e uma carga sintética que reproduz o caso (8 tickets de saída com códigos de comprador vinculados ao parceiro logístico, em 3 balanças: 3 simulados, 3 bloqueados — taxa paga, nota fiscal, sem código do depositante na balança —, 1 já estornado e 1 removido; outra companhia com o mesmo código, que não aparece). Depois de aplicar um ticket à mão na base de teste, a nova prévia mostrou o ANTES igual ao DEPOIS anterior e o ticket na seção 9.
