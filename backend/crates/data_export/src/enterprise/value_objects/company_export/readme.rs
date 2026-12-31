use std::fmt::Write;

use chrono::{DateTime, Utc};
use chrono_tz::America::Sao_Paulo;

const BOM: &str = "\u{feff}";

const FOLDERS: &[(&str, &str)] = &[
    (
        "companhia",
        "a companhia, os seus membros (com e-mails e telefones) e os seus parceiros.",
    ),
    (
        "estoque",
        "produtos, safras, movimentações e as suas linhas, saldos, e as ações das dívidas de grão (acoes_dividas_de_grao.csv).",
    ),
    (
        "balanca",
        "balanças, tickets, participantes, descontos, correções e códigos de balança (com a coluna Umidade, que marca os descontos de umidade).",
    ),
    (
        "financeiro",
        "contas, lançamentos, categorias, títulos, parcelas, baixas, contratos, fixações, vínculos, compras, vendas, retiradas, compras de insumos, o histórico da lousa, fretes e configurações.",
    ),
    (
        "fiscal",
        "o perfil fiscal (nunca o certificado digital), os perfis e as regras de tributação, as vigências das regras (vigencias_das_regras_fiscais.csv), os dados fiscais dos produtos, as notas e as respostas da SEFAZ, e o XML e o PDF de cada nota.",
    ),
    (
        "compras_internas",
        "os pedidos de compra com a loja escolhida, a aprovação, a compra, o cancelamento e a despesa, as suas cotações e a configuração de aprovação.",
    ),
    (
        "tarefas",
        "áreas, setores e os seus cuidadores, tarefas com os seus responsáveis, passos, comentários e mudanças de situação, observações, rotinas e as suas execuções, os destinatários do relatório, e as fotos e os vídeos não removidos, em tarefas/fotos-e-videos/<aaaa-mm-dd>/<área>/<setor>/<ponto>/.",
    ),
    (
        "lavoura",
        "as propriedades, os talhões, os plantios, as aplicações e os seus itens, e as colheitas.",
    ),
    (
        "funcionarios",
        "os funcionários, as suas batidas de ponto e os ajustes das batidas, os meses fechados, os horários previstos e as ausências.",
    ),
    (
        "folha",
        "os perfis de encargos, as rubricas, os centros de custo, os códigos de receita, as folhas com as suas versões, funcionários e rubricas, as guias de encargos, os rateios, os saldos iniciais das provisões, as importações, e os PDF e arquivos da folha ainda guardados, em folha/arquivos/.",
    ),
    (
        "secagem",
        "os itens do custo da secagem, os secadores, os silos, os turnos e as suas leituras.",
    ),
    (
        "formularios",
        "os modelos de fichas e documentos, com as versões publicadas e o rascunho, em formularios/modelos/, os documentos emitidos com os dados impressos (emitidos.csv), e o PDF de cada um, em formularios/emitidos/.",
    ),
    (
        "paineis",
        "o dashboard de cada membro atual, um arquivo por membro, com o id do usuário no nome (o mesmo id da lista de membros, em companhia/): os cards com os seus títulos e contas, sem os valores calculados.",
    ),
    ("auditoria", "os registros de alterações da companhia."),
];

const FORMAT: &[&str] = &[
    "As planilhas (.csv) usam ponto e vírgula (;) como separador, em UTF-8 com BOM, com a primeira linha de títulos em português, e abrem direto no Excel.",
    "Cada linha traz o seu id (UUID) e os ids dos registros a que se refere, para ligar uma planilha à outra.",
    "Valores em reais com vírgula decimal e sem separador de milhar (1234,56); quantidades na unidade do produto (kg, L ou unidades) com vírgula decimal (18000,5); percentuais e medidas com vírgula decimal.",
    "Datas no formato dd/mm/aaaa e horários no formato dd/mm/aaaa HH:mm, no horário de Brasília; os registros de alterações têm também os segundos (dd/mm/aaaa HH:mm:ss).",
    "Opções como aparecem no sistema (Entrada, Saída, A prazo), Sim ou Não, e campo vazio quando não há valor.",
    "Um texto que começa com =, +, -, @, tabulação ou retorno de carro recebe um ' na frente, para que a planilha nunca o execute como fórmula.",
    "Os XML e os PDF das notas estão exatamente como foram guardados.",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Readme {
    text: String,
}

impl Readme {
    pub const PATH: &'static str = "LEIA-ME.txt";

    pub fn new(
        company_name: &str,
        document: &str,
        exported_at: DateTime<Utc>,
        folders: &[&str],
    ) -> Self {
        let exported_at = exported_at
            .with_timezone(&Sao_Paulo)
            .format("%d/%m/%Y %H:%M");
        let mut text = String::new();
        let mut line = |content: &str| {
            text.push_str(content);
            text.push_str("\r\n");
        };

        line("LEIA-ME");
        line("");
        line("Exportação dos dados da companhia");
        line("");
        line(&format!("Companhia: {}", company_name.trim()));
        line(&format!("CPF/CNPJ: {document}"));
        line(&format!(
            "Exportado em: {exported_at} (horário de Brasília)"
        ));
        line("");
        line(
            "Este arquivo .zip reúne todos os dados da companhia guardados no sistema. Depois que a companhia é apagada, o sistema não guarda mais nenhum dos seus dados: guarde este arquivo em um lugar seguro.",
        );
        line("");
        line("O QUE CADA PASTA TEM");
        line("");
        for folder in ordered(folders) {
            let mut entry = format!("{folder}/");
            if let Some((_, description)) = FOLDERS.iter().find(|(known, _)| *known == folder) {
                let _ = write!(entry, ": {description}");
            }
            line(&entry);
        }
        line("");
        line("FORMATO DOS ARQUIVOS");
        line("");
        for rule in FORMAT {
            line(&format!("- {rule}"));
        }
        line("");
        line("OBRIGAÇÃO LEGAL");
        line("");
        line(
            "Guardar o XML das notas fiscais por 5 anos é obrigação legal da companhia. O sistema não guarda mais esses arquivos: este .zip é a cópia da companhia.",
        );

        Self { text }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(BOM.len() + self.text.len());
        bytes.extend_from_slice(BOM.as_bytes());
        bytes.extend_from_slice(self.text.as_bytes());
        bytes
    }
}

fn ordered<'a>(folders: &[&'a str]) -> Vec<&'a str> {
    let mut ordered: Vec<&str> = FOLDERS
        .iter()
        .filter_map(|(known, _)| folders.iter().copied().find(|folder| folder == known))
        .collect();
    let mut unknown: Vec<&str> = folders
        .iter()
        .copied()
        .filter(|folder| !FOLDERS.iter().any(|(known, _)| known == folder))
        .collect();
    unknown.sort_unstable();
    unknown.dedup();
    ordered.extend(unknown);
    ordered
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    impl Readme {
        fn text(&self) -> &str {
            &self.text
        }
    }

    fn readme(folders: &[&str]) -> Readme {
        Readme::new(
            "Cerealista Boa Safra",
            "11222333000181",
            Utc.with_ymd_and_hms(2026, 10, 15, 13, 5, 0).unwrap(),
            folders,
        )
    }

    #[test]
    fn names_the_company_its_document_and_when_it_was_exported_in_brasilia_time() {
        let text = readme(&["companhia"]).text().to_string();

        assert!(text.contains("Companhia: Cerealista Boa Safra\r\n"));
        assert!(text.contains("CPF/CNPJ: 11222333000181\r\n"));
        assert!(text.contains("Exportado em: 15/10/2026 10:05 (horário de Brasília)\r\n"));
    }

    #[test]
    fn describes_each_folder_present_in_the_order_of_the_modules() {
        let text = readme(&["auditoria", "fiscal", "companhia", "estoque", "financeiro"])
            .text()
            .to_string();

        let positions: Vec<usize> = [
            "companhia/: a companhia, os seus membros (com e-mails e telefones)",
            "estoque/: produtos, safras",
            "financeiro/: contas, lançamentos",
            "fiscal/: o perfil fiscal (nunca o certificado digital)",
            "auditoria/: os registros de alterações",
        ]
        .iter()
        .map(|line| text.find(line).unwrap())
        .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(!text.contains("balanca/"));
    }

    #[test]
    fn lists_the_scale_folder_only_when_it_is_present() {
        assert!(
            readme(&["companhia", "balanca"])
                .text()
                .contains("balanca/: balanças, tickets")
        );
    }

    #[test]
    fn lists_the_purchases_tasks_staff_and_drying_folders_before_the_audit() {
        let text = readme(&[
            "auditoria",
            "formularios",
            "secagem",
            "funcionarios",
            "tarefas",
            "compras_internas",
            "fiscal",
        ])
        .text()
        .to_string();

        let positions: Vec<usize> = [
            "fiscal/: ",
            "compras_internas/: os pedidos de compra",
            "tarefas/: áreas, setores",
            "funcionarios/: os funcionários, as suas batidas de ponto",
            "secagem/: os itens do custo da secagem",
            "formularios/: os modelos de fichas e documentos",
            "auditoria/: ",
        ]
        .iter()
        .map(|line| text.find(line).unwrap())
        .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn lists_the_payroll_folder_after_the_staff_one() {
        let text = readme(&["auditoria", "folha", "funcionarios"])
            .text()
            .to_string();

        let staff = text.find("funcionarios/: ").unwrap();
        let payroll = text.find("folha/: os perfis de encargos").unwrap();
        let audit = text.find("auditoria/: ").unwrap();
        assert!(staff < payroll && payroll < audit);
    }

    #[test]
    fn lists_the_dashboards_before_the_audit_and_says_they_have_no_values() {
        let text = readme(&["auditoria", "paineis", "formularios"])
            .text()
            .to_string();

        let forms = text.find("formularios/: ").unwrap();
        let dashboards = text
            .find("paineis/: o dashboard de cada membro atual")
            .unwrap();
        let audit = text.find("auditoria/: ").unwrap();
        assert!(forms < dashboards && dashboards < audit);
        assert!(text.contains("sem os valores calculados"));
    }

    #[test]
    fn names_the_grain_debt_actions_and_the_tax_rule_versions_files() {
        let text = readme(&["estoque", "fiscal"]).text().to_string();

        assert!(text.contains("estoque/: produtos, safras, movimentações e as suas linhas, saldos, e as ações das dívidas de grão (acoes_dividas_de_grao.csv)."));
        assert!(text.contains("as vigências das regras (vigencias_das_regras_fiscais.csv)"));
    }

    #[test]
    fn lists_an_unknown_folder_without_a_description() {
        assert!(
            readme(&["outros", "companhia"])
                .text()
                .contains("\r\noutros/\r\n")
        );
    }

    #[test]
    fn explains_the_formats_of_the_files() {
        let text = readme(&["companhia"]).text().to_string();

        assert!(text.contains("ponto e vírgula (;)"));
        assert!(text.contains("UTF-8 com BOM"));
        assert!(text.contains("1234,56"));
        assert!(text.contains("dd/mm/aaaa HH:mm"));
        assert!(text.contains("Sim ou Não"));
        assert!(text.contains("nunca o execute como fórmula"));
        assert!(text.contains("exatamente como foram guardados"));
    }

    #[test]
    fn says_keeping_the_notes_xml_for_5_years_is_the_company_legal_duty() {
        assert!(readme(&["fiscal"]).text().contains(
            "Guardar o XML das notas fiscais por 5 anos é obrigação legal da companhia."
        ));
    }

    #[test]
    fn is_written_in_utf8_with_bom_and_crlf_line_endings() {
        let bytes = readme(&["companhia"]).into_bytes();
        let text = String::from_utf8(bytes.clone()).unwrap();

        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert!(text.ends_with("\r\n"));
        assert!(!text.replace("\r\n", "").contains('\n'));
    }
}
