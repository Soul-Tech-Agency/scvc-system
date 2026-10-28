-- Creates the read-only login the scale app uses on the BJ (gerenciadorpesagem.exe) database.
-- Run once by whoever holds the SQL Server admin password, connected as an admin:
--   sqlcmd -S <server\instance> -U <admin> -P <admin password> -i create-readonly-login.sql ^
--          -v DB_NAME="<database>" READER_LOGIN="scvc_leitura" READER_PASSWORD="<new strong password>"
-- Grants SELECT on the five tables the adapter reads and nothing else (no db_owner, no write, no DDL).
-- Windows authentication instead of a password: replace the CREATE LOGIN line as shown in the comment below.
SET NOCOUNT ON;
:on error exit

USE [master];
IF NOT EXISTS (SELECT 1 FROM sys.server_principals WHERE name = N'$(READER_LOGIN)')
    CREATE LOGIN [$(READER_LOGIN)] WITH PASSWORD = N'$(READER_PASSWORD)', CHECK_POLICY = OFF, DEFAULT_DATABASE = [$(DB_NAME)];
-- Windows authentication: CREATE LOGIN [MACHINE\operator] FROM WINDOWS WITH DEFAULT_DATABASE = [$(DB_NAME)];
GO

USE [$(DB_NAME)];
IF NOT EXISTS (SELECT 1 FROM sys.database_principals WHERE name = N'$(READER_LOGIN)')
    CREATE USER [$(READER_LOGIN)] FOR LOGIN [$(READER_LOGIN)];
GO

GRANT SELECT ON OBJECT::dbo.Tickets             TO [$(READER_LOGIN)];
GRANT SELECT ON OBJECT::dbo.ProdutoTicket       TO [$(READER_LOGIN)];
GRANT SELECT ON OBJECT::dbo.Pessoas             TO [$(READER_LOGIN)];
GRANT SELECT ON OBJECT::dbo.DescontoGraoTickets TO [$(READER_LOGIN)];
GRANT SELECT ON OBJECT::dbo.Produtos            TO [$(READER_LOGIN)];
GO

SELECT dp.name AS principal, p.permission_name, p.state_desc, OBJECT_NAME(p.major_id) AS object_name
FROM sys.database_permissions p
JOIN sys.database_principals dp ON dp.principal_id = p.grantee_principal_id
WHERE dp.name = N'$(READER_LOGIN)'
ORDER BY object_name;
GO
