text_enum!(EmployerType, "employer_type", "Tipo de empregador inválido.", {
    RuralIndividual => "rural_individual",
    Company => "company",
});

text_enum!(TaxRegime, "tax_regime", "Regime tributário inválido.", {
    RuralIndividual => "rural_individual",
    Simples => "simples",
    LucroPresumido => "lucro_presumido",
    LucroReal => "lucro_real",
});

text_enum!(FgtsRounding, "fgts_rounding", "Arredondamento do FGTS inválido.", {
    Truncate => "truncate",
    HalfUp => "half_up",
});

text_enum!(InssSubstitution, "inss_substitution", "Substituição do INSS inválida.", {
    Funrural => "funrural",
});

text_enum!(ThirdPartyEntity, "entity", "Entidade de terceiros inválida.", {
    SalarioEducacao => "salario_educacao",
    Incra => "incra",
    Senai => "senai",
    Sesi => "sesi",
    Senac => "senac",
    Sesc => "sesc",
    Sebrae => "sebrae",
    Senar => "senar",
    Sest => "sest",
    Senat => "senat",
    Dpc => "dpc",
    FundoAeroviario => "fundo_aeroviario",
    Other => "other",
});

text_enum!(RubricNature, "nature", "Natureza da rubrica inválida.", {
    Earning => "earning",
    Deduction => "deduction",
    Informative => "informative",
});

text_enum!(ManagementCategory, "management_category", "Categoria gerencial inválida.", {
    Salary => "salary",
    Overtime => "overtime",
    Dsr => "dsr",
    Vacation => "vacation",
    VacationThird => "vacation_third",
    Advance => "advance",
    Bonus => "bonus",
    EmployeeInss => "employee_inss",
    Irrf => "irrf",
    Thirteenth => "thirteenth",
    Termination => "termination",
    NightPremium => "night_premium",
    HazardPremium => "hazard_premium",
    Commission => "commission",
    Other => "other",
});

impl ManagementCategory {
    pub fn in_provision_average_by_default(&self) -> bool {
        matches!(
            self,
            Self::Overtime
                | Self::Dsr
                | Self::Bonus
                | Self::NightPremium
                | Self::HazardPremium
                | Self::Commission
        )
    }
}

text_enum!(CostCenterKind, "kind", "Tipo de centro de custo inválido.", {
    Machine => "machine",
    Silo => "silo",
    Field => "field",
    Administrative => "administrative",
});

text_enum!(CostCenterSystemKey, "system_key", "Chave de sistema inválida.", {
    Administrative => "administrative",
});

text_enum!(RunType, "run_type", "Tipo de folha inválido.", {
    Monthly => "monthly",
    Vacation => "vacation",
    ThirteenthFirst => "thirteenth_first",
    ThirteenthSecond => "thirteenth_second",
    Termination => "termination",
    Advance => "advance",
});

impl RunType {
    pub fn takes_label(&self) -> bool {
        matches!(self, Self::Vacation | Self::Termination)
    }
}

text_enum!(VersionKind, "kind", "Tipo de versão inválido.", {
    Recorded => "recorded",
    Reversal => "reversal",
});

text_enum!(RunSource, "source", "Origem da folha inválida.", {
    Manual => "manual",
    FileImport => "file_import",
    AccountantLayout => "accountant_layout",
    PdfExtraction => "pdf_extraction",
});

text_enum!(OpeningKind, "kind", "Tipo de saldo inicial inválido.", {
    VacationDue => "vacation_due",
    VacationProportional => "vacation_proportional",
    ThirteenthProportional => "thirteenth_proportional",
});

text_enum!(DocumentPurpose, "purpose", "Finalidade do arquivo inválida.", {
    AccountantReport => "accountant_report",
    ImportFile => "import_file",
});

text_enum!(ImportFormat, "format", "Formato de importação inválido.", {
    Csv => "csv",
    Xlsx => "xlsx",
    AccountantLayout => "accountant_layout",
    Pdf => "pdf",
});

text_enum!(ImportStatus, "status", "Situação da importação inválida.", {
    Validated => "validated",
    Failed => "failed",
});

text_enum!(ProblemSeverity, "severity", "Gravidade inválida.", {
    Error => "error",
    Warning => "warning",
});

text_enum!(GuideKind, "guide_kind", "Tipo de guia inválido.", {
    FgtsDigital => "fgts_digital",
    DctfwebDarf => "dctfweb_darf",
    DarfIrrf => "darf_irrf",
    Other => "other",
});

text_enum!(GuidePeriod, "period", "Período da guia inválido.", {
    Monthly => "monthly",
    Thirteenth => "thirteenth",
});

text_enum!(TitleRole, "role", "Destino da conta inválido.", {
    Personnel => "personnel",
    FunruralProduction => "funrural_production",
    FunruralWithheld => "funrural_withheld",
    OtherTax => "other_tax",
});

text_enum!(GuideComponent, "component", "Componente da guia inválido.", {
    EmployerInss => "employer_inss",
    Rat => "rat",
    ThirdParties => "third_parties",
    EmployeeInss => "employee_inss",
    Irrf => "irrf",
    Fgts => "fgts",
    FunruralProduction => "funrural_production",
    FunruralWithheld => "funrural_withheld",
    OtherTax => "other_tax",
});

impl GuideComponent {
    pub fn role(&self) -> TitleRole {
        match self {
            Self::FunruralProduction => TitleRole::FunruralProduction,
            Self::FunruralWithheld => TitleRole::FunruralWithheld,
            Self::OtherTax => TitleRole::OtherTax,
            _ => TitleRole::Personnel,
        }
    }

    pub fn is_employer_previdenciario(&self) -> bool {
        matches!(self, Self::EmployerInss | Self::Rat | Self::ThirdParties)
    }
}

text_enum!(AllocationScope, "scope", "Escopo do rateio inválido.", {
    Default => "default",
    Month => "month",
});

text_enum!(AllocationOrigin, "origin", "Origem do rateio inválida.", {
    User => "user",
    EmployeeField => "employee_field",
    Fallback => "fallback",
    WorkLog => "work_log",
    MachineHours => "machine_hours",
});

#[cfg(test)]
mod tests {
    use super::*;

    mod employer_type {
        use super::*;
        text_enum_tests!(EmployerType);
    }
    mod tax_regime {
        use super::*;
        text_enum_tests!(TaxRegime);
    }
    mod third_party_entity {
        use super::*;
        text_enum_tests!(ThirdPartyEntity);
    }
    mod management_category {
        use super::*;
        text_enum_tests!(ManagementCategory);
    }
    mod run_type {
        use super::*;
        text_enum_tests!(RunType);
    }
    mod cost_center_kind {
        use super::*;
        text_enum_tests!(CostCenterKind);
    }
    mod opening_kind {
        use super::*;
        text_enum_tests!(OpeningKind);
    }

    #[test]
    fn variable_pay_categories_enter_the_provision_average_by_default() {
        let averaged: Vec<_> = ManagementCategory::ALL
            .iter()
            .filter(|category| category.in_provision_average_by_default())
            .map(ManagementCategory::as_str)
            .collect();

        assert_eq!(
            averaged,
            [
                "overtime",
                "dsr",
                "bonus",
                "night_premium",
                "hazard_premium",
                "commission"
            ]
        );
    }

    mod guide_component {
        use super::*;
        text_enum_tests!(GuideComponent);
    }

    #[test]
    fn each_component_belongs_to_one_title_role() {
        let personnel: Vec<_> = GuideComponent::ALL
            .iter()
            .filter(|component| component.role() == TitleRole::Personnel)
            .map(GuideComponent::as_str)
            .collect();
        assert_eq!(
            personnel,
            [
                "employer_inss",
                "rat",
                "third_parties",
                "employee_inss",
                "irrf",
                "fgts"
            ]
        );
        assert_eq!(
            GuideComponent::FunruralProduction.role(),
            TitleRole::FunruralProduction
        );
        assert!(GuideComponent::Rat.is_employer_previdenciario());
        assert!(!GuideComponent::EmployeeInss.is_employer_previdenciario());
    }

    #[test]
    fn only_vacation_and_termination_runs_take_a_label() {
        let labelled: Vec<_> = RunType::ALL
            .iter()
            .filter(|run_type| run_type.takes_label())
            .collect();

        assert_eq!(labelled, [&RunType::Vacation, &RunType::Termination]);
    }
}
