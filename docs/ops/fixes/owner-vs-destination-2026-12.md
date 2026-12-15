# Correção: dono x destino nas saídas de soja (dezembro de 2026)

Plano para corrigir as saídas de soja de um depositante que ficaram no saldo de um parceiro logístico. Nada aqui foi aplicado. Nenhum passo muda a produção antes de você dizer **"pode aplicar"**, e tudo é feito pelas telas (ou pela API) do próprio sistema: nada de SQL de escrita.

Referências: spec "Inventory matches reality" (`docs/product/features/inventory-reality.md`, AC-1 a AC-4, DF-4, AC-32 a AC-35, na branch `agent/po-inventory`), ADR 0046 (D5 e D10, na branch `agent/arch-inventory`), regras do módulo de pesagem (`backend/crates/weighing/docs/stock.md` e `corrections.md`).

## 1. O que aconteceu

- O depositante traz a soja com o código dele na balança: a soja entra no saldo **dele**. Certo.
- Na saída, o operador escolheu como **Produtor** o código de um comprador (o destino da carga). Esses códigos de comprador estão vinculados, como produtor, ao **parceiro logístico**.
- O sistema sempre tira o grão do saldo de quem está como Produtor no ticket. Então cada carga saiu do saldo do parceiro logístico, e não do depositante.
- Resultado: o saldo do depositante só cresce, o do parceiro logístico fica muito negativo, e a taxa de retirada de cada carga foi gerada para o parceiro logístico.

O dono do grão que saiu é o depositante. Os compradores são só o destino, e o parceiro logístico não é dono de nada nessas cargas.

**Confirmado por você em 15/12/2026:** as saídas de soja com os códigos dos compradores são a soja do Porto (o depositante) entregue aos compradores dele. Elas saem do saldo do Porto, e o saldo negativo de soja do parceiro logístico volta para perto de zero.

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
- **Seção 10:** saídas que continuam no saldo do parceiro logístico, mas cujo código de produtor não está mais vinculado a ele. Serve para achar os tickets que sobraram depois que um código for desvinculado (seção 7 deste plano), quando a seção 4 já não os acha pelo código.

O resultado da prévia traz nomes, quantidades e valores: é só para você. Rode a prévia no **seu próprio computador** (nunca no servidor dos agentes, onde qualquer sessão de agente lê os arquivos) e grave o resultado direto num arquivo com permissão 600 nessa máquina (comando no fim, em Técnico); nunca no repositório. Na conversa, cole **só**:

- **Seção 4:** por ticket, `ticket_id`, `ticket` (o código), `data_brasilia`, `peso_sc`, `situacao`, `safra_lancada`, `safra_proposta`, a ação, os bloqueios e os avisos; sem `dono_hoje`, `dono_proposto` nem outro nome;
- **Seções 5 e 6:** inteiras (contagens, safras e números; nenhum nome);
- **Seção 7:** só os totais;
- **Seção 8:** só os códigos e as contagens, sem nomes;
- **Seções 9 e 10 (depois de aplicar):** `ticket_id`, código, safras e a observação, sem nomes.

Troque qualquer nome que precise citar por "depositante", "parceiro logístico" ou o código da balança.

### Bloqueios: o ticket fica de fora até você decidir

A prévia olha **todas** as retiradas que o ticket já teve, não só a do lançamento de hoje: um ticket que hoje está "Estornado" ou "Recusado" pode carregar uma cobrança antiga.

| Bloqueio | Por quê | O que você decide |
|---|---|---|
| O depositante está removido do cadastro | não há para quem mover a carga | restaurar o cadastro do depositante, ou não corrigir |
| O depositante não tem código de produtor nesta balança | a correção só aceita um código da mesma balança | cadastrar o depositante nessa balança e esperar a primeira pesagem dele, ou deixar o ticket como está |
| Safra com fechamento em vigor (a do lançamento ou a de destino) | a correção mudaria os números de uma safra fechada | o dono decide, safra por safra: reabrir o fechamento, corrigir e fechar de novo, ou deixar esses tickets para depois |
| Uma cobrança de retirada deste ticket já tem pagamento | desfazer não apaga uma cobrança paga: a retirada fica "Estornada" e a cobrança continua, para acerto à mão | devolver ao parceiro logístico, ou estornar a baixa antes (se o pagamento era na verdade do depositante), ou outro acerto |
| Documento ligado a uma cobrança de retirada deste ticket (boleto, nota ou outro) | um boleto ou documento já pode ter saído com o nome do parceiro logístico; o cancelamento da cobrança no sistema não recolhe o papel | cancelar o boleto no banco ou desvincular o documento antes, ou manter |
| Nota fiscal ligada à cobrança ou à venda do ticket | um documento fiscal já saiu com o nome errado | o tratamento fiscal (cancelar, carta de correção ou manter) é com o contador |
| Venda ligada ao ticket | o ticket gerou uma venda, não uma retirada | ver caso a caso |
| Uma retirada deste ticket já está "Estornada" | já houve uma tentativa anterior com cobrança paga, e o acerto manual dela está pendente | resolver o acerto antes |
| A saída não está no saldo do parceiro logístico | o ticket já foi lançado em outro dono | ver caso a caso |
| Lançado em outro produto | o código do produto do ticket é o informado, mas o lançamento foi em outro produto | ver caso a caso (não entra nesta correção) |

### Avisos: não bloqueiam, mas você deve saber

- "Sem safra" não se escolhe ao relançar: sem uma safra informada, o estoque escolhe pela regra (a mais recente com saldo). Por isso a recomendação abaixo é informar uma safra.
- Retirada ligada a um contrato do parceiro: essa retirada será cancelada; confira o contrato antes.
- Frete ligado ao ticket: o frete não muda com a correção.
- O ticket tem mais de uma retirada no histórico (já foi desfeito e relançado antes).

### Decisões que são suas (perguntas no fim)

1. **Em que safra relançar: decidido em 15/12/2026 (Q-32 (estoque) = (a)): todas na Soja verão 2025/26.** É a mesma safra que você decidiu para a soja recebida em novembro de 2026 (Q-24), então a correção de safra das entradas do depositante (DF-3) só precisa mover as entradas, e no fim tudo fica numa safra só. A prévia roda com `target_harvest_id` = o id da Soja verão 2025/26, e cada "Relançar no estoque" escolhe essa safra. Enquanto o DF-3 não roda, o saldo do depositante na 2025/26 aparece negativo e o das outras safras positivo; o total dele já fica certo. Rejeitada: relançar cada saída na mesma safra em que está hoje.
2. **Cliente e transportadora no ticket.** A correção pode, no mesmo passo, pôr o comprador como **Cliente** (o destino, se ele tiver código de cliente naquela balança) e o parceiro logístico como **Transportadora**. Não muda saldo; só deixa o ticket e a retirada mostrando o destino certo. Recomendação: sim, quando o código existir na balança.
3. **Os tickets bloqueados**, um por um (tabela acima).
4. **As vendas de cobertura** da seção 7, se houver: o negativo que elas cobriram deixa de existir. Estornar a transferência pelo sistema cancela a venda e a cobrança (se não tiver pagamento), ou mantê-la.
5. **Os candidatos da seção 8.**

## 5. Ordem dos passos

1. **Prévia.** Rodar a prévia no seu computador com os ids e os códigos (e com a safra escolhida), gravando o resultado num arquivo 600. Colar na conversa só as seções e colunas da seção 4 deste plano.
2. **Suas respostas** às decisões acima, e a confirmação dos números com a planilha (AC-32, AC-34).
3. **"pode aplicar"** para esta correção.
4. **Aplicar**, ticket por ticket, na ordem de data (a mais antiga primeiro; a isenção do contrato de serviço do depositante é consumida na ordem em que os relançamentos acontecem). **Cada ticket de uma vez só, do começo ao fim**: desfazer, corrigir e relançar o mesmo ticket na mesma sessão, antes de passar ao próximo, para nenhum ticket ficar desfeito e esquecido:
   - "Desfazer lançamento" → esperar "Estornado";
   - "Corrigir ticket" → Produtor = código do depositante naquela balança (seção 4, coluna `codigo_do_depositante_na_balanca`); Cliente e Transportadora se decidido; motivo: **"Ajuste da conciliação com a planilha de {data}: o dono da carga é o depositante; o comprador é o destino."**;
   - **antes de "Relançar no estoque", conferir na tela do ticket que o Produtor é o depositante** (relançar com o produtor errado repete o erro);
   - "Relançar no estoque" → a safra decidida.
   - Os tickets do grupo "fora do estoque hoje" só precisam de "Corrigir ticket" (e "Relançar no estoque" se estiverem "Estornado" ou "Recusado"). Os bloqueados não são tocados.
5. **Conferir** (passo 6).
6. **Só depois de conferido**, evitar que se repita (seção 7 deste plano). Não antes: a prévia acha os tickets pelos códigos vinculados ao parceiro logístico; se o vínculo mudar antes, a seção 4 não acha mais nada. Antes de mudar qualquer vínculo, **guarde o arquivo do resultado (com a seção 4 e os `ticket_id` dos bloqueados) no seu computador, com permissão 600**, e cole na conversa só os `ticket_id` e os códigos dos bloqueados, fora do repositório; depois, a seção 10 acha os que ficaram no saldo do parceiro logístico.

## 6. Conferir

Rodar a prévia de novo, com as mesmas variáveis:

- **Seção 4/5:** os tickets corrigidos não aparecem mais (o Produtor deles agora é o depositante). Sobram só os bloqueados e os que você deixou de fora.
- **Seção 6:** o **ANTES** da nova prévia tem de ser igual ao **DEPOIS** da prévia aprovada, safra por safra. Diferença = parar e olhar (AC-34: diferenças são relatadas, não ajustadas).
- **Seção 9:** cada ticket corrigido aparece com `dono_agora = depositante`, a retirada antiga "Cancelada" e a nova criada (isenta pelo contrato de serviço, isenta por ser sócio, ou com taxa). "safra diferente da prévia" aponta um relançamento numa safra diferente da escolhida. Um ticket ainda "reverted" foi desfeito e falta relançar.
- Comparar o saldo final do depositante com a planilha.

## 7. Evitar que se repita

Hoje ainda não existe a marca "Não é depositante" (fatia S1 do #127, decidida e não construída). Até ela existir, cada carga nova com o código de um comprador como Produtor sai de novo do parceiro logístico. Opções:

| Opção | Como | A favor | Contra |
|---|---|---|---|
| **A. Desvincular os códigos dos compradores como produtor** (recomendada) | na tela de vínculos da balança, tirar o vínculo de cada código de comprador do papel **Produtor** (os códigos de Cliente não mudam) | uma carga nova com esse código não entra no estoque de ninguém: fica "Aguardando vínculo", com o alerta de WhatsApp de ticket parado; quem corrige escolhe o Produtor certo e o ticket vai para o estoque sozinho. É o comportamento da futura "Dono a confirmar", já hoje | alertas a mais; o escritório precisa saber que a solução é **corrigir o ticket**, nunca vincular o código de novo a alguém |
| B. Vincular os códigos dos compradores ao depositante | mesma tela, vincular ao depositante | as cargas novas já saem do depositante, sem trabalho | se um comprador levar soja de outro depositante, ou da própria empresa, sai do depositante errado sem ninguém ver; o ticket continua mostrando o comprador como Produtor |
| C. Deixar como está e corrigir toda semana com a prévia | rodar a prévia e corrigir | nada muda na balança | o parceiro logístico continua recebendo taxas que não são dele até a correção; mais trabalho e mais estornos no histórico |

**Recomendação: A**, logo depois da conferência. O melhor de tudo é o operador da balança escolher o código do depositante como Produtor e o do comprador como Cliente; a opção A garante que, quando isso não acontecer, nada entra no saldo errado. Quando a S1 existir, os códigos dos compradores passam a ser marcados "Não é depositante" (ADR 0046 D10: marcar só depois da correção).

**Efeitos da opção A que você precisa saber antes de escolher:**

- **Vincular de novo um desses códigos lança de uma vez todos os tickets que estiverem esperando.** O sistema confere a cada minuto os tickets "Aguardando vínculo": se alguém vincular o código (ao parceiro logístico, ao comprador ou a qualquer outro), em até um minuto todos os tickets parados com aquele código entram no estoque em nome de quem foi vinculado, sem perguntar. Desfazer isso é desfazer e corrigir cada ticket.
- **Por isso, enquanto a opção A valer:**
  - recomendado que **só o dono da empresa** tenha a permissão de vincular códigos da balança (`participant_alias:update`); tirar essa permissão dos outros perfis até a S1 existir;
  - avisar o escritório: um ticket parado com o código de um comprador se resolve em **"Corrigir ticket"** (escolhendo o depositante como Produtor), **nunca** vinculando o código.
- **Um código sem vínculo some das listas por parceiro**: os tickets dele deixam de aparecer nos filtros pelo parceiro logístico, e a seção 4 desta prévia não os acha mais. Por isso: guardar antes a saída da seção 4 (passo 6 da seção 5) e usar a seção 10 depois.
- **Mais alertas de WhatsApp**: cada carga nova com esses códigos manda o alerta de ticket parado até ser corrigida.

## 8. O que não dá para desfazer

- **O histórico fica.** Cada ticket fica com a marca "Corrigido", a correção com o motivo, e a auditoria de quem desfez, corrigiu e relançou. No estoque ficam a saída antiga, o estorno e a saída nova: nada é apagado.
- **As retiradas canceladas do parceiro logístico e as cobranças removidas** não voltam. Para voltar atrás, seria preciso desfazer, corrigir de volta e relançar cada ticket de novo, criando retiradas novas.
- **A isenção do contrato de serviço do depositante** é consumida pelas retiradas novas, na ordem dos relançamentos. Ela volta se uma dessas retiradas novas for depois cancelada ou estornada (o saldo de isenção conta só as retiradas não canceladas nem estornadas), mas a ordem de consumo pode mudar.
- **Se o depositante for sócio** e a isenção de sócios estiver ligada nas configurações (#123), as retiradas novas saem sem taxa, e a isenção do contrato de serviço nem é consultada.
- **O registro de "saldo negativo"** que cada ticket antigo guardava é limpo no estorno.
- **O que já saiu do sistema** (um boleto enviado, uma cobrança feita por fora, uma nota fiscal emitida) não é desfeito pela correção: por isso esses tickets ficam bloqueados.

## 9. Ferramenta em lote

Não é necessária para este caso: a prévia deve listar algumas dezenas de cargas, e o trabalho manual cabe em uma a duas horas. Se a prévia mostrar **mais de 100 tickets**, vale uma ferramenta em lote (uma rotina do sistema que, para cada ticket da lista aprovada, desfaz, espera o estorno, corrige e relança, parando nos bloqueios e gerando o mesmo relatório da seção 9). Estimativa: 1 a 2 dias de backend, mais QA e revisão de segurança. Não foi construída.

## 10. Perguntas para você

1. ~~Em que safra relançar as saídas~~ respondida em 15/12/2026: **Soja verão 2025/26** para todas (Q-32 (estoque) = (a)); e as saídas são a soja do Porto entregue aos compradores dele.
2. Na correção, pôr também o comprador como Cliente e o parceiro logístico como Transportadora, quando os códigos existirem na balança? (recomendado: sim)
3. Os tickets bloqueados que a prévia listar: o que fazer com cada um (taxa paga, boleto ou nota fiscal, safra fechada, sem código do depositante na balança)?
4. Se a seção 7 mostrar vendas de soja ao parceiro logístico para cobrir o negativo: estornar ou manter?
5. Para depois da correção: opção **A** (desvincular os códigos dos compradores como produtor, recomendada), B ou C? Com A: deixar só o dono com a permissão de vincular códigos até a S1 existir?
6. Os candidatos da seção 8: algum é o mesmo caso?

---

## Técnico

### Prévia

No computador do usuário (nunca no servidor dos agentes), com o usuário `scvc_dryrun_owner` (abaixo):

```
install -d -m 700 ~/private/checks
(
  umask 077
  psql -X -v ON_ERROR_STOP=1 \
    -v company_id=<uuid da companhia> \
    -v depositor_id=<uuid do depositante> \
    -v logistics_id=<uuid do parceiro logístico> \
    -v product_id=<uuid da soja> \
    -v codes=<código1>,<código2>,... \
    [-v target_harvest_id=<uuid da safra do relançamento>] \
    -f docs/ops/checks/owner-vs-destination-preview.sql "service=<nome>" \
    > ~/private/checks/dono-destino-$(date +%Y%m%d-%H%M).txt 2>&1
)
```

- Senha fora da linha de comando (`~/.pgpass` 600 ou entrada de serviço). Não rodar durante deploy ou migração. Apagar os arquivos de resultado depois da conferência (seção 6 deste plano).
- O usuário `scvc_dryrun_owner` é criado uma vez por quem administra o banco (um superusuário), **com a autorização do usuário**, e removido depois da conferência:

```sql
CREATE ROLE scvc_dryrun_owner LOGIN CONNECTION LIMIT 1 VALID UNTIL '<data, ex. 2027-01-31>';
\password scvc_dryrun_owner
ALTER ROLE scvc_dryrun_owner SET default_transaction_read_only = on;
ALTER ROLE scvc_dryrun_owner SET log_min_error_statement = panic;
ALTER ROLE scvc_dryrun_owner SET log_min_duration_statement = -1;
ALTER ROLE scvc_dryrun_owner SET log_statement = 'none';
ALTER ROLE scvc_dryrun_owner SET log_min_duration_sample = -1;
ALTER ROLE scvc_dryrun_owner SET log_transaction_sample_rate = 0;
GRANT CONNECT ON DATABASE <banco> TO scvc_dryrun_owner;
GRANT USAGE ON SCHEMA party, inventory, weighing, finance TO scvc_dryrun_owner;
GRANT SELECT (id, name) ON party.companies TO scvc_dryrun_owner;
GRANT SELECT (id, company_id, name, deleted_at) ON party.partners TO scvc_dryrun_owner;
GRANT SELECT ON inventory.products, inventory.harvests, inventory.movements, inventory.movement_lines,
  inventory.stock_balances TO scvc_dryrun_owner;
GRANT SELECT ON weighing.scales, weighing.tickets, weighing.ticket_stock, weighing.ticket_products,
  weighing.ticket_participants, weighing.participant_aliases, weighing.product_aliases TO scvc_dryrun_owner;
GRANT SELECT ON finance.withdrawals, finance.withdrawal_charges, finance.titles, finance.installments,
  finance.settlements, finance.fiscal_notes, finance.document_links, finance.sales, finance.freights,
  finance.harvest_closings TO scvc_dryrun_owner;
```

  Os `ALTER ROLE` valem só para este usuário: a sessão dele é sempre somente leitura, e os valores que a prévia passa de uma consulta para a outra nunca vão para o log do servidor (`log_min_duration_sample` e `log_transaction_sample_rate` existem a partir do Postgres 13). Nenhum acesso a `party.users`, e de `party.partners` só id, companhia, nome e remoção (nunca documento nem telefone). Depois da conferência: `REVOKE ALL ON ALL TABLES IN SCHEMA party, inventory, weighing, finance FROM scvc_dryrun_owner; REVOKE ALL ON SCHEMA party, inventory, weighing, finance FROM scvc_dryrun_owner; REVOKE ALL ON DATABASE <banco> FROM scvc_dryrun_owner; DROP ROLE scvc_dryrun_owner;`
- `BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY` … `ROLLBACK`; `statement_timeout` 120 s, `lock_timeout` 2 s; tudo filtrado por `company_id`; ids validados como uuid, partes e produto conferidos na companhia antes de ler; `codes` entra só como literal (`:'codes'`), de 1 a 200 códigos de até 200 caracteres, sem caracteres de controle; documentos (CPF/CNPJ) e chaves de nota nunca impressos (e o usuário da prévia nem os lê). O resultado é só para o usuário: num arquivo 600 no computador dele, nunca no repositório nem no servidor dos agentes.
- Uma variável faltando ou inválida para o script com a mensagem e código de saída 3 (`RAISE` sob `ON_ERROR_STOP`, que o script liga sozinho). `codes` é separado por vírgula e cada código é aparado: um código de balança que contenha vírgula não pode ser informado (aparece como "não encontrado"). As seções 4, 9 e 10 mostram até 1000 linhas (a seção 4 avisa quando corta; os totais das seções 5 e 6 contam todas), a 7 até 200 e a 8 até 100.
- "Códigos errados" = `weighing.participant_aliases` com `external_id` na lista, `partner_type = 'producer'`, `own_stock = false`, `partner_id = logistics_id`. "Tickets" = saídas cujo participante `Producer` é um desses códigos e cujo produto é o informado.
- Bloqueios financeiros olham **todas** as `finance.withdrawals` do ticket (`company_id`, `ticket_id`), qualquer que seja o movimento: qualquer uma `reverted`, ou com cobrança viva (`titles` de origem `withdrawal`, `deleted_at IS NULL`) com baixa (`settlements` não removida ou `installments.settled > 0`), nota fiscal ativa (`fiscal_notes.title_id`) ou qualquer documento vinculado (`document_links` ativo, boleto inclusive). Também: venda do ticket não cancelada ou com nota ativa; depositante removido; sem código do depositante na balança; fechamento de safra em vigor na safra da linha ou na de destino; linha lançada em outro produto; dono da linha diferente do parceiro logístico; ticket removido ainda lançado.
- "Simulado" = `posted`, não removido, linha do movimento atual no parceiro logístico, sem bloqueio. O DEPOIS devolve cada saída ao parceiro logístico na safra da linha (o estorno espelha as linhas) e tira do depositante em `target_harvest_id`, ou na mesma safra.
- Seção 10: saídas `posted`/`reversal_requested` do produto com linha no parceiro logístico cujo alias `Producer` não está vinculado a ele (sem vínculo ou religado), para achar os tickets restantes depois da opção A.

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
- O FIFO por safra das saídas (#99) **não está em `main`** (conferido em 3c31c945: `post_ticket_stock.rs` ainda escolhe uma safra só pela regra (a) a (f), uma linha por saída). Quando o #99 entrar, o `repost` de um usuário deixa de aceitar safra numa saída: rodar esta correção antes, ou refazer a prévia e o plano de safra depois.
- O estorno de ticket não passa pela trava de fechamento de safra (só estornos manuais passam); por isso a prévia bloqueia o ticket quando a safra da linha ou a de destino tem fechamento em vigor.
- Isenções da retirada nova: a de sócio (#123, `shareholder_withdrawals_fee_free`) vem antes e dispensa a W1; a W1 conta como já usado só o que as retiradas não canceladas nem estornadas levaram, então uma retirada nova cancelada depois devolve a isenção.
- Opção A: `RequestTicketStockUseCase` roda a cada minuto e manda a `Requested` todo ticket `awaiting_links` cujos vínculos ficaram completos; vincular um código libera de uma vez os tickets parados com ele.

### Verificação desta prévia

Validada num Postgres local descartável com todas as migrações de `main` e uma carga sintética que reproduz o caso: 13 tickets de saída com códigos de comprador vinculados ao parceiro logístico, em 3 balanças. 3 simulados; 7 bloqueados (taxa paga; nota fiscal; boleto na cobrança; sem código do depositante na balança; safra com fechamento em vigor; lançado em outro produto; ticket hoje estornado com uma retirada antiga "Estornada" de cobrança paga); 2 só para corrigir (um deles com uma retirada antiga cancelada, que não bloqueia); 1 removido. Outra companhia com o mesmo código não aparece. Também conferidos: depositante removido bloqueia todos; safra de destino fechada bloqueia todos; depois de desvincular um código, a seção 10 acha os tickets dele; variáveis faltando ou inválidas saem com código 3. Na rodada anterior, um ticket aplicado à mão deixou o ANTES da nova prévia igual ao DEPOIS anterior e apareceu na seção 9.
