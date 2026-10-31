-- Creates a SQL-authentication read-only login for the scale app. Prefer create-readonly-login-windows.sql.
-- Run once by whoever holds the SQL Server admin password, from this folder:
--   set SQLCMDPASSWORD=<admin password>
--   set READER_PASSWORD=<new strong password>
--   sqlcmd -S <server\instance> -U <admin> -b -i create-readonly-login.sql -v DB_NAME="<database>" READER_LOGIN="scvc_leitura"
-- The two passwords come from environment variables, never from the command line. A value with a quote or a
-- bracket breaks the script on purpose (nothing is created): use plain letters, digits and symbols other than ' [ ].
:on error exit
SET NOCOUNT ON;
USE [master];
IF NOT EXISTS (SELECT 1 FROM sys.server_principals WHERE name = N'$(READER_LOGIN)')
    CREATE LOGIN [$(READER_LOGIN)] WITH PASSWORD = N'$(READER_PASSWORD)', CHECK_POLICY = ON, CHECK_EXPIRATION = OFF, DEFAULT_DATABASE = [$(DB_NAME)];
GO
:r readonly-grants.sql
