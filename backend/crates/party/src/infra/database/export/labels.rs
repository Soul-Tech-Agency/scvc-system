use std::collections::BTreeMap;

use shared_kernel::value_objects::{CompanyKind, PartnerType};

use crate::enterprise::value_objects::member::role::Role;
use crate::enterprise::value_objects::payment_account::bank_account::BankAccountKind;
use crate::enterprise::value_objects::payment_account::method::PaymentMethod;
use crate::enterprise::value_objects::payment_account::pix_key::PixKeyType;

const RESOURCES: [(&str, &str); 43] = [
    ("company", "Dados da companhia"),
    ("member", "Membros"),
    ("partner", "Parceiros"),
    (
        "partner_payment_account",
        "Contas para pagamento dos parceiros",
    ),
    ("integration_key", "Chaves de integração"),
    ("product", "Produtos"),
    ("harvest", "Safras"),
    ("movement", "Movimentos"),
    ("stock_entry_exit", "Entradas e saídas de estoque"),
    ("stock_balance", "Saldos de estoque"),
    ("request_record", "Registros de requisições"),
    ("change_record", "Registros de alterações"),
    ("scale", "Balanças"),
    ("ticket", "Tickets"),
    ("participant_alias", "Participantes da balança"),
    ("product_alias", "Produtos da balança"),
    ("discount_alias", "Descontos da balança"),
    ("account", "Contas e caixa"),
    ("transaction", "Lançamentos"),
    ("title", "Contas a pagar e a receber"),
    (
        "title_without_salary",
        "Contas a pagar e a receber, sem os salários",
    ),
    ("salary", "Salário de cada pessoa"),
    ("settlement", "Baixas"),
    ("shared_account", "Conta de outra companhia"),
    ("shareholder_account", "Conta corrente de sócios"),
    ("contract", "Contratos"),
    ("fixation", "Fixações"),
    ("contract_link", "Ligações entre contratos"),
    ("purchase", "Compras de grão"),
    ("sale", "Vendas"),
    ("board_price", "Lousa"),
    ("price", "Preço"),
    ("freight", "Fretes"),
    ("withdrawal", "Retiradas"),
    ("input_purchase", "Compras de insumos"),
    ("input_receipt", "Receber insumos"),
    ("category", "Categorias"),
    ("finance_report", "Relatórios financeiros"),
    ("invoice", "Notas fiscais"),
    ("tax_rule", "Regras fiscais"),
    ("tax_profile", "Perfis fiscais de cliente"),
    ("partner_tax_profile", "Perfis fiscais dos parceiros"),
    ("product_tax", "Dados fiscais dos produtos"),
];

const ACTIONS: [&str; 4] = ["read", "create", "update", "delete"];

pub fn kind(kind: CompanyKind) -> &'static str {
    match kind {
        CompanyKind::Farm => "Fazenda",
        CompanyKind::GrainMerchant => "Cerealista",
    }
}

pub fn role(role: Role) -> &'static str {
    match role {
        Role::Owner => "Dono",
        Role::Restricted => "Restringido",
    }
}

pub fn partner_type(partner_type: PartnerType) -> &'static str {
    match partner_type {
        PartnerType::Customer => "Cliente",
        PartnerType::Producer => "Produtor",
        PartnerType::Carrier => "Transportadora",
        PartnerType::GrainMerchant => "Cerealista",
        PartnerType::Driver => "Motorista",
        PartnerType::Broker => "Corretor",
        PartnerType::Employee => "Funcionário",
        PartnerType::Supplier => "Fornecedor",
    }
}

pub fn payment_method(method: PaymentMethod) -> &'static str {
    match method {
        PaymentMethod::Pix => "PIX",
        PaymentMethod::BankAccount => "Conta bancária (TED)",
        PaymentMethod::Boleto => "Boleto",
        PaymentMethod::Check => "Cheque",
        PaymentMethod::Cash => "Dinheiro",
    }
}

pub fn pix_key_type(key_type: PixKeyType) -> &'static str {
    match key_type {
        PixKeyType::Document => "CPF ou CNPJ",
        PixKeyType::Phone => "Celular",
        PixKeyType::Email => "E-mail",
        PixKeyType::Random => "Aleatória",
    }
}

pub fn pix_key(key_type: PixKeyType, value: &str) -> String {
    match key_type {
        PixKeyType::Document => document(value),
        PixKeyType::Phone => phone(value),
        PixKeyType::Email | PixKeyType::Random => value.to_string(),
    }
}

pub fn account_kind(kind: BankAccountKind) -> &'static str {
    match kind {
        BankAccountKind::Checking => "Corrente",
        BankAccountKind::Savings => "Poupança",
    }
}

pub fn document(value: &str) -> String {
    let part = |range: std::ops::Range<usize>| value.get(range).unwrap_or_default();
    match (value.is_ascii(), value.len()) {
        (true, 11) => format!(
            "{}.{}.{}-{}",
            part(0..3),
            part(3..6),
            part(6..9),
            part(9..11)
        ),
        (true, 14) => format!(
            "{}.{}.{}/{}-{}",
            part(0..2),
            part(2..5),
            part(5..8),
            part(8..12),
            part(12..14)
        ),
        _ => value.to_string(),
    }
}

pub fn phone(value: &str) -> String {
    match value.strip_prefix("+55") {
        Some(national)
            if national.chars().all(|character| character.is_ascii_digit())
                && matches!(national.len(), 10 | 11) =>
        {
            let line = national.len() - 4;
            let part = |range: std::ops::Range<usize>| national.get(range).unwrap_or_default();
            format!(
                "({}) {}-{}",
                part(0..2),
                part(2..line),
                part(line..national.len())
            )
        }
        _ => value.to_string(),
    }
}

pub fn zip(value: &str) -> String {
    match (value.is_ascii(), value.len()) {
        (true, 8) => format!(
            "{}-{}",
            value.get(0..5).unwrap_or_default(),
            value.get(5..8).unwrap_or_default()
        ),
        _ => value.to_string(),
    }
}

pub fn permissions(role: Role, codes: &[String]) -> String {
    if role == Role::Owner {
        return "Todas".to_string();
    }
    if codes.is_empty() {
        return "Nenhuma".to_string();
    }

    let mut resources: BTreeMap<(usize, &str), Vec<(usize, &str)>> = BTreeMap::new();
    for code in codes {
        let (resource, action) = code.split_once(':').unwrap_or((code.as_str(), ""));
        let resource_rank = RESOURCES
            .iter()
            .position(|(known, _)| *known == resource)
            .unwrap_or(RESOURCES.len());
        let action_rank = ACTIONS
            .iter()
            .position(|known| *known == action)
            .unwrap_or(ACTIONS.len());
        resources
            .entry((resource_rank, resource))
            .or_default()
            .push((action_rank, action));
    }

    resources
        .into_iter()
        .map(|((_, resource), mut actions)| {
            actions.sort_unstable();
            let words: Vec<&str> = actions
                .into_iter()
                .filter(|(_, action)| !action.is_empty())
                .map(|(_, action)| action_word(resource, action))
                .collect();
            if words.is_empty() {
                resource_label(resource).to_string()
            } else {
                format!("{}: {}", resource_label(resource), words.join(", "))
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn resource_label(resource: &str) -> &str {
    RESOURCES
        .iter()
        .find(|(known, _)| *known == resource)
        .map_or(resource, |(_, label)| label)
}

fn action_word<'a>(resource: &str, action: &'a str) -> &'a str {
    match (resource, action) {
        ("integration_key", "delete") => "Revogar",
        (_, "read") => "Ver",
        (_, "create") => "Criar",
        (_, "update") => "Editar",
        (_, "delete") => "Remover",
        (_, "use") => "Usar",
        (_, "post") => "Lançar",
        (_, "negotiate") => "Negociar",
        _ => action,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn an_owner_has_every_permission() {
        assert_eq!(permissions(Role::Owner, &[]), "Todas");
    }

    #[test]
    fn a_restricted_member_without_permissions_has_none() {
        assert_eq!(permissions(Role::Restricted, &[]), "Nenhuma");
    }

    #[test]
    fn groups_the_actions_by_resource_in_the_order_of_the_matrix() {
        let summary = permissions(
            Role::Restricted,
            &codes(&[
                "ticket:read",
                "partner:create",
                "member:read",
                "partner:read",
                "integration_key:delete",
            ]),
        );

        assert_eq!(
            summary,
            "Membros: Ver; Parceiros: Ver, Criar; Chaves de integração: Revogar; Tickets: Ver"
        );
    }

    #[test]
    fn a_resource_or_action_without_a_label_shows_its_code_at_the_end() {
        let summary = permissions(
            Role::Restricted,
            &codes(&["livestock:read", "partner:approve", "partner:update"]),
        );

        assert_eq!(summary, "Parceiros: Editar, approve; livestock: Ver");
    }

    #[test]
    fn documents_are_written_with_the_mask_of_the_screens() {
        assert_eq!(document("52998224725"), "529.982.247-25");
        assert_eq!(document("01234567890"), "012.345.678-90");
        assert_eq!(document("11222333000181"), "11.222.333/0001-81");
        assert_eq!(document("12ABC34501DE35"), "12.ABC.345/01DE-35");
    }

    #[test]
    fn brazilian_phones_are_written_without_the_country_code() {
        assert_eq!(phone("+5514999999999"), "(14) 99999-9999");
        assert_eq!(phone("+551433332222"), "(14) 3333-2222");
    }

    #[test]
    fn a_phone_from_another_country_stays_as_stored() {
        assert_eq!(phone("+12025550123"), "+12025550123");
    }

    #[test]
    fn the_cep_is_written_with_its_dash() {
        assert_eq!(zip("01310100"), "01310-100");
    }

    #[test]
    fn the_payment_account_permissions_have_their_own_label() {
        assert_eq!(
            permissions(
                Role::Restricted,
                &codes(&[
                    "partner_payment_account:create",
                    "partner_payment_account:read",
                    "partner:read",
                ]),
            ),
            "Parceiros: Ver; Contas para pagamento dos parceiros: Ver, Criar"
        );
    }

    #[test]
    fn the_payment_account_words_users_read() {
        assert_eq!(
            [
                PaymentMethod::Pix,
                PaymentMethod::BankAccount,
                PaymentMethod::Boleto,
                PaymentMethod::Check,
                PaymentMethod::Cash,
            ]
            .map(payment_method),
            [
                "PIX",
                "Conta bancária (TED)",
                "Boleto",
                "Cheque",
                "Dinheiro"
            ]
        );
        assert_eq!(
            [
                PixKeyType::Document,
                PixKeyType::Phone,
                PixKeyType::Email,
                PixKeyType::Random,
            ]
            .map(pix_key_type),
            ["CPF ou CNPJ", "Celular", "E-mail", "Aleatória"]
        );
        assert_eq!(
            [BankAccountKind::Checking, BankAccountKind::Savings].map(account_kind),
            ["Corrente", "Poupança"]
        );
    }

    #[test]
    fn a_pix_key_is_written_as_the_screens_show_it() {
        assert_eq!(
            pix_key(PixKeyType::Document, "52998224725"),
            "529.982.247-25"
        );
        assert_eq!(
            pix_key(PixKeyType::Phone, "+5514999991111"),
            "(14) 99999-1111"
        );
        assert_eq!(
            pix_key(PixKeyType::Email, "joao@example.com"),
            "joao@example.com"
        );
        assert_eq!(
            pix_key(PixKeyType::Random, "7d9f0c3a-1b2c-4d5e-8f90-a1b2c3d4e5f6"),
            "7d9f0c3a-1b2c-4d5e-8f90-a1b2c3d4e5f6"
        );
    }

    #[test]
    fn the_shared_account_permission_reads_as_its_screen_label() {
        assert_eq!(
            permissions(
                Role::Restricted,
                &codes(&["shared_account:use", "settlement:create"])
            ),
            "Baixas: Criar; Conta de outra companhia: Usar"
        );
    }

    #[test]
    fn the_pay_permissions_read_in_words_after_the_bills() {
        assert_eq!(
            permissions(
                Role::Restricted,
                &codes(&[
                    "salary:read",
                    "settlement:read",
                    "title_without_salary:read"
                ])
            ),
            "Contas a pagar e a receber, sem os salários: Ver; Salário de cada pessoa: Ver; Baixas: Ver"
        );
    }

    #[test]
    fn the_shareholder_account_permissions_read_as_their_screen_labels() {
        assert_eq!(
            permissions(
                Role::Restricted,
                &codes(&["shareholder_account:post", "shareholder_account:read"])
            ),
            "Conta corrente de sócios: Ver, Lançar"
        );
    }

    #[test]
    fn the_price_permission_reads_in_words_after_the_lousa() {
        assert_eq!(
            permissions(
                Role::Restricted,
                &codes(&["price:negotiate", "freight:read", "board_price:read"])
            ),
            "Lousa: Ver; Preço: Negociar; Fretes: Ver"
        );
    }

    #[test]
    fn the_words_users_read() {
        assert_eq!(kind(CompanyKind::Farm), "Fazenda");
        assert_eq!(kind(CompanyKind::GrainMerchant), "Cerealista");
        assert_eq!(role(Role::Owner), "Dono");
        assert_eq!(role(Role::Restricted), "Restringido");
        assert_eq!(
            [
                PartnerType::Customer,
                PartnerType::Producer,
                PartnerType::Carrier,
                PartnerType::GrainMerchant,
                PartnerType::Driver,
                PartnerType::Broker,
                PartnerType::Employee,
                PartnerType::Supplier,
            ]
            .map(partner_type),
            [
                "Cliente",
                "Produtor",
                "Transportadora",
                "Cerealista",
                "Motorista",
                "Corretor",
                "Funcionário",
                "Fornecedor"
            ]
        );
    }
}
