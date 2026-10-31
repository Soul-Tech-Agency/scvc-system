# Balança Jundiaí: o que o usuário informou (2026-10-28)

- Computador: Windows 10 64 bits, internet por Starlink (cai às vezes).
- Indicador Balanças Jundiaí BJ-850 ligado por USB ao computador.
- Programa de pesagem: `gerenciadorpesagem.exe` (BJ), que grava num SQL Server local.
- Hoje: um fluxo n8n (`n8n-workflow.json`) lê esse SQL Server a cada 10 s e escreve numa planilha Google ("Controle de Estoque + Contratos + Fixações", abas ENTRADA e SAÍDA). O usuário quer substituir o n8n por um aplicativo desktop novo que envie ao sistema (POST /tickets).
- Hoje só uma balança (Jundiaí); depois outras marcas.

## O que o n8n faz (lido do fluxo)
- `SELECT * FROM Tickets ORDER BY Id DESC`; guarda o último `Id` processado numa tabela do n8n ("carga") e pega o próximo, um por vez.
- Só segue se `PesoTara > 0`, `PesoBruto > 0`, `PesoLiquido > 0` e `Codigo` preenchido.
- Produto: `ProdutoTicket WHERE TicketsId = Id`; segue só se `ProdutosId != '2'`.
- Pessoas: `Pessoas WHERE Id = ClienteFornecedorId` (comprador) e `Pessoas WHERE Id = ProdutorId` (produtor); usa `Nome`.
- `TicketType`: 0 = entrada (aba ENTRADA), 1 = saída (aba SAÍDA).
- Descontos: `DescontoGraoTickets WHERE TicketId = Id AND DescontoGraoId = 1` (umidade) e `= 2` (impureza); usa a maior `Porcentagem`; kg = Porcentagem/100 × PesoLiquido.
- Entrada: primeira pesagem = PesoBruto, segunda = PesoTara; saída: primeira = PesoTara, segunda = PesoBruto. Placa = `PlacaCavalo`. Ticket = `Codigo`.
- Limites do fluxo: não reenvia ticket editado depois de processado; um ticket por ciclo; sem fila offline.
