-- Anonymized rows covering the adapter cases. Weights in steps of 20 kg as the BJ-850 weighs.
USE [$(DB_NAME)];
GO
INSERT dbo.Pessoas (Id, Nome) VALUES (10, N'Produtor Teste A'), (11, N'Comprador Teste B'), (12, N'');
INSERT dbo.Produtos (Id, Nome) VALUES (1, N'Soja'), (2, N'Produto Ignorado'), (3, N'Milho');
SET IDENTITY_INSERT dbo.Tickets ON;
INSERT dbo.Tickets (Id, Codigo, TicketType, PesoBruto, PesoTara, PesoLiquido, PlacaCavalo, ProdutorId, ClienteFornecedorId, DataPesoBruto, DataPesoTara) VALUES
 (1,  N'T001', 0, 48000, 16000, 32000, N'ABC1D23', 10, 11, '2026-10-13 14:20:00', '2026-10-13 14:35:00'), -- finished inbound, discounts
 (2,  N'T002', 1, 50000, 15000, 35000, N'DEF4G56', 10, 11, '2026-10-14 08:10:00', '2026-10-14 08:30:00'), -- finished outbound (tare first)
 (3,  N'T003', 0, 45000,     0,     0, N'GHI7J89', 10, 11, '2026-10-15 09:00:00', NULL),                  -- open: first weighing only
 (4,  N'T004', 0, 40000, 15000, 25000, N'JKL0M12', 10, 11, '2026-10-15 10:00:00', '2026-10-15 10:20:00'), -- product 2: skipped
 (5,  NULL,    0, 40000, 15000, 25000, N'MNO3P45', 10, 11, '2026-10-15 11:00:00', '2026-10-15 11:20:00'), -- no Codigo: waits
 (6,  N'T006', 0, 40000, 15000, 25000, NULL,       NULL, NULL, '2026-10-15 12:00:00', '2026-10-15 12:20:00'), -- no product row, no people, no plate
 (7,  N'T007', 0, 40000, 15000, 24000, N'PQR6S78', 10, 12, '2026-10-15 13:00:00', '2026-10-15 13:20:00'), -- net mismatch; person with empty name
 (8,  N'T008', 7, 40000, 15000, 25000, N'TUV9W01', 10, 11, '2026-10-15 14:00:00', '2026-10-15 14:20:00'), -- unknown type
 (9,  N'T009', 0, 47000, 16000, 31000, N'XYZ2A34', 10, 99, '2026-10-16 07:00:00', '2026-10-16 07:15:00'), -- customer id with no Pessoas row; decimal discount
 (10, N'T010', 0, 30000, 15000, 15000, N'BCD5E67', 10, 11, '2026-10-16 08:00:00', '2026-10-16 08:20:00'), -- other discount id (3)
 (11, N'T011', 0, 44000, 14000, 30000, N'EFG8H90', 10, 11, '2026-10-16 08:00:00', '2026-10-16 08:20:00'), -- same second weighing as 10 (tie), products 2 and 3
 (12, N'T012', 0, 44000, 14000, 30000, N'IJK1L23', 10, 11, '2026-10-17 09:00:00', '2026-10-17 09:20:00'), -- products 1 and 3 (several)
 (13, N'  ',  0, 44000, 14000, 30000, N'MNO4P56', 10, 11, '2026-10-17 10:00:00', '2026-10-17 10:20:00'); -- blank Codigo: waits
SET IDENTITY_INSERT dbo.Tickets OFF;
INSERT dbo.ProdutoTicket (TicketsId, ProdutosId) VALUES (1,1),(2,1),(3,1),(4,2),(5,1),(7,3),(8,1),(9,1),(10,3),(11,2),(11,3),(11,3),(12,1),(12,3),(13,1);
INSERT dbo.DescontoGraoTickets (TicketId, DescontoGraoId, Porcentagem) VALUES
 (1, 1, 14.000), (1, 1, 18.000), (1, 2, 1.000), (1, 2, 0.500),   -- highest per id wins: 18 and 1
 (9, 1, 13.333), (9, 2, 0.777),                                   -- 31000 x 13.333% = 4133.23 kg; 0.777% = 240.87 kg exactly
 (10, 1, 15.000), (10, 3, 2.000);                                 -- id 3 is not sent
GO
