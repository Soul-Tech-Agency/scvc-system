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

## Decisões PROVISÓRIAS
- Fila única de compilação Rust (`.maestri/cargo-q.sh`): máquina sobrecarregada (swap 6 GB, load 32/10 núcleos) às 23:15.

- Tarefas: membro que saiu da empresa aparece sem nome (em vez de "{nome} (não é mais membro)"), porque o party não tem consulta segura por empresa que inclua ex-membros. Corrigir depois com uma consulta nova no party.
- #46: códigos de cadastro removido ficam guardados até 24 h, inválidos, só para o limite; o dono pode ficar bloqueado até 1 h se alguém gastar as 3 tentativas do CPF (risco baixo aceito).
- #45 fatia 2: reenvio que não muda nenhum campo não grava nada; reenvio recusado não renomeia alias; sem regra nova para desconto em saída.
- Finanças #37/#21: escolhas abertas da doc tomadas pelo dev (422 sem tipo/mês; dias como número; ex-funcionário ainda tipo Funcionário pode receber; totais da posição nulos até a fatia 2 e o #32).

## Perguntas para você
- Push do build/first-round (vários commits novos desde 6d408a0).

## Problemas e incidentes
- 23:15: swap 6 GB e load 32; Rust passou a compilar um por vez, vitest com 2 workers.

- 23:50: frontend-dev rodou prettier --write por engano em 57 arquivos da pesagem; revertidos os 40 que só tinham formatação (backup guardado), os 17 com edição real estão sendo refeitos sem formatação.

- 00:35: QA de frontend reprovou a pesagem (#45) e o StepForm: 2 maiores, 2 menores; em correção. 2 testes do fiscal falham: um já falhava antes, outro instável sob carga.

## Saúde da máquina
- 23:15: load 32,4 / 10 núcleos; swap 6,0 de 7,0 GB; disco 8,5 GB livres; 4 terminais de role vivos.

## Rodando agora / próximo
- Pincel: StepForm + schema.ts. Prumo: QA do S-1 do #46. Malha: finanças #21/#37. Forja: Integração A (tarefas + staff no app).
