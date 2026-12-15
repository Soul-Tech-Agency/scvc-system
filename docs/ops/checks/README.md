# Conferência dos contratos com a planilha (simulação 1-D, somente leitura)

Este relatório mostra, para cada contrato de venda de Milho 2026 da empresa, o que aconteceria se as cargas da planilha fossem divididas entre os contratos: qual parte cada carga viraria e qual dinheiro já registrado (conta a receber ou lançamento) seria usado. **Ele não muda nada no sistema.** Serve para você conferir e, se estiver certo, dizer "pode aplicar" citando a data e a hora da execução.

Base: ADR 0043 seções 8 e 12.7 e a especificação `docs/product/features/contract-reconciliation.md` (AC-48).

## Arquivos

| Arquivo | O que é |
|---|---|
| `reconciliation-dry-run.sql` | o relatório (checagens RC-0 a RC-8) |
| `tools/xlsx_to_csv.py` | converte as abas da planilha em CSV (só Python padrão, sem pacotes) |

## Onde ficam os dados e onde rodar

A planilha, os CSVs e a saída do relatório têm dados pessoais e **nunca** entram no repositório.

- Guarde tudo numa pasta privada **fora de qualquer repositório**, por exemplo `~/private/dryruns/planilha-AAAA-MM-DD/` (planilha e pasta `csv/`) e `~/private/dryruns/` (saídas), com permissão só sua (`chmod 700`). O conversor se recusa a escrever dentro de um repositório git.
- Rode a conversão e o `psql` **no seu computador ou numa conta de usuário só sua**. No servidor dos agentes todos usam o mesmo usuário do sistema, então qualquer agente conseguiria ler esses arquivos; rodar lá só com a sua aceitação explícita.
- A saída é apagada depois da aplicação (1-H).

## Mapeamento da planilha

O conversor lê apenas os valores já calculados das células (não executa fórmulas nem macros), lê só as três abas abaixo e confere o nome de cada coluna; se uma coluna mudar de nome, ele para e avisa. Linhas de explicação no fim das abas são ignoradas. Uma linha da SAÍDA com data, ticket ou contrato, mas sem data ou sem ticket, faz o conversor parar e listar a linha, para você corrigir a planilha.

| Aba | CSV | Colunas usadas → campo |
|---|---|---|
| CONTRATOS VENDA | `contratos_venda.csv` | CONTRATO → `codigo`; PRODUTO; SAFRA; SC CONTRATADAS → `sacas`; PREÇO FIXO R$/SC → `preco_saca` (vazio = a fixar); TIPO PREÇO; ENTREGA INÍCIO / FIM; RECEBIMENTO PREVISTO; VALOR RECEBIDO; STATUS. Só linhas com contrato e sacas |
| SAÍDA | `saida.csv` | DATA; KG → `kg` (a parte usa os quilos, que são exatos; SACAS é arredondado); SACAS; TICKET (só dígitos); CONTRATO VENDA → `contrato` (vazio = carga sem contrato); R$/SC; VALOR; FORMA PAGTO; VENCIMENTO; PAGO EM (texto: data, "x" ou vazio; só informativo); STATUS |
| FIXAÇÕES | `fixacoes.csv` | DATA; TIPO; CONTRATO; SACAS FIXADAS; R$/SC; VALOR; PAGO EM. Usado só para mostrar as sacas fixadas na planilha por contrato de venda |
| — | `pagamentos_agregados.csv` | criado vazio; você preenche (abaixo) |
| — | `mapa_contratos.csv` | criado vazio; só se algum contrato não for achado (abaixo) |

As colunas COMPRADOR não são copiadas: o relatório usa o comprador da venda e do contrato no sistema, e na SAÍDA essa coluna é o destino da carga, não o comprador do contrato. Não usadas: **CONTRATOS COMPRA** e **TRANSFERÊNCIA** (o lado da compra é a etapa 1-G; hoje nenhuma linha de transferência aponta para contrato), **CONTROLE**, **GRÁFICOS** e **LISTA** (resumos e listas auxiliares). Uma carga dividida entre contratos aparece na SAÍDA como várias linhas com o mesmo ticket; a ordem das linhas é a ordem das partes.

Nenhuma aba traz o número da NF-e de cada carga nem quais cargas cada pagamento agrupado cobre. Por isso existe o `pagamentos_agregados.csv`.

## Passo a passo

### 1. Converter a planilha

Rode com `python3 -I` (modo isolado), de fora da pasta dos dados:

```sh
python3 -I docs/ops/checks/tools/xlsx_to_csv.py ~/private/dryruns/planilha-AAAA-MM-DD/<planilha.xlsx> ~/private/dryruns/planilha-AAAA-MM-DD/csv
```

A pasta de saída fica com permissão 700 e cada arquivo com 600; o conversor recusa uma pasta de outro usuário e nunca escreve através de link simbólico. Para conferir as abas inteiras, use `--raw` antes do arquivo: ele copia todas as abas e colunas e põe um `'` antes de textos que uma planilha leria como fórmula.

### 2. (Opcional) Pagamentos que cobrem várias cargas

Quando um mesmo pagamento cobre várias cargas, preencha `pagamentos_agregados.csv`, uma linha por carga:

```csv
grupo,ticket,valor_pago,data_pago
P1,9001,12345.67,2026-01-31
P1,9002,12345.67,2026-01-31
```

`grupo` é qualquer nome; `valor_pago` (reais, ponto decimal) e `data_pago` (AAAA-MM-DD) são do pagamento inteiro e podem ficar vazios: vazio, o valor esperado é a soma das cargas e a data segue a janela normal; preenchida, a data tem de ser exatamente essa. Os números acima são fictícios, só para mostrar o formato.

### 3. (Opcional) Contrato não achado

O relatório acha o contrato do sistema pelo código da planilha nesta ordem: este mapa; o número do contrato igual ao código; o código escrito como palavra inteira nas observações do contrato; os mesmos dados (sacas, preço e datas de entrega). Achado pelo número ou pelas observações, as sacas e o preço do contrato têm de ser os da aba CONTRATOS VENDA; senão a carga fica bloqueada (`contrato_nao_confere`). Se o RC-1a disser "não encontrado" ou "ambíguo", preencha `mapa_contratos.csv`:

```csv
codigo_planilha,numero_sistema
<código da planilha>,<número do contrato no sistema, ex. 003/2026>
```

### 4. O usuário de banco só de leitura

Quem administra o banco cria o usuário `scvc_dryrun_recon` uma vez, **com a sua autorização**, e o remove depois da aplicação (1-H). Ele só lê as tabelas e colunas de que o relatório precisa, aceita uma conexão por vez e expira sozinho:

```sql
CREATE ROLE scvc_dryrun_recon LOGIN CONNECTION LIMIT 1 VALID UNTIL '<data, ex. 2027-01-31>';
\password scvc_dryrun_recon
ALTER ROLE scvc_dryrun_recon SET log_min_error_statement = panic;
ALTER ROLE scvc_dryrun_recon SET log_statement = 'none';
ALTER ROLE scvc_dryrun_recon SET log_min_duration_statement = -1;
ALTER ROLE scvc_dryrun_recon SET log_min_duration_sample = -1;
ALTER ROLE scvc_dryrun_recon SET log_transaction_sample_rate = 0;
GRANT CONNECT, TEMPORARY ON DATABASE <banco> TO scvc_dryrun_recon;
GRANT USAGE ON SCHEMA finance, inventory, weighing TO scvc_dryrun_recon;
GRANT SELECT ON finance.accounts, finance.transactions, finance.titles, finance.installments,
  finance.settlements, finance.sales, finance.sale_items, finance.sale_allocations, finance.contracts,
  finance.contract_buyers, finance.fiscal_notes, finance.offsets TO scvc_dryrun_recon;
GRANT SELECT ON inventory.products, inventory.harvests TO scvc_dryrun_recon;
GRANT SELECT (id, company_id, scale_code, external_id, deleted_at, second_weighing_at)
  ON weighing.tickets TO scvc_dryrun_recon;
```

- `\password` pede a senha sem deixá-la no histórico; nunca escreva a senha no comando.
- Os `ALTER ROLE` precisam de um superusuário e valem só para este usuário: os valores e os dados que o relatório carrega nunca vão para o log do servidor (`log_min_duration_sample` e `log_transaction_sample_rate` existem a partir do Postgres 13). Este usuário **não** recebe `default_transaction_read_only`: o relatório escreve nas suas tabelas temporárias (`TEMPORARY` acima); ele não tem permissão de escrita em nenhuma tabela do sistema.
- Se a versão em produção ainda não tiver `finance.sale_allocations`, tire essa tabela do GRANT (o relatório funciona sem ela).
- Depois das migrações das etapas 1-0 e 1-A/1-B, rode de novo um GRANT para as tabelas novas que já existirem: `finance.part_title_links`, `finance.part_title_link_ends`, `finance.transaction_uses`, `finance.transaction_use_ends`, `finance.sale_allocation_legacy_links` (o relatório as lê quando existem).
- Depois da 1-H: `REVOKE ALL ON ALL TABLES IN SCHEMA finance, inventory, weighing FROM scvc_dryrun_recon; REVOKE ALL ON SCHEMA finance, inventory, weighing FROM scvc_dryrun_recon; REVOKE ALL ON DATABASE <banco> FROM scvc_dryrun_recon; DROP ROLE scvc_dryrun_recon;`

### 5. Rodar

Uma sessão `psql`, no banco **principal** (não na réplica), **fora do horário de pico**. Rode de dentro da pasta dos CSVs (o script lê os arquivos da pasta atual).

Para os ids não ficarem no histórico do terminal, guarde as variáveis num arquivo privado, por exemplo `~/private/dryruns/variaveis.psql` (permissão 600), com os valores da nota privada de operação:

```text
\set company_id <uuid da empresa>
\set excluir_contratos <uuids dos contratos excluídos, separados por vírgula>
\set excluir_codigos_planilha <códigos da planilha que ficam fora>
\set excluir_tickets <tickets em revisão>
\set excluir_lancamentos <uuids dos lançamentos excluídos>
\set r8_venda <uuid>
\set r8_alocacao <uuid>
\set r8_titulo <uuid>
```

A senha vem do `~/.pgpass` (permissão 600) ou é pedida pelo `psql`; nunca na linha de comando. Se o banco não estiver na sua máquina, use `sslmode=verify-full` na conexão.

```sh
mkdir -p ~/private/dryruns && chmod 700 ~/private/dryruns
(
  umask 077
  cd ~/private/dryruns/planilha-AAAA-MM-DD/csv
  psql "host=<host> dbname=<banco> user=scvc_dryrun_recon sslmode=verify-full" -X -v ON_ERROR_STOP=1 \
    -f ~/private/dryruns/variaveis.psql \
    -f <repositório>/docs/ops/checks/reconciliation-dry-run.sql \
    > ~/private/dryruns/conciliacao-$(date +%Y%m%d-%H%M).txt 2>&1
)
```

- Os valores de exclusão e do RC-8 ficam só na nota privada e no arquivo de variáveis; **nunca** os escreva no repositório.
- Ajustes opcionais (no mesmo arquivo, com `\set`): `produto` (milho) e `safra` (2026) dizem quais contratos entram; `tolerancia_centavos` (100 = ± R$ 1,00); `janela_dias` (60); `dias_ticket` (1: diferença máxima entre a data da planilha e a da balança antes do aviso); `fuso` (America/Sao_Paulo).
- O script limita cada consulta a 60 segundos e não espera por bloqueios. Ele cria só tabelas temporárias da própria sessão, lê tudo numa única transação **somente leitura** e termina com `ROLLBACK`.

## Como ler cada seção

Valores em **centavos** (3200000 = R$ 32.000,00); quantidades em **sacas** (2 casas) ou **gramas**.

| Seção | O que mostra | O que conferir |
|---|---|---|
| RUN | data e hora, banco, empresa e quais estruturas novas o banco já tem | a data e a hora identificam a execução no seu "pode aplicar" |
| RC-0 | por conta: lançamentos, entradas, saídas, saldo e uma impressão digital | depois da aplicação, rodar de novo: **tudo idêntico**. Nada aqui pode mudar |
| RC-1a | cada contrato da planilha e o contrato do sistema achado, com a regra usada | `confere = t`, `codigo_duplicado = f`; "não encontrado"/"ambíguo" → passo 3 |
| RC-1b | contratos de Milho 2026 do sistema sem linha na planilha | se algum devia estar na planilha |
| RC-1c | cada carga: ticket, parte (1/2, 2/2…), contrato, como o ticket foi achado (`regra_ticket`) e a data dele na balança, situação da venda, valor da parte (sacas × preço do contrato) e o valor da planilha | **bloqueios** impedem a proposta: `ticket_nao_encontrado`, `ticket_ambiguo`, `contrato_nao_encontrado`, `contrato_ambiguo`, `contrato_nao_confere`, `codigo_duplicado_na_aba_contratos`, `venda_nao_encontrada`, `venda_cancelada_ou_estornada`, `mais_de_uma_venda`, `excluido`. **Avisos** não impedem, mas precisam de atenção: `venda_ja_precificada` (só muda depois da B5a), `comprador_diferente` (a venda é de outro parceiro; só passa depois da unificação de parceiros), `contrato_fora_do_escopo`, `contrato_sem_linha_na_aba_contratos`, `contrato_a_fixar` (dinheiro existente não vale para contrato a fixar), `preco_planilha_diferente`, `ticket_pelo_id_da_balanca` (achado pelo código interno da balança, não pelo número do ticket), `data_ticket_diferente` |
| RC-1d | por ticket: soma das partes contra o peso da venda | `alocada`; `parcialmente_alocada` ou `acima_do_peso_da_venda` mostram diferença entre planilha e balança |
| RC-1e | cargas da planilha sem contrato | só contagem |
| RC-2 | por contrato: entregue, precificado e recebido **hoje** e **depois** da proposta; diferença de conciliação; o que a planilha diz | se os números "depois" batem com a planilha; `acima_do_contrato = t` pede decisão |
| RC-3 | o dinheiro candidato de cada parte ou grupo, com os três critérios da regra | ver "Regra de casamento" abaixo |
| RC-3b | pagamentos que parecem cobrir várias cargas | dizer quais cargas cada um cobre (passo 2) |
| RC-3c | tickets do `pagamentos_agregados.csv` que não viraram parte | corrigir a lista ou a planilha |
| RC-4 | cada conta a receber ou lançamento usado: valor, já usado antes, proposto agora, "não alocado" depois | `rc4_acima_do_valor_deve_ser_0 = 0` |
| RC-5 | cada parte: proposta, dinheiro usado, recebido e a **Diferença de conciliação** (negativo = a menos) | as diferenças; elas só são mostradas, nunca viram conta nova (D-3) |
| RC-5b | o que não casou, por motivo | `ambiguo_varios_candidatos`, `ambiguo_grupo_parcial`, `ambiguo_dinheiro_disputado` (você escolhe), `sem_valor`, `sem_dinheiro_encontrado` |
| RC-6a | vendas da empresa por status | as `priced` dependem da B5a |
| RC-6b | contas a receber geradas das vendas da proposta que não viram dinheiro de nenhuma parte | sem baixa: ficariam "Estornado"; com baixa: **bloqueiam** (estornar a baixa antes) |
| RC-7a/b | cargas e lançamentos excluídos por regra | conferir a lista |
| RC-7c | valores de exclusão informados que não existem (contratos, lançamentos, tickets, códigos) | todos 0; senão há erro de digitação na nota |
| TOTAIS | partes, partes com proposta, valor das partes, dinheiro usado, recebido, diferenças, cargas bloqueadas | conferir com RC-2, RC-4 e RC-5b |
| RC-8 | o resíduo do teste do ticket 658: conta duplicada, venda e parte | todas `t` antes de remover a duplicada (a remoção é outra etapa, por comando auditado, nunca por este script) |

### Regra de casamento (RC-3)

Para cada parte, e também para grupos de partes (o ticket inteiro dividido, as suas listas do `pagamentos_agregados.csv` e as cargas do mesmo comprador no mesmo dia), o relatório procura:

- **contas a receber** do comprador da venda, não removidas nem estornadas, manuais ou importadas de NF-e, ou a conta da própria venda; e **lançamentos** manuais de entrada, não removidos (de qualquer conta);
- **valor**: o valor da conta ou do lançamento a até R$ 1,00 do valor da parte ou da soma do grupo;
- **data**: de 0 a 60 dias depois da carga (para a conta: a data da primeira baixa ou, sem baixa, o primeiro vencimento);
- **texto**: "ticket {número}" ou "NF-e {número}" (de nota emitida pelo sistema para a venda) na descrição; a conta da própria venda conta como texto; num grupo do `pagamentos_agregados.csv`, a sua lista substitui o texto.

É **completo** quem cumpre os três. Para cada parte, os grupos de que ela faz parte são vistos nesta ordem: a parte sozinha, o ticket, a sua lista, o dia. Vale o **primeiro grupo que tiver algum candidato completo**:

- com exatamente um candidato completo, ele vira a proposta;
- com mais de um, a parte fica `ambiguo_varios_candidatos`, sem tentar os grupos seguintes;
- se esse grupo não for o primeiro de todas as suas partes (por exemplo, uma parte do ticket casou sozinha e a outra só pelo ticket inteiro), as partes que o escolheram ficam `ambiguo_grupo_parcial`;
- se o mesmo dinheiro for escolhido por grupos diferentes, `ambiguo_dinheiro_disputado`.

O dinheiro de um candidato é dividido entre as partes do grupo pela ordem das cargas, cada uma até o seu valor; o que sobra fica "não alocado". Candidatos que cumprem só valor e data, ou só o texto, aparecem na lista para você decidir, nunca escolhidos. Como as descrições são texto livre, confira cada proposta.

## O que precisa da sua decisão

1. Cada parte do RC-5b: qual dinheiro usar (na tela, ou mandando a lista de cargas do pagamento).
2. Cada pagamento do RC-3b: quais cargas ele cobre.
3. Cada `comprador_diferente`, `acima_do_contrato`, `data_ticket_diferente` e diferença de conciliação.
4. Cada conta do RC-6b com baixa.
5. Depois de conferir tudo: "pode aplicar" citando a data e a hora da execução (seção RUN).
