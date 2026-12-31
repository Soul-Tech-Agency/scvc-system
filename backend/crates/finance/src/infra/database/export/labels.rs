use std::borrow::Cow;

use shared_kernel::value_objects::MovementKind;

use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::broker_debit::{BrokerDebitCause, BrokerDebitEventKind};
use crate::enterprise::value_objects::broker_leftover::BrokerLeftover;
use crate::enterprise::value_objects::card_kind::CardKind;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOriginKind;
use crate::enterprise::value_objects::commission_rate::CommissionRateKind;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::company_withdrawal_status::CompanyWithdrawalStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;
use crate::enterprise::value_objects::fee_exemption::FeeExemption;
use crate::enterprise::value_objects::freight_method::FreightMethod;
use crate::enterprise::value_objects::freight_terms::FreightTerms;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::owner_group::OwnerGroup;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::quality_limit::{QualityLimitKind, QualityUnit};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOriginKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;
use crate::enterprise::value_objects::withdrawal_purpose::WithdrawalPurpose;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

const CANCELED: &str = "Cancelada";
const UNDONE: &str = "Desfeita";
const PRICED: &str = "Precificada";
const REGISTERED: &str = "Registrada";

pub fn account_kind(kind: AccountKind) -> &'static str {
    match kind {
        AccountKind::Bank => "Banco",
        AccountKind::Cash => "Caixa",
        AccountKind::Card => "Cartão",
    }
}

pub fn card_kind(kind: CardKind) -> &'static str {
    match kind {
        CardKind::Debit => "Débito",
        CardKind::Credit => "Crédito",
    }
}

pub fn direction(direction: CashDirection) -> &'static str {
    match direction {
        CashDirection::In => "Entrada",
        CashDirection::Out => "Saída",
    }
}

/// What enters an account from another company's payment is its refund.
pub fn transaction_origin(origin: TransactionOrigin, direction: CashDirection) -> &'static str {
    match origin {
        TransactionOrigin::Intercompany(_) if direction == CashDirection::In => {
            "Reembolso entre companhias"
        }
        TransactionOrigin::Manual(_) => "Manual",
        TransactionOrigin::Settlement(_) => "Baixa",
        TransactionOrigin::Transfer(_) => "Transferência",
        TransactionOrigin::Intercompany(_) => "Pagamento com conta de outra companhia",
        TransactionOrigin::CardBill(_) => "Pagamento de fatura",
        TransactionOrigin::CardRefund(_) => "Reembolso no cartão",
        TransactionOrigin::CreditReturn(_) => "Devolução a cliente",
    }
}

pub fn category_kind(kind: CategoryKind) -> &'static str {
    match kind {
        CategoryKind::Expense => "Despesa",
        CategoryKind::Income => "Receita",
    }
}

pub fn title_kind(kind: TitleKind) -> &'static str {
    match kind {
        TitleKind::Payable => "A pagar",
        TitleKind::Receivable => "A receber",
    }
}

pub fn title_origin(origin: TitleOriginKind) -> &'static str {
    match origin {
        TitleOriginKind::Manual => "Manual",
        TitleOriginKind::Purchase => "Compra de grão",
        TitleOriginKind::Sale => "Venda",
        TitleOriginKind::Fixation => "Fixação",
        TitleOriginKind::Withdrawal => "Retirada",
        TitleOriginKind::Freight => "Frete",
        TitleOriginKind::InputPurchase => "Compra de insumos",
        TitleOriginKind::Brokerage => "Corretagem",
        TitleOriginKind::MonthlyWithholding => "Imposto retido no mês",
        TitleOriginKind::EmployeePayment => "Pagamento a funcionário",
        TitleOriginKind::IntercompanyReceivable => "Acerto entre companhias (a receber)",
        TitleOriginKind::IntercompanyPayable => "Acerto entre companhias (a pagar)",
        TitleOriginKind::IntercompanyRefundReceivable => "Reembolso entre companhias (a receber)",
        TitleOriginKind::IntercompanyRefundPayable => "Reembolso entre companhias (a pagar)",
        TitleOriginKind::ServiceStatement => "Medição de contrato de serviço",
        TitleOriginKind::WaiverShortfallCharge => "Cobrança de isenção excedida",
        TitleOriginKind::ContractShortfall => "Diferença de contrato",
        TitleOriginKind::SaleAllocation => "Alocação de venda",
        TitleOriginKind::BrokerDebit => "Débito do corretor",
    }
}

pub fn withholding_status(status: WithholdingStatus) -> &'static str {
    match status {
        WithholdingStatus::Withheld => "Retida",
        WithholdingStatus::Canceled => CANCELED,
        WithholdingStatus::Reverted => "Revertida",
    }
}

pub fn commission_rate_kind(kind: CommissionRateKind) -> &'static str {
    match kind {
        CommissionRateKind::PerSack => "Por saca",
        CommissionRateKind::Percentage => "Percentual",
        CommissionRateKind::Fixed => "Valor fixo",
    }
}

pub fn broker_debit_event(kind: BrokerDebitEventKind) -> &'static str {
    match kind {
        BrokerDebitEventKind::Reduced => "Reduzido",
        BrokerDebitEventKind::Canceled => "Cancelado",
        BrokerDebitEventKind::Confirmed => "Confirmado",
        BrokerDebitEventKind::Declined => "Recusado",
        BrokerDebitEventKind::ToCheck => "A conferir",
        BrokerDebitEventKind::Checked => "Conferido",
        BrokerDebitEventKind::Reopened => "Recusa desfeita",
    }
}

pub fn broker_debit_cause(cause: BrokerDebitCause) -> &'static str {
    match cause {
        BrokerDebitCause::PaymentUndone => "Pagamento ao corretor estornado",
        BrokerDebitCause::LoadBack => "A entrega voltou",
    }
}

pub fn broker_leftover(leftover: BrokerLeftover) -> &'static str {
    match leftover {
        BrokerLeftover::Dropped => "Não pago",
        BrokerLeftover::Passed => "Passado ao novo corretor",
    }
}

pub fn commission_origin(origin: CommissionOriginKind) -> &'static str {
    match origin {
        CommissionOriginKind::Purchase => "Compra",
        CommissionOriginKind::Sale => "Venda",
        CommissionOriginKind::Fixed => "Valor fixo do contrato",
        CommissionOriginKind::SaleAllocation => "Alocação de venda",
    }
}

pub fn commission_status(status: CommissionStatus) -> &'static str {
    match status {
        CommissionStatus::Pending => "Aguardando preço",
        CommissionStatus::Earned => "Ganha",
        CommissionStatus::Canceled => CANCELED,
        CommissionStatus::Reverted => "Revertida",
        CommissionStatus::Reversed => "Estornada",
    }
}
pub fn quality_limit_kind(kind: QualityLimitKind) -> &'static str {
    match kind {
        QualityLimitKind::Maximum => "Máximo",
        QualityLimitKind::YesNo => "Sim/não",
        QualityLimitKind::Text => "Texto",
    }
}

pub fn quality_unit(unit: QualityUnit) -> &'static str {
    match unit {
        QualityUnit::Percent => "%",
        QualityUnit::Celsius => "°C",
        QualityUnit::Units => "unidades",
    }
}

pub fn contract_kind(kind: ContractKind) -> &'static str {
    match kind {
        ContractKind::Purchase => "Compra",
        ContractKind::Sale => "Venda",
    }
}

pub fn pricing(pricing: Pricing) -> &'static str {
    match pricing {
        Pricing::Fixed(_) => "Preço fixo",
        Pricing::ToBeFixed => "A fixar",
        Pricing::BoardPrice => "Lousa do dia",
    }
}

pub fn contract_measure(agreed_value: Option<i64>) -> &'static str {
    match agreed_value {
        Some(_) => "Valor em reais",
        None => "Quantidade de sacas",
    }
}

/// How the loads of a contract by value are priced: its purchases a fixar take the lousa.
pub fn load_price(pricing: Pricing) -> &'static str {
    match pricing {
        Pricing::Fixed(_) => "Preço fixo",
        Pricing::ToBeFixed | Pricing::BoardPrice => "Lousa do dia",
    }
}

pub fn payment_modality(modality: PaymentModality) -> &'static str {
    match modality {
        PaymentModality::Term => "A prazo",
        PaymentModality::OnFixation => "Por fixação",
        PaymentModality::OnDelivery => "Sobre rodas",
    }
}

pub fn purchase_status(status: CommercialStatus) -> &'static str {
    match status {
        CommercialStatus::Pending => "Sem preço",
        CommercialStatus::Priced => PRICED,
        CommercialStatus::Canceled => CANCELED,
        CommercialStatus::Reverted => UNDONE,
    }
}

pub fn producer_note(note: ProducerNote) -> &'static str {
    match note {
        ProducerNote::WithNote => "Com nota",
        ProducerNote::NoteToCome => "Nota ainda vai chegar",
        ProducerNote::WithoutNote => "Sem nota",
    }
}

pub fn sale_status(status: CommercialStatus) -> &'static str {
    match status {
        CommercialStatus::Pending => "Pendente",
        CommercialStatus::Priced => PRICED,
        CommercialStatus::Canceled => CANCELED,
        CommercialStatus::Reverted => UNDONE,
    }
}

/// A farm's withdrawal has no fee.
pub fn withdrawal_status(status: CommercialStatus, farm: bool) -> &'static str {
    match status {
        CommercialStatus::Pending | CommercialStatus::Priced if farm => REGISTERED,
        CommercialStatus::Canceled if farm => CANCELED,
        CommercialStatus::Pending => "Sem taxa",
        CommercialStatus::Priced => "Taxa definida",
        CommercialStatus::Canceled => "Não cobrada",
        CommercialStatus::Reverted => UNDONE,
    }
}

pub fn company_withdrawal_status(status: CompanyWithdrawalStatus) -> &'static str {
    match status {
        CompanyWithdrawalStatus::Waiting => "Sem motivo",
        CompanyWithdrawalStatus::Answered => "Com motivo",
        CompanyWithdrawalStatus::Sold => "Virou venda",
        CompanyWithdrawalStatus::Undone => UNDONE,
    }
}

pub fn withdrawal_purpose(purpose: WithdrawalPurpose) -> &'static str {
    match purpose {
        WithdrawalPurpose::OwnUse => "Uso próprio",
        WithdrawalPurpose::Donation => "Doação",
        WithdrawalPurpose::Sample => "Amostra",
        WithdrawalPurpose::Other => "Outro",
    }
}

pub fn fee_exemption(exemption: FeeExemption) -> &'static str {
    match exemption {
        FeeExemption::Shareholder => "Sócio",
    }
}

pub fn input_purchase_status(status: InputPurchaseStatus) -> &'static str {
    match status {
        InputPurchaseStatus::Registered => REGISTERED,
        InputPurchaseStatus::Canceled => CANCELED,
        InputPurchaseStatus::Reverted => UNDONE,
    }
}

pub fn employee_payment_kind(kind: EmployeePaymentKind) -> &'static str {
    match kind {
        EmployeePaymentKind::Salary => "Salário",
        EmployeePaymentKind::DailyWage => "Diária",
        EmployeePaymentKind::Advance => "Adiantamento (vale)",
        EmployeePaymentKind::Overtime => "Hora extra",
        EmployeePaymentKind::Vacation => "Férias",
        EmployeePaymentKind::ThirteenthSalary => "13º salário",
        EmployeePaymentKind::Termination => "Rescisão",
        EmployeePaymentKind::Bonus => "Prêmio",
        EmployeePaymentKind::Other => "Outros",
    }
}

pub fn employee_payment_status(status: EmployeePaymentStatus) -> &'static str {
    match status {
        EmployeePaymentStatus::Registered => "Registrado",
        EmployeePaymentStatus::Canceled => "Cancelado",
    }
}

pub fn movement_kind(kind: MovementKind) -> &'static str {
    match kind {
        MovementKind::Entry => "Entrada",
        MovementKind::Exit => "Saída",
        MovementKind::Transfer => "Transferência",
        MovementKind::Adjustment => "Ajuste",
        MovementKind::Loss => "Perda",
        MovementKind::Reversal => "Estorno",
    }
}

pub fn freight_terms(terms: FreightTerms) -> &'static str {
    match terms {
        FreightTerms::Cif => "CIF",
        FreightTerms::Fob => "FOB",
    }
}

pub fn freight_method(method: FreightMethod) -> &'static str {
    match method {
        FreightMethod::PerKm => "Por km",
        FreightMethod::PerTon => "Por tonelada",
        FreightMethod::PerHour => "Por hora",
        FreightMethod::Fixed => "Valor fixo",
    }
}

pub fn surplus_status(status: &str) -> Option<&'static str> {
    match status {
        "requested" => Some("Aguardando o estoque"),
        "recorded" => Some("Lançada no estoque"),
        "rejected" => Some("Recusada pelo estoque"),
        _ => None,
    }
}

pub fn owner_group(group: OwnerGroup) -> &'static str {
    match group {
        OwnerGroup::House => "Da casa",
        OwnerGroup::ThirdParty => "Terceiros",
    }
}

pub fn rejection(code: &str) -> Cow<'static, str> {
    Cow::Borrowed(match code {
        "insufficient_stock" => "O produtor não tinha mais essa quantidade no estoque.",
        "product_not_found" => "O produto não existe mais no estoque.",
        "owner_not_found" => "O produtor não existe mais no sistema.",
        "harvest_not_found" => "A safra não existe mais, ou não é a do produto.",
        "invalid" => "A quantidade da compra é inválida.",
        other => return Cow::Owned(format!("O estoque recusou a compra. Código: {other}")),
    })
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn words<T: Copy>(all: &[T], label: fn(T) -> &'static str) -> Vec<&'static str> {
        all.iter().copied().map(label).collect()
    }

    #[test]
    fn names_the_accounts_directions_and_categories_as_the_screens_do() {
        assert_eq!(
            words(AccountKind::ALL, account_kind),
            ["Banco", "Caixa", "Cartão"]
        );
        assert_eq!(words(CashDirection::ALL, direction), ["Entrada", "Saída"]);
        assert_eq!(
            words(CategoryKind::ALL, category_kind),
            ["Despesa", "Receita"]
        );
    }

    #[test]
    fn names_each_transaction_origin_as_the_statement_does() {
        let id = Uuid::now_v7();
        assert_eq!(
            [
                TransactionOrigin::Manual(id),
                TransactionOrigin::Settlement(id),
                TransactionOrigin::Transfer(id),
            ]
            .map(|origin| transaction_origin(origin, CashDirection::Out)),
            ["Manual", "Baixa", "Transferência"]
        );
        assert_eq!(
            [CashDirection::Out, CashDirection::In].map(|direction| transaction_origin(
                TransactionOrigin::Intercompany(id),
                direction
            )),
            [
                "Pagamento com conta de outra companhia",
                "Reembolso entre companhias"
            ]
        );
    }

    #[test]
    fn names_each_title_kind_and_origin_as_users_read_them() {
        assert_eq!(words(TitleKind::ALL, title_kind), ["A pagar", "A receber"]);
        assert_eq!(
            words(TitleOriginKind::ALL, title_origin),
            [
                "Manual",
                "Compra de grão",
                "Venda",
                "Fixação",
                "Retirada",
                "Frete",
                "Compra de insumos",
                "Corretagem",
                "Imposto retido no mês",
                "Pagamento a funcionário",
                "Acerto entre companhias (a receber)",
                "Acerto entre companhias (a pagar)",
                "Reembolso entre companhias (a receber)",
                "Reembolso entre companhias (a pagar)",
                "Medição de contrato de serviço",
                "Cobrança de isenção excedida",
                "Diferença de contrato",
                "Alocação de venda",
                "Débito do corretor",
            ]
        );
    }

    #[test]
    fn names_each_withholding_status_as_the_list_does() {
        assert_eq!(
            words(WithholdingStatus::ALL, withholding_status),
            ["Retida", "Cancelada", "Revertida"]
        );
    }

    #[test]
    fn names_the_commissions_as_their_list_does() {
        assert_eq!(
            words(BrokerLeftover::ALL, broker_leftover),
            ["Não pago", "Passado ao novo corretor"]
        );
        assert_eq!(
            words(CommissionRateKind::ALL, commission_rate_kind),
            ["Por saca", "Percentual", "Valor fixo"]
        );
        assert_eq!(
            words(CommissionOriginKind::ALL, commission_origin),
            [
                "Compra",
                "Venda",
                "Valor fixo do contrato",
                "Alocação de venda"
            ]
        );
        assert_eq!(
            words(CommissionStatus::ALL, commission_status),
            [
                "Aguardando preço",
                "Ganha",
                "Cancelada",
                "Revertida",
                "Estornada"
            ]
        );
    }

    #[test]
    fn names_the_terms_of_a_contract_as_its_form_does() {
        assert_eq!(words(ContractKind::ALL, contract_kind), ["Compra", "Venda"]);
        assert_eq!(
            [
                Pricing::Fixed(6_000),
                Pricing::ToBeFixed,
                Pricing::BoardPrice
            ]
            .map(pricing),
            ["Preço fixo", "A fixar", "Lousa do dia"]
        );
        assert_eq!(
            words(PaymentModality::ALL, payment_modality),
            ["A prazo", "Por fixação", "Sobre rodas"]
        );
    }

    #[test]
    fn names_the_status_of_each_operation_with_its_own_words() {
        assert_eq!(
            words(CommercialStatus::ALL, purchase_status),
            ["Sem preço", "Precificada", "Cancelada", "Desfeita"]
        );
        assert_eq!(
            words(CommercialStatus::ALL, sale_status),
            ["Pendente", "Precificada", "Cancelada", "Desfeita"]
        );
        assert_eq!(
            words(CommercialStatus::ALL, |status| withdrawal_status(
                status, false
            )),
            ["Sem taxa", "Taxa definida", "Não cobrada", "Desfeita"]
        );
        assert_eq!(
            words(CommercialStatus::ALL, |status| withdrawal_status(
                status, true
            )),
            ["Registrada", "Registrada", "Cancelada", "Desfeita"]
        );
        assert_eq!(
            words(InputPurchaseStatus::ALL, input_purchase_status),
            ["Registrada", "Cancelada", "Desfeita"]
        );
        assert_eq!(
            words(CompanyWithdrawalStatus::ALL, company_withdrawal_status),
            ["Sem motivo", "Com motivo", "Virou venda", "Desfeita"]
        );
        assert_eq!(
            words(WithdrawalPurpose::ALL, withdrawal_purpose),
            ["Uso próprio", "Doação", "Amostra", "Outro"]
        );
    }

    #[test]
    fn names_each_movement_kind_as_the_stock_does() {
        assert_eq!(
            words(MovementKind::ALL, movement_kind),
            [
                "Entrada",
                "Saída",
                "Transferência",
                "Ajuste",
                "Perda",
                "Estorno"
            ]
        );
    }

    #[test]
    fn names_the_freight_terms_and_methods_as_its_form_does() {
        assert_eq!(words(FreightTerms::ALL, freight_terms), ["CIF", "FOB"]);
        assert_eq!(
            words(FreightMethod::ALL, freight_method),
            ["Por km", "Por tonelada", "Por hora", "Valor fixo"]
        );
    }

    #[test]
    fn explains_each_refusal_of_the_stock_and_keeps_an_unknown_code() {
        assert_eq!(
            [
                "insufficient_stock",
                "product_not_found",
                "owner_not_found",
                "harvest_not_found",
                "invalid",
                "stock_closed",
            ]
            .map(rejection),
            [
                "O produtor não tinha mais essa quantidade no estoque.",
                "O produto não existe mais no estoque.",
                "O produtor não existe mais no sistema.",
                "A safra não existe mais, ou não é a do produto.",
                "A quantidade da compra é inválida.",
                "O estoque recusou a compra. Código: stock_closed",
            ]
        );
    }
}
