# Perguntas para o Luan — 2026-12-15

Uma lista só, com tudo o que ainda espera resposta. Responda "aceito todas as recomendações" e liste só as que mudar (ex.: "Q-31: b"). Pessoas aparecem por código (S1 = sócio da Fazenda).

## 1. Aprovações de banco de dados

| # | Pergunta | Recomendado |
|---|---|---|
| R2-Q8 | Criar o índice "empresa + código" nas tabelas de produtos, safras e movimentos do estoque (garante que nada aponte para outra empresa; não muda nem apaga dado; o de movimentos é criado sem travar o sistema) | aprovar |

## 2. Rateio, divisão de ticket e vários CNPJs (ADR 0043/0044)

| # | Pergunta | Recomendado |
|---|---|---|
| U-1 | Usar um lançamento de um mês já fechado como dinheiro de uma parte | recusar |
| U-2 (= A-3) | "Gerar a diferença" some nas partes pagas com dinheiro já lançado (e não por data) | sim |
| U-3 | Conta a receber recebida em parte: o recebido vai primeiro para a parte mais antiga | sim |
| U-4 | Desenhar em seguida "Funrural só com nota do produtor" para todas as compras | sim |
| U-5 | A divisão pelo assistente vai para produção junto com o R2, depois do "pode aplicar" no teste do R2 | manter |
| U-6 | Corrigir no lugar a guia mensal do Funrural quando uma compra muda de contrato, com antes/depois, só enquanto a guia não foi paga | sim |
| U-7 | Contratos com comprador adicional de outra raiz de CNPJ: rodar antes a consulta só de leitura | sim |
| U-8 | Ticket estornado depois que o dinheiro dele já entrou: vai para a lista "Vendas estornadas com recebimento" | sim |
| U-9 | Contrato "a fixar" só com "Gerar conta a receber" por enquanto | sim |
| U-10 | Confirma que o sistema não emite NF-e sozinho | confirmo |
| U-11 | Documentos do parceiro editados só em "Documentos fiscais" | sim |
| U-12 | Sem limite de registros listados ao desfazer uma unificação | sim |
| U-13 | Botão "Tornar unificação definitiva", só do dono, antes de excluir um parceiro unificado | sim |

## 3. "Não cobrar" (#140)

| # | Pergunta | Recomendado |
|---|---|---|
| W-4 | Quirera dos outros parceiros: primeiro fazer a quirera da limpeza entrar no estoque próprio (#127 S5); se urgente, zerar como perda | (a); (c) se urgente |
| W-10 | As 4 contas "pagas pela Cerealista" (R$ 533,50): converter com o que já existe, item por item, guiado | sim |
| W-12 | Estornar um "Não cobrar" não devolve a comissão estornada junto | sim |
| D-1 | A prévia preparada pelo assistente é refeita quando o dono abre a tela | sim |
| D-2 | O débito proposto ao corretor só aparece na prévia (sem caixa para desmarcar) | sim |

## 4. Conta de sócio (#128)

| # | Pergunta | Recomendado |
|---|---|---|
| Q-22 | As contas antigas de S1, ao irem para a conta dele, saem das despesas dos meses em que foram pagas (só meses não fechados, com simulação) | sim |
| Q-23 (sócio) | A quantidade inicial de milho de S1 entra como saldo inicial no estoque dele, pela simulação e com "pode aplicar" | sim |
| Q-24 | Esconder a opção "Retiradas de sócios sem taxa" (#123), já que sócio é isento sempre; nada apagado do banco | sim |
| Dado | Quantidade inicial de milho de S1 | você informa |
| Dado | Como o aporte de R$ 50.000,00 do Carlos está lançado hoje | você informa |

## 5. Estoque igual à realidade (#127, ADR 0046)

| # | Pergunta | Recomendado |
|---|---|---|
| G-18 | Porto: armazenagem cobrada na entrada (R$ 82.470,00) ou na saída (R$ 74.082,00) | entrada |
| Q-28 | Ajustar o início da Soja verão 2026/27 para quando a colheita começa de verdade | sim |
| Q-29 | Contrato cheio fica "Contrato completo" e você o fecha | sim |
| Q-30 | Quirera devida paga em quirera, quilo por quilo | sim |
| R2-Q1 | Cobrar dívida de grão abaixo da lousa do dia (ou sem lousa): só o dono. Até a resposta, vale a regra já aprovada e o "Cobrar" não é construído | só o dono |
| R2-Q2 | Motivo do "não cobrar" de grão: 10 a 200 caracteres | sim |
| R2-Q3 | Desmarcar "Não é depositante" com tickets esperando: avisa quantos e só desmarca com confirmação; o assistente nunca desmarca | sim |
| R2-Q4 | Qualquer lançamento manual que aumente o saldo negativo de um parceiro (correção do estoque próprio, entrada manual, ajuste) fica só com o dono | sim |
| R2-Q4b | Alerta de WhatsApp também para "Dono a confirmar" | sim |
| R2-Q5 | A quantidade inicial de milho de S1 entra na mesma safra da dívida | sim |
| R2-Q7 | Ajustar a quirera da Cerealista para "contagem física + o que os parceiros devem", safra por safra | sim |
| P-1 | Converter a dívida de S1 em reais tira o milho do estoque da Cerealista e é recusado se faltar milho | manter a recusa |
| Q-1 | Vencimento da conta a receber ao cobrar dívida de grão: campo "Vencimento", padrão hoje, até 1 ano | sim |
| Dados | De quem são as ~549 sc e as 2,85 sc de P2; semente e preço para P3; contagem física dos resíduos | você informa |

## 6. Fechamento de mês (#129, ADR 0045)

| # | Pergunta | Recomendado |
|---|---|---|
| Q-31 | Fechar um mês trava também os meses anteriores daquela conta | sim |
| Q-25 | 5 anos de guarda do extrato contados de 1º de janeiro do ano seguinte (regra fiscal) | sim |
| Q-32 | Só o dono dá as permissões "Enviar extrato" e "Conciliar extrato" | sim |
| Q-33 | Guias e rateios da folha travam com o mês fechado | sim |
| Q-34 | Trocar o talhão de uma conta já paga num mês fechado fica travado | sim |
| Q-35 | Ticket com data em mês fechado fica "recusado: mês fechado no financeiro", com filtro, e entra sozinho ao reabrir (provisório) | sim |
| Q-27 | Extratos guardados como vieram do banco até o fim do prazo; aparecem na revisão de nomes como "Guarda obrigatória por lei" | sim |
| Q-28 (fech.) | "Reabrir mês" reabre só aquele mês | sim |
| Q-29 (fech.) | Conciliação manual soma valores com sinais diferentes | sim |
| Q-30 (fech.) | Funrural segurado por mês fechado é corrigido quando o dono roda o recálculo | sim |
| Q-21 | Liberar o fechamento do mês antes da trava do estoque, com o aviso "Neste mês o estoque ainda não fica travado." | sim |
| Q-22 (fech.) | Num mês fechado ficam livres títulos sem baixa, contratos, fixações e cancelamentos sem baixa; a troca (barter) trava | sim |
| Q-23 (fech.) | Conta que só começa a fechar depois de um mês não é exigida para fechar esse mês | sim |
| Q-24 | Anexar ou trocar o PDF do contador numa folha de mês fechado | permitir |
| Q-26 | A marca "Alterado após o fechamento" some ao reabrir e fechar de novo (fica no histórico) | sim |
| Q-D2 | "Sem extrato" e primeiro mês só mudam enquanto a conta não tem mês fechado | sim |
| Q-D3 | "Marcar como conferida" fica para depois | sim |
| Dado | OFX e CSV de exemplo do Sicredi, sem dados sensíveis | você envia |

## 7. Consultas só de leitura para rodar em produção

1. `title-partner-check.sql` (título do ticket 1096) — agent/waive-s0.
2. `waive-s0-intercompany.sql` (versão corrigida, sem "Bandeirantes") — agent/waive-s0.
3. `negative-partner-balances-by-category.sql` (saldos negativos por tipo de produto; responde R2-Q6) — agent/ik8.

## 8. Planilha

A planilha "Controle de Estoque / Contratos / Fixações" e as cargas de cada pagamento agrupado, para o relatório de teste do rateio.

## 9. Textos de tela para aprovar

Os textos marcados "proposto" nas telas de: fechamento de mês (`frontend/docs/design/screens/finance/period-close-*.md`, `reconciliation.md` em agent/ux-close), estoque (`screens/inventory/grain-debt*.md`, `cleaning-residue.md`, `screens/weighing/owner-vs-destination.md` em agent/ux-inventory) e "Não cobrar" (`screens/finance/not-charged-*.md` em agent/ux-waive). O Maestro monta uma página para revisão quando você pedir.

## 10. Conta de sócio — desenho técnico (ADR 0047)

| # | Pergunta | Recomendado |
|---|---|---|
| Q-25 (sócio) | Aporte de R$ 50.000,00 do Carlos: qual lançamento de hoje é ele? O relatório de teste mostra o lançamento encontrado e a conta dele fica ligada a ele, sem lançar o dinheiro de novo | você confirma no relatório |
| Q-26 (sócio) | Se faltar milho no estoque próprio da Cerealista para cobrar em R$ a dívida de S1: (a) registrar antes as entradas que faltam; (b) deixar o estoque negativo só neste caso, com motivo; (c) adiar a cobrança | (a), e (c) enquanto (a) não termina |
| Q-27 (sócio) | Parte do empréstimo de R$ 170.570,45 lançada na Fazenda: (a) entra só o que está na Cerealista e a parte da Fazenda fica numa lista para você; (b) entra o valor inteiro como lançamento do histórico | (a) |
| Q-28 (sócio) | Conta de S1 paga num mês já fechado quando a mudança rodar: (a) entra na conta dele com a data do dia e o mês fechado não muda; (b) fica fora | rodar antes de fechar os meses; se algum já estiver fechado, (a) |
| D-A4 | A conta do sócio trava por mês (como tudo que não é conta bancária): reabrir um mês reabre a conta naquele mês, mesmo com um mês posterior fechado | manter (decisão do Maestro, você pode trocar) |
| D-A16 | Na mudança do histórico, o que S1 já pagou por conta bancária aparece como dois lançamentos de histórico (crédito e débito), sem movimento no banco | manter (decisão do Maestro, você pode trocar) |

## 11. Conta de sócio — telas (agent/ux-socio)

Textos e escolhas de tela; responda "aceito" ou mude só os que quiser.

| # | Pergunta | Recomendado |
|---|---|---|
| Q-UX-1 | Nomes do sentido do "Acerto em dinheiro" | "Recebido do sócio" / "Pago ao sócio" |
| Q-UX-2 | Pode escolher a data do estorno? | sim, padrão hoje, nunca no futuro |
| Q-UX-3 | Uma conta cobrada do sócio e ainda não paga pode voltar a ser despesa da empresa? | não; exclua a conta e lance de novo |
| Q-UX-4 | Nome do bloco na conta | "Cobrar do sócio" ("Por conta de sócio" fica como nome da categoria) |
| Q-UX-5 | Onde vai a descrição da baixa contra a conta | só no lançamento do sócio; a baixa mostra "Baixa contra a conta corrente" |
| Q-UX-6 | Nome das pendências fora do saldo | "A lançar" |
| Q-UX-7 | O "Não cobrar" da dívida inteira de um sócio fica na tela de dívidas de grão (#127) | sim |
| Q-UX-8 | Nome do botão | "Cobrar em R$" (e não "Converter em R$") |
| Q-UX-9 | Se faltar milho no estoque próprio, o "Confirmar" fica desligado com aviso (sem jeitinho) | sim |
| Q-UX-10 | "A favor da empresa" ou "A favor da companhia" no saldo | "A favor da empresa" (como nos critérios) |

## 12. Vários CNPJs (#139, etapa 3-A2)

| # | Pergunta | Recomendado |
|---|---|---|
| P3-1 | Parceiro com CPF sem inscrição estadual conta como "cadastro fiscal incompleto"? (a nota pode sair como não contribuinte) | não; para CNPJ, a falta da inscrição continua contando |
| P3-2 | Deploy da 3-A2: sem o modo "sem interrupção" do EasyPanel (versão antiga e nova não podem ficar no ar juntas) | combinar no dia do deploy |
