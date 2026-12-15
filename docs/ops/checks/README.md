# Conferência dos contratos com a planilha (simulação 1-D, somente leitura)

Este relatório mostra, para cada contrato de venda de Milho 2026 da empresa, o que aconteceria se as cargas da planilha fossem divididas entre os contratos: qual parte cada carga viraria e qual dinheiro já registrado (conta a receber ou lançamento) seria usado. **Ele não muda nada no sistema.** Serve para você conferir e, se estiver certo, dizer "pode aplicar" citando a data e a hora da execução.

Base: ADR 0043 seções 8 e 12.7 e a especificação `docs/product/features/contract-reconciliation.md` (AC-48).

## Arquivos

| Arquivo | O que é |
|---|---|
| `reconciliation-dry-run.sql` | o relatório (checagens RC-0 a RC-8) |
| `tools/xlsx_to_csv.py` | converte as abas da planilha em CSV (só Python padrão, sem pacotes) |

A planilha, os CSVs e a saída do relatório têm dados pessoais: **nunca** entram no repositório. A planilha e os CSVs ficam numa pasta sua (por exemplo `inbox/`, que o git ignora); a saída vai para `~/private/dryruns/`, com permissão só sua, e é apagada depois da aplicação (1-H).

## Mapeamento da planilha

O conversor lê apenas os valores já calculados das células (não executa fórmulas nem macros) e confere o nome de cada coluna; se uma coluna mudar de nome, ele para e avisa. Linhas de explicação no fim das abas são ignoradas.

| Aba | CSV | Colunas usadas → campo |
|---|---|---|
| CONTRATOS VENDA | `contratos_venda.csv` | CONTRATO → `codigo`; COMPRADOR → `comprador`; PRODUTO; SAFRA; SC CONTRATADAS → `sacas`; PREÇO FIXO R$/SC → `preco_saca` (vazio = a fixar); TIPO PREÇO; ENTREGA INÍCIO / FIM; RECEBIMENTO PREVISTO; VALOR RECEBIDO; STATUS. Só linhas com contrato e sacas |
| SAÍDA | `saida.csv` | DATA; COMPRADOR (destino da carga, só informativo); KG → `kg` (a parte usa os quilos, que são exatos; SACAS é arredondado); SACAS; TICKET (só dígitos); CONTRATO VENDA → `contrato` (vazio = carga sem contrato); R$/SC; VALOR; FORMA PAGTO; VENCIMENTO; PAGO EM (texto: data, "x" ou vazio; só informativo); STATUS |
| FIXAÇÕES | `fixacoes.csv` | DATA; TIPO; CONTRATO; SACAS FIXADAS; R$/SC; VALOR; PAGO EM. Usado só para mostrar as sacas fixadas na planilha por contrato de venda |
| — | `pagamentos_agregados.csv` | criado vazio; você preenche (abaixo) |
| — | `mapa_contratos.csv` | criado vazio; só se algum contrato não for achado (abaixo) |

Não usadas: **CONTRATOS COMPRA** e **TRANSFERÊNCIA** (o lado da compra é a etapa 1-G; hoje nenhuma linha de transferência aponta para contrato), **CONTROLE**, **GRÁFICOS** e **LISTA** (resumos e listas auxiliares). Uma carga dividida entre contratos aparece na SAÍDA como várias linhas com o mesmo ticket; a ordem das linhas é a ordem das partes.

Nenhuma aba traz o número da NF-e de cada carga nem quais cargas cada pagamento agrupado cobre. Por isso existe o `pagamentos_agregados.csv`.

## Passo a passo

### 1. Converter a planilha

Rode com `python3 -I` (modo isolado), fora da pasta da planilha:

```sh
python3 -I docs/ops/checks/tools/xlsx_to_csv.py <planilha.xlsx> <pasta-dos-csv>
```

A pasta é criada com permissão só sua. Para conferir as abas inteiras (todas as colunas), use `--raw` antes do arquivo.

### 2. (Opcional) Pagamentos que cobrem várias cargas

Quando um mesmo pagamento cobre várias cargas, preencha `pagamentos_agregados.csv`, uma linha por carga:

```csv
grupo,ticket,valor_pago,data_pago
P1,9001,12345.67,2026-01-31
P1,9002,12345.67,2026-01-31
```

`grupo` é qualquer nome; `valor_pago` (reais, ponto decimal) e `data_pago` (AAAA-MM-DD) são do pagamento inteiro e podem ficar vazios: vazio, o valor esperado é a soma das cargas e a data segue a janela normal; preenchida, a data tem de ser exatamente essa. Os números acima são fictícios, só para mostrar o formato.

### 3. (Opcional) Contrato não achado

O relatório acha o contrato do sistema pelo código da planilha nesta ordem: este mapa; o número do contrato igual ao código; o código escrito nas observações do contrato; os mesmos dados (sacas, preço e datas de entrega). Se o RC-1a disser "não encontrado" ou "ambíguo", preencha `mapa_contratos.csv`:

```csv
codigo_planilha,numero_sistema
<código da planilha>,<número do contrato no sistema, ex. 003/2026>
```

### 4. Rodar

Uma sessão `psql`, no banco **principal** (não na réplica), fora do horário de pico, com o usuário só de leitura `scvc_dryrun`. Rode de dentro da pasta dos CSVs (o script lê os arquivos da pasta atual):

```sh
mkdir -p ~/private/dryruns && chmod 700 ~/private/dryruns
cd <pasta-dos-csv>
umask 077
psql "<conexão do usuário scvc_dryrun>" -X -v ON_ERROR_STOP=1 \
  -v company_id=<uuid da empresa> \
  -v excluir_contratos=<uuids dos contratos excluídos, separados por vírgula> \
  -v excluir_codigos_planilha=<códigos da planilha que ficam fora> \
  -v excluir_tickets=<tickets em revisão> \
  -v excluir_lancamentos=<uuids dos lançamentos excluídos> \
  -v r8_venda=<uuid> -v r8_alocacao=<uuid> -v r8_titulo=<uuid> \
  -f <repositório>/docs/ops/checks/reconciliation-dry-run.sql \
  > ~/private/dryruns/conciliacao-$(date +%Y%m%d-%H%M).txt 2>&1
```

- Os valores de exclusão e do RC-8 estão na nota privada de operação; **nunca** os escreva no repositório.
- Ajustes opcionais: `-v produto=milho` e `-v safra=2026` (quais contratos entram: produto e safra contêm esse texto), `-v tolerancia_centavos=100` (± R$ 1,00) e `-v janela_dias=60`.
- O script limita cada consulta a 60 segundos e não espera por bloqueios. Ele cria só tabelas temporárias da própria sessão, lê tudo numa única transação **somente leitura** e termina com `ROLLBACK`.

O usuário `scvc_dryrun` precisa apenas disto (quem administra o banco cria uma vez, com a sua autorização):

```sql
CREATE ROLE scvc_dryrun LOGIN PASSWORD '<senha>';
GRANT CONNECT, TEMPORARY ON DATABASE <banco> TO scvc_dryrun;
GRANT USAGE ON SCHEMA finance, weighing, inventory TO scvc_dryrun;
GRANT SELECT ON ALL TABLES IN SCHEMA finance, weighing, inventory TO scvc_dryrun;
```

## Como ler cada seção

Valores em **centavos** (3200000 = R$ 32.000,00); quantidades em **sacas** (2 casas) ou **gramas**.

| Seção | O que mostra | O que conferir |
|---|---|---|
| RUN | data e hora, banco, empresa e quais estruturas novas o banco já tem | a data e a hora identificam a execução no seu "pode aplicar" |
| RC-0 | por conta: lançamentos, entradas, saídas, saldo e uma impressão digital | depois da aplicação, rodar de novo: **tudo idêntico**. Nada aqui pode mudar |
| RC-1a | cada contrato da planilha e o contrato do sistema achado, com a regra usada | `confere = t`; "não encontrado"/"ambíguo" → passo 3 |
| RC-1b | contratos de Milho 2026 do sistema sem linha na planilha | se algum devia estar na planilha |
| RC-1c | cada carga: ticket, parte (1/2, 2/2…), contrato, situação da venda, valor da parte (sacas × preço do contrato) e o valor da planilha | **bloqueios** impedem a proposta: `ticket_nao_encontrado`, `contrato_nao_encontrado`, `contrato_ambiguo`, `ticket_ambiguo`, `venda_nao_encontrada`, `venda_cancelada_ou_estornada`, `mais_de_uma_venda`, `excluido`. **Avisos** não impedem, mas precisam de atenção: `venda_ja_precificada` (só muda depois da B5a), `comprador_diferente` (a venda é de outro parceiro; só passa depois da unificação de parceiros), `contrato_fora_do_escopo`, `contrato_a_fixar` (dinheiro existente não vale para contrato a fixar), `preco_planilha_diferente` |
| RC-1d | por ticket: soma das partes contra o peso da venda | `alocada`; `parcialmente_alocada` ou `acima_do_peso_da_venda` mostram diferença entre planilha e balança |
| RC-1e | cargas da planilha sem contrato | só contagem |
| RC-2 | por contrato: entregue, precificado e recebido **hoje** e **depois** da proposta; diferença de conciliação; o que a planilha diz | se os números "depois" batem com a planilha; `acima_do_contrato = t` pede decisão |
| RC-3 | o dinheiro candidato de cada parte ou grupo, com os três critérios da regra | ver "Regra de casamento" abaixo |
| RC-3b | pagamentos que parecem cobrir várias cargas | dizer quais cargas cada um cobre (passo 2) |
| RC-4 | cada conta a receber ou lançamento usado: valor, já usado antes, proposto agora, "não alocado" depois | `rc4_acima_do_valor_deve_ser_0 = 0` |
| RC-5 | cada parte: proposta, dinheiro usado, recebido e a **Diferença de conciliação** (negativo = a menos) | as diferenças; elas só são mostradas, nunca viram conta nova (D-3) |
| RC-5b | o que não casou, por motivo | `ambiguo` (mais de um candidato completo: você escolhe) e `sem_dinheiro_encontrado` |
| RC-6a | vendas da empresa por status | as `priced` dependem da B5a |
| RC-6b | contas a receber geradas das vendas da proposta que não viram dinheiro de nenhuma parte | sem baixa: ficariam "Estornado"; com baixa: **bloqueiam** (estornar a baixa antes) |
| RC-7 | cargas e lançamentos excluídos por regra | conferir a lista; `rc7_ids_informados_nao_achados_deve_ser_0 = 0` |
| TOTAIS | soma dos valores das partes, do dinheiro usado e das diferenças | as três identidades `t` |
| RC-8 | o resíduo do teste do ticket 658: conta duplicada, venda e parte | todas `t` antes de remover a duplicada (a remoção é outra etapa, por comando auditado, nunca por este script) |

### Regra de casamento (RC-3)

Para cada parte, e também para grupos de partes (o ticket inteiro dividido, as cargas do mesmo comprador no mesmo dia e os grupos do `pagamentos_agregados.csv`), o relatório procura:

- **contas a receber** do comprador da venda, não removidas nem estornadas, manuais ou importadas de NF-e, ou a conta da própria venda; e **lançamentos** manuais de entrada, não removidos (de qualquer conta);
- **valor**: o valor da conta ou do lançamento a até R$ 1,00 do valor da parte ou da soma do grupo;
- **data**: de 0 a 60 dias depois da carga (para a conta: a data da primeira baixa ou, sem baixa, o primeiro vencimento);
- **texto**: "ticket {número}" ou "NF-e {número}" (de nota emitida pelo sistema para a venda) na descrição; a conta da própria venda conta como texto; num grupo do `pagamentos_agregados.csv`, a sua lista substitui o texto.

É **completo** quem cumpre os três. Só quando um grupo tem **exatamente um** candidato completo ele vira proposta; vale primeiro a parte sozinha, depois o ticket, depois a sua lista, depois o dia. O dinheiro de um candidato é dividido entre as partes do grupo pela ordem das cargas, cada uma até o seu valor; o que sobra fica "não alocado". Candidatos que cumprem só valor e data, ou só o texto, aparecem na lista para você decidir, nunca escolhidos. Como as descrições são texto livre, confira cada proposta.

## O que precisa da sua decisão

1. Cada `ambiguo` e cada `sem_dinheiro_encontrado` do RC-5b: qual dinheiro usar (na tela, ou mandando a lista de cargas do pagamento).
2. Cada pagamento do RC-3b: quais cargas ele cobre.
3. Cada `comprador_diferente`, `acima_do_contrato` e diferença de conciliação.
4. Cada conta do RC-6b com baixa.
5. Depois de conferir tudo: "pode aplicar" citando a data e a hora da execução (seção RUN).
