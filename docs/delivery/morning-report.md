# Relatório da manhã — 26/10/2026 (fechado às 05:50; sigo atualizando até você responder)

## Resumo
- Avançou: 13 entregas entraram no `build/first-round` durante a noite: 7 de backend (pesagem, staff, tarefas, contas sem e-mail, finanças, secagem, compras, painel de capacidade, armazenamento de arquivos) e 9 conjuntos de telas, todos com QA e, onde pede, revisão de segurança.
- Travou: o #39 (talhões) espera a sua aprovação de banco; o #32 (fechar safra) está na última integração; nada foi enviado ao GitHub depois de 6d408a0 (92 commits locais).
- A máquina chegou a load 32 e swap 6 GB às 23:15; com a fila única de compilação ficou estável (agora load 7, swap 3 GB, 18 GB livres).

## Feito (aprovado e commitado no `build/first-round`, sem push)
Backend:
- #45 fatia 1, estoque pelo peso final: bdd5817
- #35 tarefas, fatias 1 e 2: fdb8e41
- #34/#36 funcionários e ponto, fatia 1: 922d287
- #45 fatia 2, reenvio da balança atualiza o ticket: 9571908 (OpenAPI 996de2e)
- Tarefas e staff ligados ao app, 3 dependências com alerta atualizadas, #46 contas sem e-mail: e65a86a
- #37 pagamento de funcionários e #21 fatia 1 posição da safra: 2ad4eb9
- #38 secagem (custo por saca e caderno do secador), consultas do financeiro, #40 compras fatia 1 ligadas ao app: 055f301
- #21 fatia 2 (saldo por dono) e #31 painel de capacidade de recebimento: 5b7b92a
- #33 armazenamento de fotos e vídeos (infra compartilhada): ed268f1
- #32 fechar safra, fatias 1 e 2 (backend, 06:20): fdfb7ec

Telas:
- #43/#28/#29 número do contrato, corretor, padrões de classificação: c757e7d
- #45 pesagem (peso final, "Corrigido pela balança") e #46 contas sem e-mail: 3e0524c
- #35 tarefas (áreas, setores, tarefas, minhas tarefas, resumo do mês, observações): d476a7a
- #34/#36 funcionários e ponto: 05f04d1
- #37 pagamento de funcionários e #21 posição da safra: aeb8e83 (+ celular e data de pagamento: c10cb28)
- #38 secagem: 83bbb43; marca "É umidade" nos descontos da balança: c904423
- Menu com as telas novas, nomes das permissões, impressão sem o menu: 1bedf75
- #40 pedidos de compra: 12b6976
- #31 painel de capacidade, donos na posição da safra, sócios e prazos: 9988af8 (+ ajustes: fd53e43)

Docs e registro: 4fd5da1, d3fbbcf (backlog acertado com o código), `docs/delivery/` (quadro, decisões, um log por entrega).

## Progresso até o próximo marco (fechar a terceira rodada)
- 18 itens prontos para construir no começo da noite (#21, #26–#29, #31–#40, #43, #45, #46).
- 15 completos, com backend e telas: #21, #26, #27, #28, #29, #31, #33 (infra), #34, #36 fatia 1, #35 fatias 1–2, #37, #38 fatias 1–2, #40 fatia 1, #43, #45, #46. Avançaram durante a noite: todos esses, menos #26–#29 e #43, que já estavam prontos (o #26 estava pronto desde 17/10 e o backlog não mostrava).
- Faltam: #32 fechar safra (backend no build/first-round desde 06:20; telas a fazer); #39 talhões (fatia 1 aprovada, espera você); #35 fatia 3 fotos e vídeos (backend em construção).

## Decisões PROVISÓRIAS (todas em `docs/delivery/decisions.md`)
- Fila única de compilação Rust (`.maestri/cargo-q.sh`) e vitest com 2 workers: a máquina estava sobrecarregada.
- Tarefas: quem saiu da empresa aparece sem nome, porque não há consulta segura por empresa que inclua ex-membros.
- Tarefas: salvar uma observação de vistoria leva à página dela, e "Ver no relatório do dia" fica escondido até essas telas existirem; a tela inicial de quem não vê nada é "Minhas tarefas" até a tela "Hoje" existir.
- #46: códigos de um cadastro substituído ficam até 24 h, inválidos, só para o limite; no máximo 3 substituições por CPF por hora; aceitei o risco baixo de alguém tomar um CPF cujo cadastro ainda não foi confirmado.
- #45 fatia 2: reenvio sem mudança não grava nada; reenvio recusado não renomeia alias; nenhuma regra nova para desconto em saída.
- Finanças #37/#21: 422 sem tipo ou mês; dias como número; ex-funcionário ainda tipo Funcionário pode receber; sem teto de valor no pagamento (somas protegidas); "pago a {nome}" sem a data, porque a API não manda.
- Secagem #38: no máximo 50 categorias de custo; categoria removida continua na lista; coluna "Umidade" no fim do CSV; só o dono apaga de vez secador, silo ou turno; "Hora" abre lista simples no celular.
- #21/#31: prazo conta de segunda a sexta a partir do dia seguinte (feriados contam como úteis, como a spec diz); no máximo 50 sócios; texto "O risco de prazo acabou: a companhia já não paga o produtor antes de receber.".
- #32 fechar safra: sobra na prévia vale a lousa em vigor; só o dono reabre; o próprio ramo do #32 criou os 3 eventos no núcleo compartilhado.
- #33: limites em MB binário; MP4 só com marca de vídeo; o proxy precisa de timeout de corpo na rota de mídia (documentado).
- Staff: ações de ligar conta escondidas sem a permissão de ajustar ponto (segue a sua regra de 25/10).

## Perguntas para você (as mais urgentes primeiro)
1. Aprovação de banco do #39 (talhões): a migration do estoque troca a regra "safras da mesma cultura não se sobrepõem" por "não se sobrepõem na mesma cultura e no mesmo tipo (verão, safrinha, inverno)". Nenhum dado muda, mas apaga uma constraint. (a) aprovar; (b) não aprovar e repensar o tipo da safra. Recomendo (a). O merge do #39 espera.
2. Push do `build/first-round` para o GitHub (92 commits desde 6d408a0). (a) push agora; (b) esperar. Recomendo (a), para ter cópia fora da máquina.
3. Valor máximo de dinheiro (segurança): nenhum valor do financeiro tem teto, e um valor absurdo quebra os totais da própria empresa. (a) um teto único, por exemplo R$ 100 bilhões, em toda entrada de dinheiro; (b) sem teto, com 422 quando a soma estoura. Recomendo (a).
4. Quem vê os nomes dos sócios (segurança): hoje qualquer membro e chave de integração vê os nomes nas configurações do financeiro, como a spec diz. (a) manter; (b) nomes só para o dono e quem tem permissão de parceiros ou do painel. Recomendo (b).
5. #39: apagar um plantio cuja única despesa foi removida deixa o lançamento removido apontando para um plantio que não existe mais. (a) aceitar; (b) bloquear. Recomendo (a).
6. A sequência A, B, A da balança deixa o ticket em B, porque o terceiro envio conta como repetido (é o que a spec diz). (a) manter; (b) o último envio sempre vence. Recomendo (a).

## Problemas e incidentes
- 23:15: load 32 e swap 6 GB; compilação Rust passou a ser uma por vez.
- 23:50: um frontend-dev rodou o formatador em 57 arquivos da pesagem; desfiz os 40 que só tinham formatação (com backup) e os outros foram refeitos.
- 01:05: um QA caiu com "Connection lost mid-response"; o proxy Headroom estava no ar; retomado no mesmo terminal.
- 03:42: disco em 6 GB por caches de build esquecidos dentro dos worktrees; apaguei os de worktrees parados (cerca de 13 GB).
- Reprovações (todas corrigidas e aprovadas na volta): #46 segurança 1 alta (enxurrada de códigos no WhatsApp); staff segurança 1 média (ligar a própria conta a outro funcionário); finanças 1 maior (dias absurdos derrubavam a requisição); telas das tarefas 6 maiores; telas da pesagem e StepForm 2 maiores; staff 1 maior; "É umidade" 2 maiores.
- Testes instáveis: 2 do fiscal (um falhava antes desta noite, outro só sob carga); 1 da pesagem (`ticket-correction-states.test.tsx:638`) sob carga.
- O e2e (Playwright) não rodou em nenhuma entrega desta noite, por causa do limite da máquina; o Code Reviewer independente também não rodou.

## Saúde da máquina
- 05:47: load 7,0 em 10 núcleos; swap 3,0 de 4,1 GB; disco 18 GB livres; 3 terminais de role vivos (pico de 5).

## Headroom
- Proxy local na porta 6767, sempre no ar. Uma queda de resposta às 01:05, sem precisar reiniciar. Economia vista nos terminais: de 2 mil a 22 mil tokens por sessão.

## Contas do Claude
- Nenhuma bateu no limite. Uso visto nos terminais às 05:47: 19% na janela de 5 h e 44% na semana.

## Rodando agora / próximo
- Rodando: Forja, Integração F (liga o #32 fechar safra ao app); Malha, #35 fatia 3 fotos e vídeos (backend); Lupa, QA do `schema.ts` regenerado e da troca do atalho das configurações de compras.
- Próximo: QA e merge da Integração F; telas do #32; QA e segurança das fotos e vídeos; o #39 quando você aprovar; os ajustes de spec listados para o designer.
