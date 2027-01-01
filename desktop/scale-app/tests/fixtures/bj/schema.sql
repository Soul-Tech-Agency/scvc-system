-- Variable DB_NAME (sqlcmd -v DB_NAME=...) names the database.
-- Schema of the BJ database as surveyed on the scale computer (inbox/balanca/guia-banco-bj-2026-10-29.md):
-- bigint ids, float weights (kg) and percentages, datetime2 times without zone (local time), int Codigo.
-- Only the columns the adapter reads, plus Observacoes (personal data) that the reader must not be able to read.
IF DB_ID(N'$(DB_NAME)') IS NULL CREATE DATABASE [$(DB_NAME)];
GO
USE [$(DB_NAME)];
GO
CREATE TABLE dbo.Pessoas (
    Id   bigint        NOT NULL PRIMARY KEY,
    Nome nvarchar(150) NULL
);
CREATE TABLE dbo.Produtos (
    Id   bigint        NOT NULL PRIMARY KEY,
    Nome nvarchar(100) NULL
);
CREATE TABLE dbo.Tickets (
    Id                  bigint IDENTITY(1,1) NOT NULL PRIMARY KEY,
    Codigo              int           NULL,
    TicketType          int           NOT NULL,    -- 0 inbound, 1 outbound; 3 and 4 exist (skipped)
    PesoBruto           float         NOT NULL DEFAULT 0,   -- kg, whole in practice
    PesoTara            float         NOT NULL DEFAULT 0,
    PesoLiquido         float         NOT NULL DEFAULT 0,
    PesoFinalTotal      float         NULL,        -- net after the grain discounts; may be negative on reversals
    PlacaCavalo         nvarchar(10)  NULL,
    PlacaCarreta        nvarchar(10)  NULL,
    PlacaCarreta2       nvarchar(10)  NULL,
    ProdutorId          bigint        NULL,
    ClienteFornecedorId bigint        NULL,
    MotoristaId         bigint        NULL,        -- like TransportadoraId, a Pessoas row (ADR 0006, Decision 17)
    TransportadoraId    bigint        NULL,        -- filled only sometimes
    DataPesoBruto       datetime2     NULL,        -- local time of the PC, no zone
    DataPesoTara        datetime2     NULL,
    Observacoes         nvarchar(200) NULL
);
CREATE TABLE dbo.ProdutoTicket (                   -- no Id column: composite key
    ProdutosId bigint NOT NULL,
    TicketsId  bigint NOT NULL,
    PRIMARY KEY (ProdutosId, TicketsId)
);
CREATE TABLE dbo.DescontoGraoTickets (
    Id             bigint IDENTITY(1,1) NOT NULL PRIMARY KEY,
    Indice         float  NULL,
    Porcentagem    float  NULL,
    DescontoGraoId bigint NULL,                    -- 1 umidade, 2 impureza, 3 ardido, 4 quebrado, 5 avariado
    TicketId       bigint NULL                     -- many rows are NULL in the real database
);
CREATE TABLE dbo.TicketsLog (                      -- snapshot of the ticket + Id, Operacao, DataAlteracao (guide items 3, 6, 8)
    Id             bigint        NULL,             -- the ticket's Id; many rows per ticket, no key known (fact 11 pending); NULL must be survivable
    Operacao       nvarchar(50)  COLLATE Latin1_General_CI_AS NULL,
    DataAlteracao  datetime      NOT NULL,         -- local time of the PC, ~3 ms
    Codigo         nvarchar(30)  NULL,             -- the columns below are ASSUMED snapshot columns the reader must not read
    Observacoes    nvarchar(200) NULL,
    PesoBruto      float         NULL,
    SINCRONIZADO   int           NULL
);
GO
