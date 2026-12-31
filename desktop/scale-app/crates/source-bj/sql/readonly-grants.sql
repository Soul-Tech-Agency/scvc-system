-- Included by create-readonly-login.sql and create-readonly-login-windows.sql (sqlcmd :r).
-- Column-level SELECT on exactly the columns the scale app reads; no other column, table or right.
USE [$(DB_NAME)];
IF NOT EXISTS (SELECT 1 FROM sys.database_principals WHERE name = N'$(READER_LOGIN)')
    CREATE USER [$(READER_LOGIN)] FOR LOGIN [$(READER_LOGIN)];
GO
GRANT SELECT ON OBJECT::dbo.Tickets (Id, Codigo, TicketType, PesoBruto, PesoTara, PesoLiquido, PesoFinalTotal, PlacaCavalo, PlacaCarreta, PlacaCarreta2, ProdutorId, ClienteFornecedorId, DataPesoBruto, DataPesoTara) TO [$(READER_LOGIN)];
GRANT SELECT ON OBJECT::dbo.Tickets (MotoristaId, TransportadoraId) TO [$(READER_LOGIN)];
GRANT SELECT ON OBJECT::dbo.ProdutoTicket (TicketsId, ProdutosId) TO [$(READER_LOGIN)];
GRANT SELECT ON OBJECT::dbo.Pessoas (Id, Nome) TO [$(READER_LOGIN)];
GRANT SELECT ON OBJECT::dbo.DescontoGraoTickets (TicketId, DescontoGraoId, Porcentagem) TO [$(READER_LOGIN)];
GRANT SELECT ON OBJECT::dbo.TicketsLog (Id, Operacao, DataAlteracao) TO [$(READER_LOGIN)];
GRANT SELECT ON OBJECT::dbo.Produtos (Id, Nome) TO [$(READER_LOGIN)];
GO
SELECT dp.name AS principal, p.permission_name, OBJECT_NAME(p.major_id) AS object_name, COL_NAME(p.major_id, p.minor_id) AS column_name
FROM sys.database_permissions p
JOIN sys.database_principals dp ON dp.principal_id = p.grantee_principal_id
WHERE dp.name = N'$(READER_LOGIN)' AND p.class = 1
ORDER BY object_name, column_name;
GO
