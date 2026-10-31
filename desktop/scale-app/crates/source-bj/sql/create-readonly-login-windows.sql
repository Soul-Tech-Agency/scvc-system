-- Creates a Windows-authentication read-only login (no password stored anywhere): the account that runs the app.
--   sqlcmd -S <server\instance> -E -b -i create-readonly-login-windows.sql -v DB_NAME="<database>" READER_LOGIN="MACHINE\operator"
-- A value with a quote or a bracket breaks the script on purpose (nothing is created).
:on error exit
SET NOCOUNT ON;
USE [master];
IF NOT EXISTS (SELECT 1 FROM sys.server_principals WHERE name = N'$(READER_LOGIN)')
    CREATE LOGIN [$(READER_LOGIN)] FROM WINDOWS WITH DEFAULT_DATABASE = [$(DB_NAME)];
GO
:r readonly-grants.sql
