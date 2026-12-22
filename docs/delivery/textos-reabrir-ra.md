# Textos "Reabra…" fora do fechamento do mês, para aprovar: RA-1 a RA-11

Sua regra 11 (a): quem pode reabrir lê "Reabra…"; quem não pode lê quem precisa fazer isso. Abaixo, só a versão nova (para quem **não** pode reabrir); quem pode continua lendo o texto atual. Telas na branch `agent/ux-reabra`.

- **RA-1** Ponto, mês fechado (quem só vê o ponto): "O mês de outubro de 2026 está fechado. Para ajustar, alguém com permissão precisa reabrir o mês."
- **RA-2** Fechamento de safra já feito (quem não é dono): "A safra Soja 2025/26 já foi fechada em 30/04/2026. Um dono precisa reabrir o fechamento para fechar de novo."
- **RA-3** O mesmo texto de RA-2, quando a prévia do fechamento recusa.
- **RA-4** O mesmo texto de RA-2, na tabela de erros do sistema.
- **RA-5** Posição da safra, última linha (comerciante):
  - dono: "Cargas recusadas depois do fechamento não entram aqui. Registre-as à mão (um ajuste de estoque e, depois, o relançamento do ticket) ou reabra a safra e feche de novo."
  - outros: "… ou um dono precisa reabrir a safra e fechar de novo."
- **RA-6** Estornar movimento de estoque com safra fechada (quem não é dono): "A safra {safra} está fechada. Um dono precisa reabrir o fechamento da safra antes de estornar este movimento."
- **RA-7** Contrato de sócio encerrado (sem permissão): "Este contrato está encerrado. Alguém com permissão precisa reabri-lo para mudar."
- **RA-8** Contrato de serviço encerrado, última frase (sem permissão): "Para cobrar de novo, alguém com permissão precisa reabrir o contrato."
- **RA-9** Contrato de serviço encerrado, ao lançar ticket ou medição (sem permissão): "Este contrato de serviço está encerrado e não aceita novos tickets nem medições. Alguém com permissão precisa reabrir o contrato para cobrar de novo."
- **RA-10** Medição aberta pelo endereço, contrato encerrado (sem permissão): "Este contrato de serviço está encerrado e não aceita novas medições. Alguém com permissão precisa reabrir o contrato para cobrar de novo."
- **RA-11** Medição estornada, contrato encerrado (sem permissão): "O contrato está encerrado: para cobrar de novo, alguém com permissão precisa reabrir o contrato."

Ficam como estão (só quem pode reabrir vê): ponto (incluir marcação), janelas de fechar o mês do ponto, e as confirmações de "Encerrar" contrato.
