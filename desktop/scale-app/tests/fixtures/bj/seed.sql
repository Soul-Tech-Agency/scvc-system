-- Anonymized rows covering the adapter cases. Weights in steps of 20 kg as the BJ-850 weighs.
-- PesoFinalTotal = PesoLiquido x (1 - sum of the discount percentages / 100), in kg.
USE [$(DB_NAME)];
GO
INSERT dbo.Pessoas (Id, Nome) VALUES (10, N'Produtor Teste A'), (11, N'Comprador Teste B'), (12, N''), (13, N'José'), (14, N'Transportadora Exemplo');
INSERT dbo.Produtos (Id, Nome) VALUES (1, N'Soja'), (2, N'Produto Ignorado'), (3, N'Milho');
SET IDENTITY_INSERT dbo.Tickets ON;
INSERT dbo.Tickets (Id, Codigo, TicketType, PesoBruto, PesoTara, PesoLiquido, PesoFinalTotal, PlacaCavalo, PlacaCarreta, PlacaCarreta2, ProdutorId, ClienteFornecedorId, DataPesoBruto, DataPesoTara) VALUES
 (1,  1001, 0, 48000, 16000, 32000, 25920.000000001, N'ABC1D23', N'CAR1A11', N'CAR2B22', 10, 11, '2026-10-13 14:20:00', '2026-10-13 14:35:00'), -- finished inbound, discounts, 2 trailers, float noise in the final total
 (2,  1002, 1, 50000, 15000, 35000, 35000,          N'DEF4G56', NULL,      N'  ',      10, 11, '2026-10-14 08:30:00', '2026-10-14 08:10:00'), -- finished outbound (tare first), blank 2nd trailer
 (3,  1003, 0, 45000,     0,     0, NULL,           N'GHI7J89', NULL,      NULL,       10, 11, '2026-10-15 09:00:00', NULL),                  -- open: first weighing only
 (4,  1004, 0, 40000, 15000, 25000, 25000,          N'JKL0M12', NULL,      NULL,       10, 11, '2026-10-15 10:00:00', '2026-10-15 10:20:00'), -- product 2: skipped
 (5,  NULL, 0, 40000, 15000, 25000, 25000,          N'MNO3P45', NULL,      NULL,       10, 11, '2026-10-15 11:00:00', '2026-10-15 11:20:00'), -- no Codigo: waits
 (6,  1006, 0, 40000, 15000, 25000, 25000,          NULL,       NULL,      NULL,       NULL, NULL, '2026-10-15 12:00:00', '2026-10-15 12:20:00'), -- no product row, no people, no plate
 (7,  1007, 0, 40000, 15000, 24000, 24000,          N'PQR6S78', NULL,      NULL,       10, 12, '2026-10-15 13:00:00', '2026-10-15 13:20:00'), -- net mismatch; person with empty name
 (8,  1008, 7, 40000, 15000, 25000, 25000,          N'TUV9W01', NULL,      NULL,       10, 11, '2026-10-15 14:00:00', '2026-10-15 14:20:00'), -- unknown type
 (9,  1009, 0, 47000, 16000, 31000, 26625.9,        N'XYZ2A34', NULL,      NULL,       10, 99, '2026-10-16 07:00:00', '2026-10-16 07:15:00'), -- customer id with no Pessoas row; decimal discount
 (10, 1010, 0, 30000, 15000, 15000, 12750,          N'BCD5E67', NULL,      NULL,       10, 11, '2026-10-16 08:00:00', '2026-10-16 08:20:00'), -- discount id 9 is not sent
 (11, 1011, 0, 44000, 14000, 30000, 30000,          N'EFG8H90', NULL,      NULL,       10, 11, '2026-10-16 08:00:00', '2026-10-16 08:20:00'), -- same second weighing as 10 (tie), products 2 and 3
 (12, 1012, 0, 44000, 14000, 30000, 30000,          N'IJK1L23', NULL,      NULL,       10, 11, '2026-10-17 09:00:00', '2026-10-17 09:20:00'), -- products 1 and 3 (several)
 (13, NULL, 0, 44000, 14000, 30000, 30000,          N'MNO4P56', NULL,      NULL,       10, 11, '2026-10-17 10:00:00', '2026-10-17 10:20:00'), -- no Codigo: waits
 (14, 1014, 3, 44000, 14000, 30000, 30000,          N'QRS7T89', NULL,      NULL,       10, 11, '2026-10-18 08:00:00', '2026-10-18 08:20:00'), -- type 3: skipped
 (15, 1015, 4, 44000, 14000, 30000, 30000,          N'UVW0X12', NULL,      NULL,       10, 11, '2026-10-18 09:00:00', '2026-10-18 09:20:00'), -- type 4: skipped
 (16, 1016, 0, 36000, 16000, 20000, 19990,          N'YZA3B45', NULL,      NULL,       10, 11, '2026-10-18 10:00:00', '2026-10-18 10:20:00'), -- inbound, final total 10 kg off: held
 (17, 1017, 0, 36000, 16000, 20000, -20000,         N'CDE6F78', NULL,      NULL,       10, 11, '2026-10-18 11:00:00', '2026-10-18 11:20:00'), -- inbound reversal, negative final total: held
 (18, 1018, 1, 50000, 15000, 35000, 34000,          N'GHI9J01', NULL,      NULL,       10, 11, '2026-10-18 12:30:00', '2026-10-18 12:10:00'), -- outbound, final total differs from the net: not compared (AC-18a), finished
 (19, 1019, 0, 60000, 20000, 40000, 34500.5,        N'KLM2N34', NULL,      NULL,       10, 11, '2026-10-18 13:00:00', '2026-10-18 13:20:00'), -- five discounts, final total 0.5 kg off: accepted
 (20, 1020, 3, 44000.5, 14000, 30000.5, NULL,       N'NOP5Q67', NULL,      NULL,       10, 11, '2026-10-19 08:00:00', '2026-10-19 08:20:00'), -- type 3 with fractional weights: skipped, not unreadable
 (21, NULL, 4, 44000.5, 14000, 0,        NULL,       N'RST8U90', NULL,      NULL,       10, 11, '2026-10-19 09:00:00', '2026-10-19 09:20:00'); -- type 4 without Codigo: skipped (in the window too: ISNULL predicate, D2b)
SET IDENTITY_INSERT dbo.Tickets OFF;
UPDATE dbo.Tickets SET MotoristaId = 13, TransportadoraId = 14 WHERE Id = 1;
UPDATE dbo.Tickets SET MotoristaId = 13 WHERE Id = 2; -- no carrier, as in most tickets
INSERT dbo.ProdutoTicket (TicketsId, ProdutosId) VALUES (1,1),(2,1),(3,1),(4,2),(5,1),(7,3),(8,1),(9,1),(10,3),(11,2),(11,3),(12,1),(12,3),(13,1),(14,1),(15,1),(16,1),(17,1),(18,1),(19,1),(20,1),(21,1);
INSERT dbo.DescontoGraoTickets (TicketId, DescontoGraoId, Porcentagem, Indice) VALUES
 (1, 1, 14.000, 14.2), (1, 1, 18.000, 18.1), (1, 2, 1.000, 1.0), (1, 2, 0.500, 0.5),   -- highest per id wins: 18 and 1 (19% in all)
 (9, 1, 13.333, 13.4), (9, 2, 0.777, 0.8),                                              -- 31000 x 13.333% = 4133.23 kg; 0.777% = 240.87 kg exactly
 (10, 1, 15.000, 15.0), (10, 9, 2.000, 2.0),                                            -- id 9 is not sent
 (19, 1, 10.0, 10.0), (19, 2, 2.0, 2.0), (19, 3, 1.0, 1.0), (19, 4, 0.5, 0.5), (19, 5, 0.25, 0.25), -- 4000 + 800 + 400 + 200 + 100 kg
 (NULL, 1, 5.0, 5.0);                                                                   -- orphan row, as in the real database
GO

-- TicketsLog: Operacao loaded from the exact UTF-16LE bytes of the guide (item 8), not from typed text.
-- ATUALIZAÇÃO = 0x41005400550041004C0049005A004100C700C3004F00, EXCLUSÃO = 0x4500580043004C0055005300C3004F00
INSERT dbo.TicketsLog (Id, Operacao, DataAlteracao, Codigo, Observacoes, PesoBruto, SINCRONIZADO) VALUES
 (1,  CONVERT(nvarchar(50), 0x41005400550041004C0049005A004100C700C3004F00),     '2026-10-14 08:35:00.003', N'1001', N'dado pessoal', 48000, 1), -- update, ticket present
 (77, CONVERT(nvarchar(50), 0x4500580043004C0055005300C3004F00),                 '2026-10-15 09:00:00',     N'1077', N'dado pessoal', 40000, 1), -- delete, ticket 77 absent
 (2,  CONVERT(nvarchar(50), 0x4500580043004C0055005300C3004F00),                 '2026-10-15 10:00:00',     N'1002', N'dado pessoal', 50000, 1), -- delete row, ticket 2 still present
 (9,  CONVERT(nvarchar(50), 0x41004C005400450052004100C700C3004F00),             '2026-10-16 07:20:00',     N'1009', NULL, 47000, 0),            -- unknown Operacao (ALTERAÇÃO)
 (10, CONVERT(nvarchar(50), 0x41005400550041004C0049005A004100C700C3004F002000), '2026-10-16 08:25:00',     N'1010', NULL, 30000, 0),            -- trailing space: not an update
 (11, CONVERT(nvarchar(50), 0x41005400550041004C0049005A004100C700C3004F00),     '2026-10-17 12:00:00.007', N'1011', NULL, 44000, 0),            -- three ids at one time: page boundary inside it
 (12, CONVERT(nvarchar(50), 0x41005400550041004C0049005A004100C700C3004F00),     '2026-10-17 12:00:00.007', N'1012', NULL, 44000, 0),
 (12, CONVERT(nvarchar(50), 0x4500580043004C0055005300C3004F00),                 '2026-10-17 12:00:00.007', N'1012', NULL, 44000, 0),            -- same id and time, two operations (three rows)
 (12, CONVERT(nvarchar(50), 0x41005400550041004C0049005A004100C700C3004F00),     '2026-10-17 12:00:00.007', N'1012', NULL, 44000, 0),            -- a third row with the same key: a series as long as a page of 2
 (13, CONVERT(nvarchar(50), 0x41005400550041004C0049005A004100C700C3004F00),     '2026-10-17 12:00:00.007', N'1013', NULL, 44000, 0),
 (14, NULL,                                                                       '2026-10-17 13:00:00',     N'1014', NULL, 44000, 0);            -- NULL Operacao
GO
