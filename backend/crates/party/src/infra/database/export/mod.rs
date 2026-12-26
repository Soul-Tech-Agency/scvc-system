mod labels;

use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::value_objects::{CompanyKind, PartnerType};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::company_logo_repository;
use super::corrupt;
use super::payment_account_repository::AccountRow;
use crate::enterprise::value_objects::member::role::Role;

const COMPANY: &str = "companhia/companhia.csv";
const MEMBERS: &str = "companhia/membros.csv";
const PARTNERS: &str = "companhia/parceiros.csv";
const PARTNER_DOCUMENTS: &str = "companhia/documentos_fiscais.csv";
const PAYMENT_ACCOUNTS: &str = "companhia/contas_de_pagamento_dos_parceiros.csv";
const COMPANY_LINKS: &str = "companhia/vinculos_entre_companhias.csv";

pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let mut files = vec![
        company(&mut tx, company_id).await?,
        members(&mut tx, company_id).await?,
        partners(&mut tx, company_id).await?,
        partner_documents(&mut tx, company_id).await?,
        payment_accounts(&mut tx, company_id).await?,
        company_links(&mut tx, company_id).await?,
    ];
    files.extend(logo(&mut tx, company_id).await?);
    tx.commit().await?;
    Ok(files)
}

async fn logo(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Option<ExportEntry>, RepositoryError> {
    company_logo_repository::find_any(conn, company_id)
        .await?
        .map(|logo| {
            ExportEntry::stored_checked(
                format!("companhia/{}", logo.file_name()),
                logo.key(),
                logo.size_bytes as u64,
                hex::encode(&logo.sha256),
            )
            .map_err(corrupt)
        })
        .transpose()
}

#[derive(sqlx::FromRow)]
struct CompanyRow {
    id: Uuid,
    name: String,
    document: String,
    kind: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn company(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<CompanyRow> = sqlx::query_as(
        "SELECT id, name, document, kind, created_at, deleted_at
         FROM party.companies
         WHERE id = $1
         ORDER BY id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Documento",
        "Tipo",
        "Criada em",
        "Removida em",
    ]);
    for row in rows {
        let kind: CompanyKind = row.kind.parse().map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.name),
            CsvField::text(labels::document(&row.document)),
            CsvField::text(labels::kind(kind)),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(COMPANY).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct MemberRow {
    id: Uuid,
    user_id: Uuid,
    name: String,
    email: Option<String>,
    phone: String,
    role: String,
    permissions: Vec<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn members(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<MemberRow> = sqlx::query_as(
        "SELECT m.id, m.user_id, u.name, u.email, u.phone, m.role,
                ARRAY(SELECT p.permission FROM party.member_permissions p
                      WHERE p.member_id = m.id ORDER BY p.permission) AS permissions,
                m.created_at, m.deleted_at
         FROM party.members m
         JOIN party.users u ON u.id = m.user_id
         WHERE m.company_id = $1
         ORDER BY m.created_at, m.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do usuário",
        "Nome",
        "E-mail",
        "Celular",
        "Perfil",
        "Permissões",
        "Criado em",
        "Removido em",
    ]);
    for row in rows {
        let role: Role = row.role.parse().map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.user_id),
            CsvField::text(row.name),
            row.email.map(CsvField::text).unwrap_or_default(),
            CsvField::text(labels::phone(&row.phone)),
            CsvField::text(labels::role(role)),
            CsvField::text(labels::permissions(role, &row.permissions)),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(MEMBERS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct PartnerRow {
    id: Uuid,
    name: String,
    document: Option<String>,
    phone: String,
    other_phones: Vec<String>,
    types: Vec<String>,
    state_registration: Option<String>,
    zip: Option<String>,
    street: Option<String>,
    number: Option<String>,
    complement: Option<String>,
    district: Option<String>,
    state: Option<String>,
    city: Option<String>,
    city_code: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn partners(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<PartnerRow> = sqlx::query_as(
        "SELECT p.id, p.name, p.document, p.phone,
                ARRAY(SELECT ph.phone FROM party.partner_phones ph
                      WHERE ph.company_id = p.company_id AND ph.partner_id = p.id
                        AND NOT ph.is_main AND ph.phone <> p.phone
                      ORDER BY ph.position) AS other_phones,
                p.types, p.state_registration,
                a.zip, a.street, a.number, a.complement, a.district, a.state, a.city, a.city_code,
                p.created_at, p.deleted_at
         FROM party.partners p
         LEFT JOIN party.partner_addresses a ON a.partner_id = p.id
         WHERE p.company_id = $1
         ORDER BY p.created_at, p.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Documento",
        "Telefone",
        "Outros telefones",
        "Tipos",
        "Inscrição estadual",
        "CEP",
        "Rua",
        "Número",
        "Complemento",
        "Bairro",
        "UF",
        "Município",
        "Código IBGE do município",
        "Criado em",
        "Removido em",
    ]);
    for row in rows {
        let types = row
            .types
            .iter()
            .map(|value| value.parse::<PartnerType>().map(labels::partner_type))
            .collect::<Result<Vec<_>, _>>()
            .map_err(corrupt)?
            .join(", ");
        let text = |value: Option<String>| value.map(CsvField::text).unwrap_or_default();
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.name),
            text(row.document.as_deref().map(labels::document)),
            CsvField::text(labels::phone(&row.phone)),
            CsvField::text(
                row.other_phones
                    .iter()
                    .map(|phone| labels::phone(phone))
                    .collect::<Vec<_>>()
                    .join("; "),
            ),
            CsvField::text(types),
            text(row.state_registration),
            text(row.zip.as_deref().map(labels::zip)),
            text(row.street),
            text(row.number),
            text(row.complement),
            text(row.district),
            text(row.state),
            text(row.city),
            text(row.city_code),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(PARTNERS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct PartnerDocumentRow {
    id: Uuid,
    partner_id: Uuid,
    unit_name: Option<String>,
    document: String,
    state_registration: Option<String>,
    zip: Option<String>,
    street: Option<String>,
    number: Option<String>,
    complement: Option<String>,
    district: Option<String>,
    state: Option<String>,
    city: Option<String>,
    city_code: Option<String>,
    created_at: DateTime<Utc>,
    removed_at: Option<DateTime<Utc>>,
}

async fn partner_documents(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<PartnerDocumentRow> = sqlx::query_as(
        "SELECT d.id, d.partner_id, d.unit_name, d.document, d.state_registration,
                a.zip, a.street, a.number, a.complement, a.district, a.state, a.city, a.city_code,
                d.created_at, d.removed_at
         FROM party.partner_documents d
         LEFT JOIN party.partner_document_addresses a
           ON a.document_id = d.id AND a.company_id = d.company_id
         WHERE d.company_id = $1
         ORDER BY d.created_at, d.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do parceiro",
        "Nome da unidade",
        "Documento",
        "Inscrição estadual",
        "CEP",
        "Rua",
        "Número",
        "Complemento",
        "Bairro",
        "UF",
        "Município",
        "Código IBGE do município",
        "Criado em",
        "Removido em",
    ]);
    for row in rows {
        let text = |value: Option<String>| value.map(CsvField::text).unwrap_or_default();
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.partner_id),
            text(row.unit_name),
            CsvField::text(labels::document(&row.document)),
            text(row.state_registration),
            text(row.zip.as_deref().map(labels::zip)),
            text(row.street),
            text(row.number),
            text(row.complement),
            text(row.district),
            text(row.state),
            text(row.city),
            text(row.city_code),
            CsvField::date_time(row.created_at),
            row.removed_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(PARTNER_DOCUMENTS).map_err(corrupt)
}

async fn payment_accounts(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<AccountRow> = sqlx::query_as(
        "SELECT id, company_id, partner_id, method, pix_key_type, pix_key, bank_code, branch,
                number, account_kind, holder_name, holder_document, notes, is_primary,
                created_at, deleted_at
         FROM party.partner_payment_accounts
         WHERE company_id = $1
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do parceiro",
        "Forma de pagamento",
        "Tipo da chave PIX",
        "Chave PIX",
        "Código do banco",
        "Agência",
        "Número da conta",
        "Tipo de conta",
        "Nome do titular",
        "CPF ou CNPJ do titular",
        "Observações",
        "Principal",
        "Criada em",
        "Removida em",
    ]);
    for row in rows {
        let account = row.into_account()?;
        let pix = account.details().pix_key();
        let bank = account.details().bank_account();
        let text = |value: Option<String>| value.map(CsvField::text).unwrap_or_default();
        csv.row([
            CsvField::uuid(account.id()),
            CsvField::uuid(account.partner_id()),
            CsvField::text(labels::payment_method(account.method())),
            text(pix.map(|key| labels::pix_key_type(key.key_type()).to_string())),
            text(pix.map(|key| labels::pix_key(key.key_type(), key.as_str()))),
            text(bank.map(|bank| bank.bank_code().to_string())),
            text(bank.map(|bank| bank.branch().to_string())),
            text(bank.map(|bank| bank.number().to_string())),
            text(bank.map(|bank| labels::account_kind(bank.kind()).to_string())),
            text(account.holder().map(|holder| holder.name().to_string())),
            text(
                account
                    .holder()
                    .map(|holder| labels::document(holder.document().as_str())),
            ),
            text(account.notes().map(str::to_string)),
            CsvField::boolean(account.is_primary()),
            CsvField::date_time(account.created_at()),
            account
                .deleted_at()
                .map(CsvField::date_time)
                .unwrap_or_default(),
        ]);
    }
    csv.finish(PAYMENT_ACCOUNTS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct CompanyLinkRow {
    id: Uuid,
    farm_company_id: Uuid,
    grain_merchant_company_id: Uuid,
    other_name: String,
    partner_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

async fn company_links(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<CompanyLinkRow> = sqlx::query_as(
        "SELECT l.id, l.farm_company_id, l.grain_merchant_company_id, o.name AS other_name,
                CASE WHEN l.grain_merchant_company_id = $1 THEN l.partner_id END AS partner_id,
                l.created_at
         FROM party.company_links l
         JOIN party.companies o ON o.id = CASE WHEN l.farm_company_id = $1
                                               THEN l.grain_merchant_company_id
                                               ELSE l.farm_company_id END
         WHERE (l.farm_company_id = $1 OR l.grain_merchant_company_id = $1)
           AND o.deleted_at IS NULL
         ORDER BY l.created_at, l.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da fazenda",
        "Id da cerealista",
        "Nome da outra companhia",
        "Id do parceiro",
        "Criado em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.farm_company_id),
            CsvField::uuid(row.grain_merchant_company_id),
            CsvField::text(row.other_name),
            row.partner_id.map(CsvField::uuid).unwrap_or_default(),
            CsvField::date_time(row.created_at),
        ]);
    }
    csv.finish(COMPANY_LINKS).map_err(corrupt)
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};
    use shared_kernel::export::ExportEntry;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::export_company;
    use crate::infra::database::testing::migrate;

    const BOM: &str = "\u{feff}";
    const PAYMENT_ACCOUNTS_HEADER: &str = "Id;Id do parceiro;Forma de pagamento;Tipo da chave PIX;\
        Chave PIX;Código do banco;Agência;Número da conta;Tipo de conta;Nome do titular;\
        CPF ou CNPJ do titular;Observações;Principal;Criada em;Removida em";

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn csv(lines: &[String]) -> String {
        format!("{BOM}{}\r\n", lines.join("\r\n"))
    }

    fn file(entries: &[ExportEntry], path: &str) -> String {
        let entry = entries.iter().find(|entry| entry.path() == path).unwrap();
        String::from_utf8(entry.bytes().to_vec()).unwrap()
    }

    struct Seed<'a> {
        pool: &'a PgPool,
    }

    impl Seed<'_> {
        async fn user(&self, name: &str, email: &str, phone: &str, document: &str) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO party.users
                   (id, name, email, phone, document, confirmed_at, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $6)",
            )
            .bind(id)
            .bind(name)
            .bind(email)
            .bind(phone)
            .bind(document)
            .bind(at("2026-02-01T12:00:00Z"))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn company(
            &self,
            name: &str,
            document: &str,
            kind: &str,
            deleted_at: Option<&str>,
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO party.companies (id, name, document, kind, version, created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, 1, $5, $6)",
            )
            .bind(id)
            .bind(name)
            .bind(document)
            .bind(kind)
            .bind(at("2026-03-01T12:00:00Z"))
            .bind(deleted_at.map(at))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn member(
            &self,
            company_id: Uuid,
            user_id: Uuid,
            role: &str,
            permissions: &[&str],
            dates: (&str, Option<&str>),
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO party.members (id, company_id, user_id, role, created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(id)
            .bind(company_id)
            .bind(user_id)
            .bind(role)
            .bind(at(dates.0))
            .bind(dates.1.map(at))
            .execute(self.pool)
            .await
            .unwrap();
            for permission in permissions {
                sqlx::query(
                    "INSERT INTO party.member_permissions (member_id, permission) VALUES ($1, $2)",
                )
                .bind(id)
                .bind(permission)
                .execute(self.pool)
                .await
                .unwrap();
            }
            id
        }

        async fn partner(
            &self,
            company_id: Uuid,
            identity: (&str, &str, &str),
            types: &[&str],
            state_registration: Option<&str>,
            dates: (&str, Option<&str>),
        ) -> Uuid {
            let id = Uuid::now_v7();
            let (name, document, phone) = identity;
            sqlx::query(
                "INSERT INTO party.partners
                   (id, company_id, name, normalized_name, phone, document, types,
                    state_registration, created_at, deleted_at)
                 VALUES ($1, $2, $3, lower($3), $4, $5, $6, $7, $8, $9)",
            )
            .bind(id)
            .bind(company_id)
            .bind(name)
            .bind(phone)
            .bind(document)
            .bind(types)
            .bind(state_registration)
            .bind(at(dates.0))
            .bind(dates.1.map(at))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn payment_account(
            &self,
            company_id: Uuid,
            partner_id: Uuid,
            columns: [Option<&str>; 10],
            primary: bool,
            dates: (&str, Option<&str>),
        ) -> Uuid {
            let id = Uuid::now_v7();
            let mut query = sqlx::query(
                "INSERT INTO party.partner_payment_accounts
                   (id, company_id, partner_id, method, pix_key_type, pix_key, bank_code, branch,
                    number, account_kind, holder_name, holder_document, notes, is_primary,
                    created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
            )
            .bind(id)
            .bind(company_id)
            .bind(partner_id);
            for column in columns {
                query = query.bind(column);
            }
            query
                .bind(primary)
                .bind(at(dates.0))
                .bind(dates.1.map(at))
                .execute(self.pool)
                .await
                .unwrap();
            id
        }

        async fn address(&self, partner_id: Uuid, complement: Option<&str>) {
            sqlx::query(
                "INSERT INTO party.partner_addresses
                   (partner_id, street, number, complement, district, city, city_code, state, zip)
                 VALUES ($1, 'Rua das Flores; fundos', '120', $2, 'Centro', 'Bauru', '3506003',
                         'SP', '17010000')",
            )
            .bind(partner_id)
            .bind(complement)
            .execute(self.pool)
            .await
            .unwrap();
        }
    }

    struct Scenario {
        company: Uuid,
        ana: Uuid,
        bruno: Uuid,
        carla: Uuid,
        ana_member: Uuid,
        bruno_member: Uuid,
        carla_member: Uuid,
        joao: Uuid,
        formula: Uuid,
        other_company: Uuid,
        other_member: Uuid,
        other_partner: Uuid,
    }

    async fn scenario(pool: &PgPool) -> Scenario {
        migrate(pool).await;
        let seed = Seed { pool };
        let ana = seed
            .user("Ana", "ana@example.com", "+5514999999999", "52998224725")
            .await;
        let bruno = seed
            .user(
                "Bruno",
                "bruno@example.com",
                "+5514988888888",
                "11144477735",
            )
            .await;
        let carla = seed
            .user(
                "Carla",
                "carla@example.com",
                "+5514977777777",
                "12345678909",
            )
            .await;
        let dora = seed
            .user("Dora", "dora@example.com", "+5514955555555", "39053344705")
            .await;
        sqlx::query("UPDATE party.users SET deleted_at = $2 WHERE id = $1")
            .bind(carla)
            .bind(at("2026-05-01T15:00:00Z"))
            .execute(pool)
            .await
            .unwrap();

        let company = seed
            .company(
                "Cerealista Boa Safra",
                "11222333000181",
                "grain_merchant",
                Some("2026-10-14T13:30:00Z"),
            )
            .await;
        let ana_member = seed
            .member(company, ana, "owner", &[], ("2026-03-01T12:00:00Z", None))
            .await;
        let bruno_member = seed
            .member(
                company,
                bruno,
                "restricted",
                &["ticket:read", "partner:create", "partner:read"],
                ("2026-03-01T12:01:00Z", None),
            )
            .await;
        let carla_member = seed
            .member(
                company,
                carla,
                "restricted",
                &[],
                ("2026-03-01T12:02:00Z", Some("2026-05-01T15:00:00Z")),
            )
            .await;
        let joao = seed
            .partner(
                company,
                ("João da Silva", "52998224725", "+5514966666666"),
                &["producer", "driver"],
                Some("ISENTO"),
                ("2026-03-02T12:00:00Z", None),
            )
            .await;
        seed.address(joao, Some("Sala 2")).await;
        for (position, phone, is_main) in [
            (1, "+5514966666666", true),
            (2, "+551432221111", false),
            (3, "+12025550123", false),
        ] {
            sqlx::query(
                "INSERT INTO party.partner_phones
                   (id, company_id, partner_id, position, phone, is_main, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, now())",
            )
            .bind(Uuid::now_v7())
            .bind(company)
            .bind(joao)
            .bind(position as i16)
            .bind(phone)
            .bind(is_main)
            .execute(pool)
            .await
            .unwrap();
        }
        let formula = seed
            .partner(
                company,
                ("=HYPERLINK(\"x\")", "11444777000161", "+5514944444444"),
                &["customer"],
                None,
                ("2026-03-03T12:00:00Z", Some("2026-04-01T12:00:00Z")),
            )
            .await;

        let other_company = seed
            .company("Fazenda Outra", "12ABC34501DE35", "farm", None)
            .await;
        let other_member = seed
            .member(
                other_company,
                dora,
                "owner",
                &[],
                ("2026-03-01T12:00:00Z", None),
            )
            .await;
        let other_partner = seed
            .partner(
                other_company,
                ("Pedro", "52998224725", "+5514933333333"),
                &["carrier"],
                Some("110042490114"),
                ("2026-03-04T12:00:00Z", None),
            )
            .await;

        Scenario {
            company,
            ana,
            bruno,
            carla,
            ana_member,
            bruno_member,
            carla_member,
            joao,
            formula,
            other_company,
            other_member,
            other_partner,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn exports_a_removed_company_with_its_kind_in_words(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "companhia/companhia.csv"),
            csv(&[
                "Id;Nome;Documento;Tipo;Criada em;Removida em".to_string(),
                format!(
                    "{};Cerealista Boa Safra;11.222.333/0001-81;Cerealista;01/03/2026 09:00;\
                     14/10/2026 10:30",
                    s.company
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_every_member_with_their_contacts_role_and_permissions(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "companhia/membros.csv"),
            csv(&[
                "Id;Id do usuário;Nome;E-mail;Celular;Perfil;Permissões;Criado em;Removido em"
                    .to_string(),
                format!(
                    "{};{};Ana;ana@example.com;(14) 99999-9999;Dono;Todas;01/03/2026 09:00;",
                    s.ana_member, s.ana
                ),
                format!(
                    "{};{};Bruno;bruno@example.com;(14) 98888-8888;Restringido;\
                     \"Parceiros: Ver, Criar; Tickets: Ver\";01/03/2026 09:01;",
                    s.bruno_member, s.bruno
                ),
                format!(
                    "{};{};Carla;carla@example.com;(14) 97777-7777;Restringido;Nenhuma;\
                     01/03/2026 09:02;01/05/2026 12:00",
                    s.carla_member, s.carla
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn ac9_exports_an_empty_email_for_a_member_without_one(pool: PgPool) {
        let s = scenario(&pool).await;
        sqlx::query("UPDATE party.users SET email = NULL WHERE id = $1")
            .bind(s.ana)
            .execute(&pool)
            .await
            .unwrap();

        let files = export_company(&pool, s.company).await.unwrap();

        assert!(file(&files, "companhia/membros.csv").contains(&format!(
            "{};{};Ana;;(14) 99999-9999;Dono;Todas;01/03/2026 09:00;",
            s.ana_member, s.ana
        )));
    }

    #[sqlx::test(migrations = false)]
    async fn exports_every_partner_with_its_types_and_address_guarding_formulas(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "companhia/parceiros.csv"),
            csv(&[
                "Id;Nome;Documento;Telefone;Outros telefones;Tipos;Inscrição estadual;CEP;Rua;\
                 Número;Complemento;Bairro;UF;Município;Código IBGE do município;Criado em;\
                 Removido em"
                    .to_string(),
                format!(
                    "{};João da Silva;529.982.247-25;(14) 96666-6666;\"(14) 3222-1111; +12025550123\";\
                     Produtor, Motorista;ISENTO;\
                     17010-000;\"Rua das Flores; fundos\";120;Sala 2;Centro;SP;Bauru;3506003;\
                     02/03/2026 09:00;",
                    s.joao
                ),
                format!(
                    "{};\"'=HYPERLINK(\"\"x\"\")\";11.444.777/0001-61;(14) 94444-4444;;Cliente;;;;;;;;;;\
                     03/03/2026 09:00;01/04/2026 09:00",
                    s.formula
                ),
            ])
        );
    }

    async fn fiscal_document(
        pool: &PgPool,
        (company_id, partner_id): (Uuid, Uuid),
        document: &str,
        unit_name: Option<&str>,
        created_at: &str,
        removed_at: Option<&str>,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.partner_documents
               (id, company_id, partner_id, unit_name, document, state_registration, created_at,
                removed_at)
             VALUES ($1, $2, $3, $4, $5, 'ISENTO', $6, $7)",
        )
        .bind(id)
        .bind(company_id)
        .bind(partner_id)
        .bind(unit_name)
        .bind(document)
        .bind(at(created_at))
        .bind(removed_at.map(at))
        .execute(pool)
        .await
        .unwrap();
        id
    }

    #[sqlx::test(migrations = false)]
    async fn exports_every_fiscal_document_removed_ones_included_with_its_address(pool: PgPool) {
        let s = scenario(&pool).await;
        let matriz = fiscal_document(
            &pool,
            (s.company, s.joao),
            "52998224725",
            Some("Fazenda A"),
            "2026-03-05T12:00:00Z",
            None,
        )
        .await;
        sqlx::query(
            "INSERT INTO party.partner_document_addresses
               (document_id, company_id, street, number, complement, district, city, city_code,
                state, zip)
             VALUES ($1, $2, 'Rua das Flores', '120', NULL, 'Centro', 'Bauru', '3506003', 'SP',
                     '17010000')",
        )
        .bind(matriz)
        .bind(s.company)
        .execute(&pool)
        .await
        .unwrap();
        let gone = fiscal_document(
            &pool,
            (s.company, s.formula),
            "11444777000161",
            None,
            "2026-03-06T12:00:00Z",
            Some("2026-04-01T12:00:00Z"),
        )
        .await;
        fiscal_document(
            &pool,
            (s.other_company, s.other_partner),
            "11222333000181",
            None,
            "2026-03-07T12:00:00Z",
            None,
        )
        .await;

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "companhia/documentos_fiscais.csv"),
            csv(&[
                "Id;Id do parceiro;Nome da unidade;Documento;Inscrição estadual;CEP;Rua;\
                 Número;Complemento;Bairro;UF;Município;Código IBGE do município;Criado em;\
                 Removido em"
                    .to_string(),
                format!(
                    "{matriz};{};Fazenda A;529.982.247-25;ISENTO;17010-000;Rua das Flores;120;;\
                     Centro;SP;Bauru;3506003;05/03/2026 09:00;",
                    s.joao
                ),
                format!(
                    "{gone};{};;11.444.777/0001-61;ISENTO;;;;;;;;;06/03/2026 09:00;01/04/2026 09:00",
                    s.formula
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_without_a_phone_has_empty_phone_cells(pool: PgPool) {
        let s = scenario(&pool).await;
        let none = Seed { pool: &pool }
            .partner(
                s.company,
                ("Sem Telefone", "11222333000181", ""),
                &["customer"],
                None,
                ("2026-03-04T12:00:00Z", None),
            )
            .await;

        let files = export_company(&pool, s.company).await.unwrap();
        let text = file(&files, "companhia/parceiros.csv");
        let line = text
            .lines()
            .find(|l| l.starts_with(&none.to_string()))
            .unwrap();

        assert!(
            line.contains(";Sem Telefone;11.222.333/0001-81;;;Cliente;"),
            "{line}"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_partner_without_a_document_has_an_empty_document_cell(pool: PgPool) {
        let s = scenario(&pool).await;
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO party.partners
               (id, company_id, name, normalized_name, phone, document, person_kind, types,
                created_at)
             VALUES ($1, $2, 'Sem Documento', 'sem documento', '', NULL, 'individual',
                     ARRAY['producer'], $3)",
        )
        .bind(id)
        .bind(s.company)
        .bind(at("2026-03-05T12:00:00Z"))
        .execute(&pool)
        .await
        .unwrap();

        let files = export_company(&pool, s.company).await.unwrap();
        let text = file(&files, "companhia/parceiros.csv");
        let line = text
            .lines()
            .find(|l| l.starts_with(&id.to_string()))
            .unwrap();

        assert!(line.contains(";Sem Documento;;;;Produtor;"), "{line}");
    }

    #[sqlx::test(migrations = false)]
    async fn exports_every_payment_account_removed_ones_included_as_the_screens_show_them(
        pool: PgPool,
    ) {
        let s = scenario(&pool).await;
        let seed = Seed { pool: &pool };
        let pix = seed
            .payment_account(
                s.company,
                s.joao,
                [
                    Some("pix"),
                    Some("document"),
                    Some("52998224725"),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                ],
                true,
                ("2026-03-02T13:00:00Z", None),
            )
            .await;
        let bank = seed
            .payment_account(
                s.company,
                s.joao,
                [
                    Some("bank_account"),
                    None,
                    None,
                    Some("001"),
                    Some("1234-5"),
                    Some("12345-6"),
                    Some("savings"),
                    Some("Maria; da Silva"),
                    Some("11144477735"),
                    Some("=SUM(1)"),
                ],
                false,
                ("2026-03-02T14:00:00Z", Some("2026-04-01T12:00:00Z")),
            )
            .await;
        let phone = seed
            .payment_account(
                s.company,
                s.formula,
                [
                    Some("pix"),
                    Some("phone"),
                    Some("+5514999991111"),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                ],
                true,
                ("2026-03-03T13:00:00Z", None),
            )
            .await;
        let elsewhere = seed
            .payment_account(
                s.other_company,
                s.other_partner,
                [
                    Some("cash"),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                ],
                true,
                ("2026-03-04T13:00:00Z", None),
            )
            .await;

        let files = export_company(&pool, s.company).await.unwrap();

        let exported = file(&files, "companhia/contas_de_pagamento_dos_parceiros.csv");
        assert_eq!(
            exported,
            csv(&[
                PAYMENT_ACCOUNTS_HEADER.to_string(),
                format!(
                    "{pix};{};PIX;CPF ou CNPJ;529.982.247-25;;;;;;;;Sim;02/03/2026 10:00;",
                    s.joao
                ),
                format!(
                    "{bank};{};Conta bancária (TED);;;001;1234-5;12345-6;Poupança;\
                     \"Maria; da Silva\";111.444.777-35;'=SUM(1);Não;02/03/2026 11:00;\
                     01/04/2026 09:00",
                    s.joao
                ),
                format!(
                    "{phone};{};PIX;Celular;(14) 99999-1111;;;;;;;;Sim;03/03/2026 10:00;",
                    s.formula
                ),
            ])
        );
        assert!(!exported.contains(&elsewhere.to_string()));
    }

    #[sqlx::test(migrations = false)]
    async fn exports_a_removed_only_account_with_the_primary_it_had(pool: PgPool) {
        let s = scenario(&pool).await;
        let seed = Seed { pool: &pool };
        let cash = seed
            .payment_account(
                s.company,
                s.joao,
                [
                    Some("cash"),
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                ],
                true,
                ("2026-03-02T13:00:00Z", Some("2026-04-01T12:00:00Z")),
            )
            .await;

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "companhia/contas_de_pagamento_dos_parceiros.csv"),
            csv(&[
                PAYMENT_ACCOUNTS_HEADER.to_string(),
                format!(
                    "{cash};{};Dinheiro;;;;;;;;;;Sim;02/03/2026 10:00;01/04/2026 09:00",
                    s.joao
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn never_exports_another_company_data(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.other_company).await.unwrap();

        let everything: String = files
            .iter()
            .map(|entry| String::from_utf8(entry.bytes().to_vec()).unwrap())
            .collect();
        for id in [
            s.company,
            s.ana_member,
            s.bruno_member,
            s.carla_member,
            s.joao,
            s.formula,
        ] {
            assert!(!everything.contains(&id.to_string()), "{id}");
        }
        for id in [s.other_company, s.other_member, s.other_partner] {
            assert!(everything.contains(&id.to_string()), "{id}");
        }
        assert!(
            file(&files, "companhia/companhia.csv")
                .contains(";Fazenda Outra;12.ABC.345/01DE-35;Fazenda;")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_unknown_company_gets_every_file_with_its_header_only(pool: PgPool) {
        scenario(&pool).await;

        let files: Vec<(String, String)> = export_company(&pool, Uuid::now_v7())
            .await
            .unwrap()
            .into_iter()
            .map(|entry| {
                let (path, bytes) = entry.into_parts();
                (path, String::from_utf8(bytes).unwrap())
            })
            .collect();

        assert_eq!(
            files,
            [
                (
                    "companhia/companhia.csv",
                    "Id;Nome;Documento;Tipo;Criada em;Removida em",
                ),
                (
                    "companhia/membros.csv",
                    "Id;Id do usuário;Nome;E-mail;Celular;Perfil;Permissões;Criado em;Removido em",
                ),
                (
                    "companhia/parceiros.csv",
                    "Id;Nome;Documento;Telefone;Outros telefones;Tipos;Inscrição estadual;CEP;Rua;\
                     Número;Complemento;Bairro;UF;Município;Código IBGE do município;Criado em;\
                     Removido em",
                ),
                (
                    "companhia/documentos_fiscais.csv",
                    "Id;Id do parceiro;Nome da unidade;Documento;Inscrição estadual;CEP;Rua;\
                     Número;Complemento;Bairro;UF;Município;Código IBGE do município;Criado em;\
                     Removido em",
                ),
                (
                    "companhia/contas_de_pagamento_dos_parceiros.csv",
                    PAYMENT_ACCOUNTS_HEADER,
                ),
                (
                    "companhia/vinculos_entre_companhias.csv",
                    "Id;Id da fazenda;Id da cerealista;Nome da outra companhia;Id do parceiro;Criado em",
                ),
            ]
            .map(|(path, header)| (path.to_string(), csv(&[header.to_string()])))
        );
    }

    #[sqlx::test(migrations = false)]
    async fn reads_every_file_from_one_snapshot_even_while_the_partners_change(pool: PgPool) {
        let s = scenario(&pool).await;
        let before = file(
            &export_company(&pool, s.company).await.unwrap(),
            "companhia/parceiros.csv",
        );
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE party.partners IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *writer)
            .await
            .unwrap();
        let export = tokio::spawn({
            let pool = pool.clone();
            let company = s.company;
            async move { export_company(&pool, company).await }
        });

        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                       SELECT 1 FROM pg_locks
                       WHERE NOT granted AND relation = 'party.partners'::regclass)",
                )
                .fetch_one(&pool)
                .await
                .unwrap();
                if waiting {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        sqlx::query("UPDATE party.partners SET name = 'Mudou' WHERE company_id = $1")
            .bind(s.company)
            .execute(&mut *writer)
            .await
            .unwrap();
        writer.commit().await.unwrap();

        let files = export.await.unwrap().unwrap();

        assert_eq!(file(&files, "companhia/parceiros.csv"), before);
        let current = file(
            &export_company(&pool, s.company).await.unwrap(),
            "companhia/parceiros.csv",
        );
        assert!(current.contains(";Mudou;"));
    }

    #[sqlx::test(migrations = false)]
    async fn an_active_company_has_an_empty_removal_date(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.other_company).await.unwrap();

        assert_eq!(
            file(&files, "companhia/companhia.csv"),
            csv(&[
                "Id;Nome;Documento;Tipo;Criada em;Removida em".to_string(),
                format!(
                    "{};Fazenda Outra;12.ABC.345/01DE-35;Fazenda;01/03/2026 09:00;",
                    s.other_company
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_user_in_two_companies_is_listed_only_in_the_company_exported(pool: PgPool) {
        let s = scenario(&pool).await;
        let seed = Seed { pool: &pool };
        let other_membership = seed
            .member(
                s.other_company,
                s.ana,
                "restricted",
                &["partner:read"],
                ("2026-03-05T12:00:00Z", None),
            )
            .await;

        let exported = file(
            &export_company(&pool, s.company).await.unwrap(),
            "companhia/membros.csv",
        );
        let other = file(
            &export_company(&pool, s.other_company).await.unwrap(),
            "companhia/membros.csv",
        );

        assert!(exported.contains(&s.ana_member.to_string()));
        assert!(!exported.contains(&other_membership.to_string()));
        assert!(other.contains(&other_membership.to_string()));
        assert!(!other.contains(&s.ana_member.to_string()));
        assert!(other.contains("Parceiros: Ver"));
        assert!(!other.contains("Tickets"));
    }

    #[sqlx::test(migrations = false)]
    async fn cells_that_a_spreadsheet_could_run_are_guarded_in_every_file(pool: PgPool) {
        let s = scenario(&pool).await;
        let seed = Seed { pool: &pool };
        let frank = seed
            .user("-Maria", "frank@example.com", "+12025550123", "98765432100")
            .await;
        seed.member(
            s.company,
            frank,
            "restricted",
            &[],
            ("2026-03-06T12:00:00Z", None),
        )
        .await;
        seed.partner(
            s.company,
            ("+Soja Ltda", "98765432100", "+12025550123"),
            &["customer"],
            None,
            ("2026-03-06T12:00:00Z", None),
        )
        .await;

        let files = export_company(&pool, s.company).await.unwrap();

        let members = file(&files, "companhia/membros.csv");
        let partners = file(&files, "companhia/parceiros.csv");
        assert!(members.contains(";'-Maria;frank@example.com;'+12025550123;"));
        assert!(partners.contains(";'+Soja Ltda;987.654.321-00;'+12025550123;"));
    }

    #[sqlx::test(migrations = false)]
    async fn rows_created_at_the_same_instant_keep_a_stable_order_by_id(pool: PgPool) {
        let s = scenario(&pool).await;
        let seed = Seed { pool: &pool };
        let mut ids = Vec::new();
        for (name, document) in [
            ("Zeca", "11144477735"),
            ("Abel", "12345678909"),
            ("Mara", "39053344705"),
        ] {
            ids.push(
                seed.partner(
                    s.company,
                    (name, document, "+5514911112222"),
                    &["customer"],
                    None,
                    ("2026-03-10T12:00:00Z", None),
                )
                .await,
            );
        }
        ids.sort();

        let first = file(
            &export_company(&pool, s.company).await.unwrap(),
            "companhia/parceiros.csv",
        );
        let second = file(
            &export_company(&pool, s.company).await.unwrap(),
            "companhia/parceiros.csv",
        );

        let positions: Vec<usize> = ids
            .iter()
            .map(|id| first.find(&id.to_string()).unwrap())
            .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(first, second);
    }

    #[sqlx::test(migrations = false)]
    async fn the_exported_partners_count_matches_the_stored_rows_removed_ones_included(
        pool: PgPool,
    ) {
        let s = scenario(&pool).await;
        let stored: i64 =
            sqlx::query_scalar("SELECT count(*) FROM party.partners WHERE company_id = $1")
                .bind(s.company)
                .fetch_one(&pool)
                .await
                .unwrap();

        let exported = file(
            &export_company(&pool, s.company).await.unwrap(),
            "companhia/parceiros.csv",
        );

        assert_eq!(stored, 2);
        assert_eq!(exported.matches("\r\n").count() as i64, stored + 1);
        assert!(exported.contains(&s.joao.to_string()));
        assert!(exported.contains(&s.formula.to_string()));
    }
}
