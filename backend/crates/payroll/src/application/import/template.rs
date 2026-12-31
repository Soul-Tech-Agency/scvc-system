use std::collections::{BTreeMap, HashMap};

use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::csv::Table;
use super::numbers::{decimal, is_ambiguous};
use crate::application::ports::employee_directory::{DirectoryEmployee, EmployeeDirectory};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::usecases::run::{RubricLineInput, RunEmployeeInput};
use crate::enterprise::entities::import::{Mapping, Problem, TemplateField, run_type_of_template};
use crate::enterprise::entities::rubric::Rubric;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::cost_center_name::CostCenterName;
use crate::enterprise::value_objects::cpf;
use crate::enterprise::value_objects::kinds::RunType;

pub const TEMPLATE_HEADER: [&str; 14] = [
    "competencia",
    "tipo_folha",
    "cpf",
    "nome",
    "cargo",
    "salario_base",
    "horas_mes",
    "codigo_rubrica",
    "referencia",
    "valor",
    "base_inss",
    "base_fgts",
    "valor_fgts",
    "base_irrf",
];

pub fn template_csv() -> String {
    format!(
        "{}\r\n10/2026;mensal;000.000.000-00;Nome do funcionário;Tratorista;2900,00;220,00;8781;30,000;2900,00;3708,37;3708,37;296,66;3367,92\r\n",
        TEMPLATE_HEADER.join(";")
    )
}

pub fn echo(value: &str) -> String {
    value.chars().take(12).collect()
}

pub struct ImportContext<'a> {
    pub company_id: Uuid,
    pub competence: Competence,
    pub run_type: RunType,
    pub mapping: &'a Mapping,
    pub rubrics: &'a [Rubric],
    pub partners: &'a dyn PartnerDirectory,
    pub employees: &'a dyn EmployeeDirectory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EmployeeFields {
    cargo: String,
    salario_base: i64,
    horas_mes: i32,
    base_inss: i64,
    base_fgts: i64,
    valor_fgts: i64,
    base_irrf: i64,
}

struct Group {
    row: u32,
    cpf: String,
    name: Option<String>,
    fields: EmployeeFields,
    lines: Vec<(u32, String, Option<i64>, i64)>,
}

fn competence_of(value: &str) -> Option<Competence> {
    let (month, year) = value.trim().split_once('/')?;
    Competence::of(year.trim().parse().ok()?, month.trim().parse().ok()?).ok()
}

struct Row<'a> {
    separator: Option<char>,
    number: u32,
    values: &'a [String],
    columns: &'a HashMap<TemplateField, usize>,
    mapping: &'a Mapping,
    problems: &'a mut Vec<Problem>,
}

impl Row<'_> {
    fn text(&self, field: TemplateField) -> &str {
        self.columns
            .get(&field)
            .and_then(|index| self.values.get(*index))
            .map_or("", |value| value.trim())
    }

    fn fail(&mut self, field: TemplateField, code: &str, message: String) {
        self.problems.push(Problem::error(
            Some(self.number),
            Some(self.mapping.column_for(field)),
            code,
            message,
        ));
    }

    fn required(&mut self, field: TemplateField) -> Option<String> {
        let value = self.text(field).to_string();
        if value.is_empty() {
            self.fail(
                field,
                "required",
                format!("Preencha a coluna {}.", self.mapping.column_for(field)),
            );
            None
        } else {
            Some(value)
        }
    }

    fn number(&mut self, field: TemplateField, scale: u32, signed: bool) -> Option<i64> {
        let value = self.required(field)?;
        let parsed = decimal(&value, scale, signed);
        if matches!(self.separator, Some(',') | None) && is_ambiguous(&value) {
            self.problems.push(Problem::warning(
                Some(self.number),
                Some(self.mapping.column_for(field)),
                "number_ambiguous",
                format!(
                    "O valor {} da coluna {} foi lido como milhar; confira se não são casas decimais.",
                    echo(&value),
                    self.mapping.column_for(field)
                ),
            ));
        }
        if parsed.is_none() {
            self.fail(
                field,
                "number_invalid",
                format!(
                    "Valor inválido na coluna {} (use até {scale} casas decimais).",
                    self.mapping.column_for(field)
                ),
            );
        }
        parsed
    }

    fn optional_number(&mut self, field: TemplateField, scale: u32) -> Option<Option<i64>> {
        if self.text(field).is_empty() {
            return Some(None);
        }
        self.number(field, scale, true).map(Some)
    }
}

fn map_columns(
    table: &Table,
    mapping: &Mapping,
    problems: &mut Vec<Problem>,
) -> HashMap<TemplateField, usize> {
    let header: Vec<String> = table
        .header
        .iter()
        .map(|name| CostCenterName::key(name))
        .collect();
    let mut columns = HashMap::new();
    for field in TemplateField::ALL {
        let wanted = CostCenterName::key(mapping.column_for(field));
        let mut found = (0..header.len()).filter(|index| header[*index] == wanted);
        match found.next() {
            Some(_) if found.next().is_some() => problems.push(Problem::error(
                Some(1),
                Some(mapping.column_for(field)),
                "column_repeated",
                format!(
                    "A coluna {} aparece mais de uma vez no cabeçalho. Deixe só uma; no Excel, confira também as colunas escondidas.",
                    mapping.column_for(field)
                ),
            )),
            Some(index) => {
                columns.insert(field, index);
            }
            None if field.required() => problems.push(Problem::error(
                Some(1),
                Some(mapping.column_for(field)),
                "column_missing",
                format!(
                    "Coluna {} não encontrada no cabeçalho.",
                    mapping.column_for(field)
                ),
            )),
            None => {}
        }
    }
    columns
}

fn read_groups(
    table: &Table,
    context: &ImportContext<'_>,
    columns: &HashMap<TemplateField, usize>,
    problems: &mut Vec<Problem>,
) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut by_cpf: HashMap<String, usize> = HashMap::new();
    for (number, values) in &table.rows {
        let mut row = Row {
            separator: table.separator,
            number: *number,
            values,
            columns,
            mapping: context.mapping,
            problems,
        };
        if let Some(value) = row.required(TemplateField::Competencia)
            && competence_of(&value) != Some(context.competence)
        {
            row.fail(
                TemplateField::Competencia,
                "competence_mismatch",
                format!("A competência da linha não é {}.", context.competence),
            );
        }
        if let Some(value) = row.required(TemplateField::TipoFolha)
            && run_type_of_template(&value) != Some(context.run_type)
        {
            row.fail(
                TemplateField::TipoFolha,
                "run_type_mismatch",
                "O tipo de folha da linha não é o escolhido na importação.".to_string(),
            );
        }
        let document = row
            .required(TemplateField::Cpf)
            .map(|value| cpf::digits(&value))
            .map(|digits| {
                // Excel drops the leading zeros of a CPF typed as a number.
                if table.separator.is_none() && (8..11).contains(&digits.len()) {
                    format!("{digits:0>11}")
                } else {
                    digits
                }
            });
        let document = match document {
            Some(document) if cpf::is_valid(&document) => Some(document),
            Some(document) => {
                row.fail(
                    TemplateField::Cpf,
                    "cpf_invalid",
                    format!("CPF {} inválido.", cpf::masked(&document)),
                );
                None
            }
            None => None,
        };
        let cargo = row.required(TemplateField::Cargo);
        let cargo = match cargo {
            Some(cargo) if cargo.chars().any(char::is_control) => {
                row.fail(
                    TemplateField::Cargo,
                    "text_invalid",
                    "O cargo tem caracteres inválidos ou quebra de linha. Corrija o texto ou salve o arquivo como CSV UTF-8.".to_string(),
                );
                None
            }
            other => other,
        };
        let salario_base = row.number(TemplateField::SalarioBase, 2, false);
        let horas_mes = row
            .number(TemplateField::HorasMes, 2, false)
            .and_then(|hours| i32::try_from(hours).ok());
        let code = row.required(TemplateField::CodigoRubrica);
        let lost_zeros = columns
            .get(&TemplateField::CodigoRubrica)
            .is_some_and(|index| table.lost_zeros.contains(&(*number, *index)));
        let code = if lost_zeros {
            row.fail(
                TemplateField::CodigoRubrica,
                "rubric_zeros_lost",
                "O Excel mostra zeros na frente deste código, mas guarda só o número. Digite o código como texto, com um apóstrofo na frente.".to_string(),
            );
            None
        } else {
            code
        };
        let referencia = row.optional_number(TemplateField::Referencia, 3);
        let valor = row.number(TemplateField::Valor, 2, false);
        let base_inss = row.number(TemplateField::BaseInss, 2, false);
        let base_fgts = row.number(TemplateField::BaseFgts, 2, false);
        let valor_fgts = row.number(TemplateField::ValorFgts, 2, false);
        let base_irrf = row.number(TemplateField::BaseIrrf, 2, false);
        let name = Some(row.text(TemplateField::Nome).to_string()).filter(|name| !name.is_empty());

        let (
            Some(document),
            Some(cargo),
            Some(salario_base),
            Some(horas_mes),
            Some(code),
            Some(referencia),
            Some(valor),
            Some(base_inss),
            Some(base_fgts),
            Some(valor_fgts),
            Some(base_irrf),
        ) = (
            document,
            cargo,
            salario_base,
            horas_mes,
            code,
            referencia,
            valor,
            base_inss,
            base_fgts,
            valor_fgts,
            base_irrf,
        )
        else {
            continue;
        };
        let fields = EmployeeFields {
            cargo,
            salario_base,
            horas_mes,
            base_inss,
            base_fgts,
            valor_fgts,
            base_irrf,
        };
        match by_cpf.get(&document) {
            Some(&index) => {
                let group = &mut groups[index];
                if group.fields != fields {
                    row.fail(
                        TemplateField::Cpf,
                        "employee_fields_disagree",
                        format!(
                            "Cargo, salário, horas ou bases do CPF {} diferentes da linha {}.",
                            cpf::masked(&document),
                            group.row
                        ),
                    );
                    continue;
                }
                group.lines.push((*number, code, referencia, valor));
            }
            None => {
                by_cpf.insert(document.clone(), groups.len());
                groups.push(Group {
                    row: *number,
                    cpf: document,
                    name,
                    fields,
                    lines: vec![(*number, code, referencia, valor)],
                });
            }
        }
    }
    groups
}

fn active_record(
    records: &[DirectoryEmployee],
    partner_id: Uuid,
    competence: Competence,
) -> Option<&DirectoryEmployee> {
    let first = competence.first_day();
    let last = competence.last_day().unwrap_or(first);
    records
        .iter()
        .filter(|record| record.partner_id == partner_id && record.active_on(first, last))
        .max_by_key(|record| (record.admitted_on, record.id))
}

pub async fn build_draft(
    table: &Table,
    context: &ImportContext<'_>,
) -> Result<(Vec<RunEmployeeInput>, Vec<Problem>), UseCaseError> {
    let mut problems = table.warnings.clone();
    let columns = map_columns(table, context.mapping, &mut problems);
    if problems.iter().any(Problem::is_error) {
        return Ok((Vec::new(), problems));
    }
    if table.rows.is_empty() {
        problems.push(Problem::error(
            None,
            None,
            "file_empty",
            "O arquivo não tem linhas de rubrica.".to_string(),
        ));
        return Ok((Vec::new(), problems));
    }
    let groups = read_groups(table, context, &columns, &mut problems);

    let documents: Vec<String> = groups.iter().map(|group| group.cpf.clone()).collect();
    let partners: HashMap<String, (Uuid, String)> = context
        .partners
        .find_by_documents(context.company_id, &documents)
        .await?
        .into_iter()
        .map(|partner| (cpf::digits(&partner.document), (partner.id, partner.name)))
        .collect();
    let records = context.employees.all(context.company_id).await?;
    let rubrics: HashMap<&str, &Rubric> = context
        .rubrics
        .iter()
        .filter(|rubric| rubric.deleted_at().is_none())
        .map(|rubric| (rubric.code(), rubric))
        .collect();

    let mut employees = Vec::with_capacity(groups.len());
    for group in groups {
        let masked = cpf::masked(&group.cpf);
        let record = partners
            .get(&group.cpf)
            .and_then(|(partner_id, _)| active_record(&records, *partner_id, context.competence));
        let Some(record) = record else {
            problems.push(Problem::error(
                Some(group.row),
                Some(context.mapping.column_for(TemplateField::Cpf)),
                "employee_not_found",
                format!(
                    "CPF {masked} sem funcionário cadastrado nesta empresa em {}.",
                    context.competence
                ),
            ));
            continue;
        };
        if let (Some(typed), Some((_, registered))) = (&group.name, partners.get(&group.cpf))
            && CostCenterName::key(typed) != CostCenterName::key(registered)
        {
            problems.push(Problem::warning(
                Some(group.row),
                Some(context.mapping.column_for(TemplateField::Nome)),
                "name_mismatch",
                format!("O nome da linha é diferente do cadastro do CPF {masked}."),
            ));
        }
        let mut lines = Vec::with_capacity(group.lines.len());
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for (row, code, reference, amount) in &group.lines {
            let column = Some(context.mapping.column_for(TemplateField::CodigoRubrica));
            match rubrics.get(code.as_str()) {
                None => problems.push(Problem::error(
                    Some(*row),
                    column,
                    "rubric_not_found",
                    format!("Rubrica {} não cadastrada.", echo(code)),
                )),
                Some(rubric) if !rubric.usable() => problems.push(Problem::error(
                    Some(*row),
                    column,
                    "rubric_inactive",
                    format!("Rubrica {} inativa.", echo(code)),
                )),
                Some(rubric) => {
                    *seen.entry(code.clone()).or_default() += 1;
                    lines.push(RubricLineInput {
                        rubric_id: rubric.id(),
                        reference: *reference,
                        amount: *amount,
                    });
                }
            }
        }
        for (code, count) in seen.into_iter().filter(|(_, count)| *count > 1) {
            problems.push(Problem::warning(
                Some(group.row),
                Some(context.mapping.column_for(TemplateField::CodigoRubrica)),
                "rubric_repeated",
                format!(
                    "Rubrica {} aparece {count} vezes para o CPF {masked}.",
                    echo(&code)
                ),
            ));
        }
        employees.push(RunEmployeeInput {
            employee_id: record.id,
            job_title: Some(group.fields.cargo),
            base_salary: group.fields.salario_base,
            monthly_hours: group.fields.horas_mes,
            inss_base: group.fields.base_inss,
            fgts_base: group.fields.base_fgts,
            fgts_amount: group.fields.valor_fgts,
            irrf_base: group.fields.base_irrf,
            lines,
        });
    }
    let mut seen_employees: HashMap<Uuid, usize> = HashMap::new();
    for employee in &employees {
        *seen_employees.entry(employee.employee_id).or_default() += 1;
    }
    if seen_employees.values().any(|count| *count > 1) {
        problems.push(Problem::error(
            None,
            None,
            "employee_repeated",
            "Dois CPFs apontam para o mesmo funcionário.".to_string(),
        ));
    }
    Ok((employees, problems))
}
