# Relatório da manhã — 26/10/2026 (rascunho, atualizado durante a noite)

## Resumo
- (em andamento)

## Feito (aprovado e commitado no build/first-round, sem push)
- #45 fatia 1, estoque pelo peso final: bdd5817
- #35 tarefas (fatias 1 e 2): fdb8e41
- Telas de finanças #43/#28/#29: c757e7d
- Docs do PO/designer + docs/delivery: 4fd5da1
- #34/#36 staff (funcionários e ponto, fatia 1): 922d287
- #45 fatia 2, reenvio da balança: 9571908, OpenAPI 996de2e
- Tarefas e staff ligados ao app, dependências com alerta atualizadas, #46 contas sem e-mail (backend): e65a86a
- #37 pagamento de funcionários e #21 fatia 1 posição da safra (backend): 2ad4eb9
- Secagem #38 (custo por saca e caderno do secador) e compras #40 fatia 1 ligadas ao app (backend): 055f301
- #21 fatia 2 (saldo por dono) e #31 painel de capacidade de recebimento (backend): 5b7b92a
- #33 armazenamento de fotos e vídeos (infra compartilhada, backend): ed268f1
- Painel de capacidade de recebimento #31, donos na posição da safra #21 fatia 2, sócios e prazos nas configurações (telas): 9988af8
- Telas de pedidos de compra #40 fatia 1 (pedidos, cotações, aprovação, loja escolhida): 12b6976
- Menu com as telas novas, nomes das permissões, impressão sem o menu, schema.ts: ver log 2026-10-26-frontend-integration
- Marca 'É umidade' nos descontos da balança: c904423
- Telas da secagem #38 (custo por saca, secadores e silos, caderno do secador): 83bbb43
- Telas de pagamento de funcionários (#37) e posição da safra (#21 fatia 1): aeb8e83
- Telas do staff (funcionários e ponto, fatia 1): 05f04d1
- Telas das tarefas #35 (áreas, setores, tarefas, minhas tarefas, resumo do mês, observações): d476a7a
- Telas: pesagem #45 (peso final, 'Corrigido pela balança') e #46 contas sem e-mail; resumo de erros nas edições de contrato e nota: 3e0524c

## Decisões PROVISÓRIAS
- Fila única de compilação Rust (`.maestri/cargo-q.sh`): máquina sobrecarregada (swap 6 GB, load 32/10 núcleos) às 23:15.

- Tarefas: membro que saiu da empresa aparece sem nome (em vez de "{nome} (não é mais membro)"), porque o party não tem consulta segura por empresa que inclua ex-membros. Corrigir depois com uma consulta nova no party.
- #46: códigos de cadastro removido ficam guardados até 24 h, inválidos, só para o limite; o dono pode ficar bloqueado até 1 h se alguém gastar as 3 tentativas do CPF (risco baixo aceito).
- #45 fatia 2: reenvio que não muda nenhum campo não grava nada; reenvio recusado não renomeia alias; sem regra nova para desconto em saída.
- Finanças #37/#21: escolhas abertas da doc tomadas pelo dev (422 sem tipo/mês; dias como número; ex-funcionário ainda tipo Funcionário pode receber; totais da posição nulos até a fatia 2 e o #32).
- Secagem #38 fatia 1: lista de custos em {data:{items}}; categoria removida no financeiro continua na lista; no máximo 50 categorias; coluna "Umidade" no fim do CSV de códigos.

## Perguntas para você
- APROVAÇÃO DE BANCO (#39 talhões): a migration do estoque troca a regra 'safras da mesma cultura não se sobrepõem' por 'não se sobrepõem na mesma cultura e mesmo tipo (verão/safrinha/inverno)'. Nenhum dado muda, mas apaga uma constraint, e a regra do projeto exige sua aprovação. Recomendo aprovar; o merge do #39 espera.
- Valor máximo de dinheiro (segurança L-1): hoje nenhum valor do financeiro tem teto; um pagamento gigante quebra os totais da própria empresa. (a) um teto único no projeto, ex. R$ 100 bilhões, em toda entrada de dinheiro; (b) sem teto, somas lidas como numeric com 422 no estouro. Recomendo (a).
- Push do build/first-round (vários commits novos desde 6d408a0).

- #39 talhões: aceitar que um plantio cuja única despesa foi removida possa ser apagado, deixando o lançamento removido apontando para um plantio que não existe mais (nome do plantio vazio)? Recomendo aceitar.

- Quem vê os nomes dos sócios (segurança L-2): hoje qualquer membro e chave de integração vê os nomes completos nas configurações do financeiro, como a spec diz. (a) manter; (b) nomes só para o dono e quem tem partner:read ou receiving_capacity:read. Recomendo (b).

## Problemas e incidentes
- 23:15: swap 6 GB e load 32; Rust passou a compilar um por vez, vitest com 2 workers.

- 23:50: frontend-dev rodou prettier --write por engano em 57 arquivos da pesagem; revertidos os 40 que só tinham formatação (backup guardado), os 17 com edição real estão sendo refeitos sem formatação.

- 00:35: QA de frontend reprovou a pesagem (#45) e o StepForm: 2 maiores, 2 menores; em correção. 2 testes do fiscal falham: um já falhava antes, outro instável sob carga.

- 01:05: QA da Integração C (Sonda) caiu com 'Connection lost mid-response'; proxy Headroom estava de pé (porta 6767), retomado no mesmo terminal às 01:23.

- 03:42: disco caiu para 6 GB por caches de build esquecidos dentro dos worktrees (backend/target); apagados os de worktrees parados (~13 GB).

## Saúde da máquina
- 23:15: load 32,4 / 10 núcleos; swap 6,0 de 7,0 GB; disco 8,5 GB livres; 4 terminais de role vivos.

## Rodando agora / próximo
- Pincel: StepForm + schema.ts. Prumo: QA do S-1 do #46. Malha: finanças #21/#37. Forja: Integração A (tarefas + staff no app).
