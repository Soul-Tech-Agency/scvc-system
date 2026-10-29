-- Variable DB_NAME (sqlcmd -v DB_NAME=...) names the database.
-- ASSUMED schema of the BJ database, built from the n8n flow (docs/product/scale-app-intake.md).
-- Names marked ASSUMED are not confirmed by the scale computer (ADR 0006, "Facts needed"); replace this
-- file with the real schema export (SSMS "Generate scripts", schema only) when D0 delivers it.
IF DB_ID(N'$(DB_NAME)') IS NULL CREATE DATABASE [$(DB_NAME)];
GO
USE [$(DB_NAME)];
GO
CREATE TABLE dbo.Pessoas (
    Id   int           NOT NULL PRIMARY KEY,
    Nome nvarchar(150) NULL
);
CREATE TABLE dbo.Produtos (                       -- ASSUMED table and columns (product name)
    Id   int           NOT NULL PRIMARY KEY,
    Nome nvarchar(100) NULL
);
CREATE TABLE dbo.Tickets (
    Id                 int IDENTITY(1,1) NOT NULL PRIMARY KEY,
    Codigo             nvarchar(30)  NULL,
    TicketType         int           NOT NULL,    -- 0 inbound, 1 outbound
    PesoBruto          int           NOT NULL DEFAULT 0,   -- ASSUMED whole kg (SA-1)
    PesoTara           int           NOT NULL DEFAULT 0,
    PesoLiquido        int           NOT NULL DEFAULT 0,
    PlacaCavalo        nvarchar(10)  NULL,
    ProdutorId         int           NULL,
    ClienteFornecedorId int          NULL,
    DataPesoBruto      datetime      NULL,        -- ASSUMED name and type (SA-2): time of the gross weighing
    DataPesoTara       datetime      NULL,        -- ASSUMED name and type (SA-2): time of the tare weighing
    Observacao         nvarchar(200) NULL         -- ASSUMED extra column the adapter must not be able to read
);
CREATE TABLE dbo.ProdutoTicket (
    Id         int IDENTITY(1,1) NOT NULL PRIMARY KEY,
    TicketsId  int NOT NULL,
    ProdutosId int NOT NULL
);
CREATE TABLE dbo.DescontoGraoTickets (
    Id             int IDENTITY(1,1) NOT NULL PRIMARY KEY,
    TicketId       int NOT NULL,
    DescontoGraoId int NOT NULL,                  -- 1 umidade, 2 impureza
    Porcentagem    decimal(9,3) NOT NULL
);
GO
