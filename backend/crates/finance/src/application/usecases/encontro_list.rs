use std::collections::HashMap;

use shared_kernel::export::{CsvField, CsvWriter};
use shared_kernel::{Actor, Page, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{Ports, Repositories};
use crate::application::repositories::traits::settlement_repository::{
    EncontroFilter, EncontroLine,
};
use crate::application::usecases::document::sees_payroll;

/// The CSV stops here and says so on its last line.
pub const EXPORT_ROWS: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedEncontro {
    pub line: EncontroLine,
    pub partner_name: Option<String>,
    pub created_by_name: Option<String>,
    pub payable_created_by_name: Option<String>,
    pub reversed_by_name: Option<String>,
}

/// ADR 0048 D4.3: an owner, or whoever reads both the settlements and the titles.
fn authorize(actor: &Actor) -> Result<Uuid, UseCaseError> {
    actor.require("settlement:read")?;
    actor.require("title:read")?;
    Ok(actor.company_id())
}

pub struct ListEncontrosUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListEncontrosUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        mut filter: EncontroFilter,
        page: &PageRequest,
    ) -> Result<Page<NamedEncontro>, UseCaseError> {
        let company_id = authorize(actor)?;
        filter.hide_payroll = !sees_payroll(actor);
        let lines = self
            .repositories
            .settlements
            .encontros(company_id, &filter, page.limit(), page.offset())
            .await?;
        let total = self
            .repositories
            .settlements
            .count_encontros(company_id, &filter)
            .await?;
        Ok(Page {
            items: self.named(actor, company_id, lines).await?,
            total,
        })
    }

    pub async fn export(
        &self,
        actor: &Actor,
        mut filter: EncontroFilter,
    ) -> Result<Vec<u8>, UseCaseError> {
        let company_id = authorize(actor)?;
        filter.hide_payroll = !sees_payroll(actor);
        let lines = self
            .repositories
            .settlements
            .encontros(company_id, &filter, EXPORT_ROWS as i64 + 1, 0)
            .await?;
        csv(self.named(actor, company_id, lines).await?, EXPORT_ROWS)
    }

    /// Who recorded and who entered the payable, of the encontros the list shows.
    pub async fn authors(&self, actor: &Actor) -> Result<Vec<(Uuid, String)>, UseCaseError> {
        let company_id = authorize(actor)?;
        let ids = self
            .repositories
            .settlements
            .encontro_authors(company_id, !sees_payroll(actor))
            .await?;
        let mut authors: Vec<(Uuid, String)> = self
            .ports
            .members
            .names(company_id, &ids)
            .await?
            .into_iter()
            .collect();
        authors.sort_by(|a, b| (&a.1, a.0).cmp(&(&b.1, b.0)));
        Ok(authors)
    }

    async fn named(
        &self,
        actor: &Actor,
        company_id: Uuid,
        lines: Vec<EncontroLine>,
    ) -> Result<Vec<NamedEncontro>, UseCaseError> {
        let mut partners: Vec<Uuid> = lines.iter().filter_map(|line| line.partner_id).collect();
        partners.sort_unstable();
        partners.dedup();
        let mut members: Vec<Uuid> = lines
            .iter()
            .flat_map(|line| [line.created_by, line.payable_created_by, line.reversed_by])
            .flatten()
            .collect();
        members.sort_unstable();
        members.dedup();
        let partners = if actor.has("partner:read") {
            self.ports.partners.names(company_id, &partners).await?
        } else {
            HashMap::new()
        };
        let members = self.ports.members.names(company_id, &members).await?;
        let name = |id: Option<Uuid>| id.and_then(|id| members.get(&id).cloned());
        Ok(lines
            .into_iter()
            .map(|line| NamedEncontro {
                partner_name: line.partner_id.and_then(|id| partners.get(&id).cloned()),
                created_by_name: name(line.created_by),
                payable_created_by_name: name(line.payable_created_by),
                reversed_by_name: name(line.reversed_by),
                line,
            })
            .collect())
    }
}

fn csv(encontros: Vec<NamedEncontro>, cap: usize) -> Result<Vec<u8>, UseCaseError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Data",
        "Valor",
        "Motivo",
        "Parceiro",
        "Id da conta a pagar",
        "Conta a pagar",
        "Parcela a pagar",
        "Id da conta a receber",
        "Conta a receber",
        "Parcela a receber",
        "Criado por",
        "Criado em",
        "Conta a pagar lançada por",
        "Conta a pagar lançada em",
        "Estornado em",
        "Estornado por",
        "Motivo do estorno",
    ]);
    let truncated = encontros.len() > cap;
    for encontro in encontros.into_iter().take(cap) {
        let line = encontro.line;
        let payable_author = match line.payable_created_by_kind.as_deref() {
            None => "Autor desconhecido".to_string(),
            Some("system") => "Sistema".to_string(),
            Some("integration") => "Integração".to_string(),
            Some(_) => encontro.payable_created_by_name.unwrap_or_default(),
        };
        csv.row([
            CsvField::uuid(line.offset_id),
            CsvField::date(line.settled_on),
            CsvField::money(line.amount),
            CsvField::text(line.reason.unwrap_or_default()),
            CsvField::text(encontro.partner_name.unwrap_or_default()),
            CsvField::uuid(line.payable.title_id),
            CsvField::text(line.payable.description),
            CsvField::integer(i64::from(line.payable.installment_number)),
            CsvField::uuid(line.receivable.title_id),
            CsvField::text(line.receivable.description),
            CsvField::integer(i64::from(line.receivable.installment_number)),
            CsvField::text(encontro.created_by_name.unwrap_or_default()),
            CsvField::date_time(line.created_at),
            CsvField::text(payable_author),
            CsvField::date_time(line.payable_created_at),
            line.reversed_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
            CsvField::text(encontro.reversed_by_name.unwrap_or_default()),
            CsvField::text(line.reversal_reason.unwrap_or_default()),
        ]);
    }
    if truncated {
        let mut fields: [CsvField<'_>; 18] = std::array::from_fn(|_| CsvField::empty());
        fields[0] = CsvField::text("truncado");
        csv.row(fields);
    }
    Ok(csv.finish("encontros.csv")?.into_parts().1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::settlement_repository::EncontroLineSide;

    fn an_encontro() -> NamedEncontro {
        let side = EncontroLineSide {
            title_id: Uuid::now_v7(),
            description: "Conta".to_string(),
            installment_number: 1,
        };
        NamedEncontro {
            line: EncontroLine {
                offset_id: Uuid::now_v7(),
                settled_on: chrono::NaiveDate::from_ymd_opt(2026, 3, 10).unwrap(),
                amount: 2_000,
                reason: Some("=1+1".to_string()),
                partner_id: None,
                payable: side.clone(),
                receivable: side,
                created_by: None,
                created_at: "2026-03-10T12:00:00Z".parse().unwrap(),
                payable_created_by_kind: None,
                payable_created_by: None,
                payable_created_at: "2026-03-01T12:00:00Z".parse().unwrap(),
                reversed_at: None,
                reversed_by: None,
                reversal_reason: None,
            },
            partner_name: None,
            created_by_name: None,
            payable_created_by_name: None,
            reversed_by_name: None,
        }
    }

    #[test]
    fn guards_formulas_and_says_when_the_file_was_cut() {
        let bytes = csv(vec![an_encontro(), an_encontro()], 1).unwrap();

        let text = String::from_utf8(bytes).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[1].contains(";'=1+1;"), "{text}");
        assert!(lines[1].contains(";Autor desconhecido;"), "{text}");
        assert!(lines[2].starts_with("truncado;"), "{text}");
    }
}
