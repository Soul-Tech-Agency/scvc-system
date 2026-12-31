use chrono::NaiveDate;
use shared_kernel::value_objects::MovementKind;
use sqlx::PgPool;
use uuid::Uuid;

use super::testing::migrate;
use crate::application::repositories::traits::document_repository::IdempotencyCaller;
use crate::enterprise::entities::contract_attachment::ContractFileType;
use crate::enterprise::entities::credit_card::RefundOrigin;
use crate::enterprise::entities::document::{FieldSource, SignatureStatus};
use crate::enterprise::entities::intercompany_settlement::PairKind;
use crate::enterprise::entities::settlement::SettlementKind;
use crate::enterprise::entities::withholding_notice::WithholdingChange;
use crate::enterprise::statement::close_check::ComparedSource;
use crate::enterprise::statement::month_close::MonthCloseCause;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::allocation::EndReason;
use crate::enterprise::value_objects::billing_basis::BillingBasis;
use crate::enterprise::value_objects::broker_debit::{BrokerDebitCause, BrokerDebitEventKind};
use crate::enterprise::value_objects::broker_leftover::BrokerLeftover;
use crate::enterprise::value_objects::card_entry_kind::CardEntryKind;
use crate::enterprise::value_objects::card_kind::CardKind;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOriginKind;
use crate::enterprise::value_objects::commission_rate::CommissionRateKind;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::company_withdrawal_status::CompanyWithdrawalStatus;
use crate::enterprise::value_objects::competence::{CompetenceSource, PendingReason};
use crate::enterprise::value_objects::contract_attachment_kind::ContractAttachmentKind;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_shortfall::ShortfallDebtor;
use crate::enterprise::value_objects::doc_type::{DocType, TargetKind};
use crate::enterprise::value_objects::document_media::DocumentMedia;
use crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::employee_payment_origin_kind::EmployeePaymentOriginKind;
use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;
use crate::enterprise::value_objects::fee_exemption::FeeExemption;
use crate::enterprise::value_objects::freight_method::FreightMethod;
use crate::enterprise::value_objects::freight_terms::FreightTerms;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::owner_group::OwnerGroup;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::quality_limit::{QualityLimitKind, QualityUnit};
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::service_pricing::ServicePricingKind;
use crate::enterprise::value_objects::service_statement_status::ServiceStatementStatus;
use crate::enterprise::value_objects::service_type::ServiceType;
use crate::enterprise::value_objects::statement_mode::StatementMode;
use crate::enterprise::value_objects::surplus_status::SurplusStatus;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOriginKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;
use crate::enterprise::value_objects::waiver_shortfall::{
    LevelingCause, ShortfallChargeStatus, ShortfallOrigin,
};
use crate::enterprise::value_objects::withdrawal_purpose::WithdrawalPurpose;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;
use crate::enterprise::value_objects::withholding_reason::WithholdingReason;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

include!("../../../../shared_kernel/testing/stored_values.rs");

#[sqlx::test(migrations = false)]
async fn every_value_the_code_writes_passes_its_check(pool: PgPool) {
    migrate(&pool).await;
    let mut stored = StoredValues::new(pool);
    stored
        .column(
            "finance.account_close_settings.statement_mode",
            all!(StatementMode),
        )
        .await;
    stored
        .column("finance.accounts.kind", all!(AccountKind))
        .await;
    stored
        .column(
            "finance.broker_debit_events.kind",
            all!(BrokerDebitEventKind),
        )
        .await;
    stored
        .column("finance.broker_debit_events.cause", all!(BrokerDebitCause))
        .await;
    stored
        .column("finance.brokerages.leftover", all!(BrokerLeftover))
        .await;
    stored
        .column("finance.brokerages.rate_kind", all!(CommissionRateKind))
        .await;
    stored
        .column("finance.card_entries.kind", all!(CardEntryKind))
        .await;
    stored.column("finance.cards.kind", all!(CardKind)).await;
    stored
        .column("finance.categories.kind", all!(CategoryKind))
        .await;
    stored
        .column("finance.categories.system_key", all!(SystemCategory))
        .await;
    stored
        .column("finance.commissions.origin", all!(CommissionOriginKind))
        .await;
    stored
        .column("finance.commissions.rate_kind", all!(CommissionRateKind))
        .await;
    stored
        .column("finance.commissions.status", all!(CommissionStatus))
        .await;
    stored
        .column(
            "finance.contract_quality_items.limit_kind",
            all!(QualityLimitKind),
        )
        .await;
    stored
        .column("finance.contract_quality_items.unit", all!(QualityUnit))
        .await;
    stored
        .column(
            "finance.quality_standard_items.limit_kind",
            all!(QualityLimitKind),
        )
        .await;
    stored
        .column("finance.quality_standard_items.unit", all!(QualityUnit))
        .await;
    stored
        .column("finance.contracts.kind", all!(ContractKind))
        .await;
    stored
        .column("finance.contracts.payment_modality", all!(PaymentModality))
        .await;
    stored
        .column("finance.documents.doc_type", all!(DocType))
        .await;
    stored
        .column("finance.document_links.target", all!(TargetKind))
        .await;
    stored
        .column("finance.employee_payments.kind", all!(EmployeePaymentKind))
        .await;
    stored
        .column(
            "finance.employee_payments.origin",
            all!(EmployeePaymentOriginKind),
        )
        .await;
    stored
        .column(
            "finance.employee_payments.status",
            all!(EmployeePaymentStatus),
        )
        .await;
    stored
        .column("finance.freight_payments.method", all!(FreightMethod))
        .await;
    stored
        .column("finance.freights.terms", all!(FreightTerms))
        .await;
    stored
        .column(
            "finance.harvest_closing_owners.owner_group",
            all!(OwnerGroup),
        )
        .await;
    stored
        .column(
            "finance.harvest_closing_products.surplus_status",
            all!(SurplusStatus),
        )
        .await;
    stored
        .column("finance.input_purchases.status", all!(InputPurchaseStatus))
        .await;
    stored
        .column("finance.offsets.purpose", all!(OffsetPurpose))
        .await;
    stored
        .column(
            "finance.purchase_withholdings.status",
            all!(WithholdingStatus),
        )
        .await;
    stored
        .column(
            "finance.purchases.competence_pending_reason",
            all!(PendingReason),
        )
        .await;
    stored
        .column(
            "finance.purchases.competence_source",
            all!(CompetenceSource),
        )
        .await;
    stored
        .column("finance.purchases.producer_note", all!(ProducerNote))
        .await;
    stored
        .column("finance.purchases.status", all!(CommercialStatus))
        .await;
    stored
        .column("finance.sales.status", all!(CommercialStatus))
        .await;
    stored
        .column("finance.withdrawals.status", all!(CommercialStatus))
        .await;
    stored
        .column(
            "finance.company_withdrawals.status",
            all!(CompanyWithdrawalStatus),
        )
        .await;
    stored
        .column(
            "finance.company_withdrawals.purpose",
            all!(WithdrawalPurpose),
        )
        .await;
    stored
        .column("finance.sale_allocations.end_reason", all!(EndReason))
        .await;
    stored
        .column(
            "finance.withdrawal_waiver_allocations.end_reason",
            all!(EndReason),
        )
        .await;
    stored
        .column(
            "finance.service_contracts.billing_basis",
            all!(BillingBasis),
        )
        .await;
    stored
        .column("finance.service_lines.pricing", all!(ServicePricingKind))
        .await;
    stored
        .column(
            "finance.service_statement_items.pricing",
            all!(ServicePricingKind),
        )
        .await;
    stored
        .column("finance.service_lines.service_type", all!(ServiceType))
        .await;
    stored
        .column(
            "finance.service_statement_items.service_type",
            all!(ServiceType),
        )
        .await;
    stored
        .column(
            "finance.service_statements.status",
            all!(ServiceStatementStatus),
        )
        .await;
    stored.column("finance.titles.kind", all!(TitleKind)).await;
    stored
        .column("finance.titles.origin", all!(TitleOriginKind))
        .await;
    stored
        .column("finance.transactions.direction", all!(CashDirection))
        .await;
    stored
        .column(
            "finance.waiver_shortfall_charge_reductions.cause",
            all!(LevelingCause),
        )
        .await;
    stored
        .column(
            "finance.waiver_shortfall_charges.cancel_cause",
            all!(LevelingCause),
        )
        .await;
    stored
        .column(
            "finance.waiver_shortfall_charges.origin",
            all!(ShortfallOrigin),
        )
        .await;
    stored
        .column(
            "finance.waiver_shortfall_charges.status",
            all!(ShortfallChargeStatus),
        )
        .await;
    stored
        .column("finance.withdrawals.fee_exemption", all!(FeeExemption))
        .await;
    stored
        .column(
            "finance.withholding_taxes.due_day_adjustment",
            all!(DueDayAdjustment),
        )
        .await;
    stored
        .column(
            "finance.account_period_closes.compared_source",
            variants!(ComparedSource: Ledger, Typed, Counted, Bill).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "finance.month_closes.close_cause",
            variants!(MonthCloseCause: LastAccount, Manual).map(|value| value.as_str()),
        )
        .await;
    let id = Uuid::nil();
    stored
        .column(
            "finance.transactions.origin",
            variants!(TransactionOrigin: Manual(id), Settlement(id), Transfer(id), Intercompany(id), CardBill(id), CardRefund(id), CreditReturn(id)).map(|value| value.as_str()),
        )
        .await;
    stored
        .mentions(
            "finance.settlements",
            "settlements_kind_check",
            variants!(
                SettlementKind: Payment { account_id: id },
                Offset { offset_id: id },
                Intercompany { payment_id: id },
            )
            .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "finance.contracts.pricing",
            variants!(Pricing: Fixed(1), ToBeFixed, BoardPrice).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "finance.expense_refunds.origin",
            variants!(RefundOrigin: Settlement(id), Transaction(id), Category(id))
                .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "finance.intercompany_settlements.kind",
            variants!(PairKind: NotCharged, Payment).map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "finance.document_idempotency.caller_kind",
            variants!(IdempotencyCaller: User(id), Integration(id)).map(|value| value.kind()),
        )
        .await;
    stored
        .column(
            "finance.write_idempotency.caller_kind",
            variants!(IdempotencyCaller: User(id), Integration(id)).map(|value| value.kind()),
        )
        .await;
    stored
        .column(
            "finance.document_boletos.source",
            variants!(FieldSource: Manual, Xml, DigitableLine, Extracted)
                .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "finance.document_invoices.source",
            variants!(FieldSource: Manual, Xml, DigitableLine, Extracted)
                .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "finance.document_payment_proofs.source",
            variants!(FieldSource: Manual, Xml, DigitableLine, Extracted)
                .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "finance.document_receipts.source",
            variants!(FieldSource: Manual, Xml, DigitableLine, Extracted)
                .map(|value| value.as_str()),
        )
        .await;
    stored
        .column(
            "finance.document_invoices.signature",
            variants!(SignatureStatus: Valid, ValidLegacyChain, ValidUnchained, Invalid, Absent)
                .map(|value| value.as_str()),
        )
        .await;
    for media in variants!(DocumentMedia: Jpeg, Png, Pdf, Xml) {
        stored
            .column("finance.document_versions.media", [media.as_str()])
            .await;
        stored
            .row(
                "finance.document_versions.content_type",
                [media.mime()],
                &[("media", Some(media.as_str()))],
            )
            .await;
    }
    for table in [
        "contract_attachments",
        "partner_contract_attachments",
        "service_contract_attachments",
    ] {
        for file in variants!(ContractFileType: Pdf, Jpeg, Png, Webp) {
            let kind: ContractAttachmentKind = file.kind();
            stored
                .row(
                    &format!("finance.{table}.content_type"),
                    [file.mime()],
                    &[("kind", Some(kind.as_str()))],
                )
                .await;
        }
    }
    for target in TargetKind::ALL {
        let types = DocType::ALL
            .iter()
            .filter(|doc_type| doc_type.goes_on(*target));
        stored
            .row(
                "finance.document_links.doc_type",
                types.map(|doc_type| doc_type.as_str()),
                &[("target", Some(target.as_str()))],
            )
            .await;
    }
    let proofs = DocType::ALL
        .iter()
        .filter(|doc_type| matches!(doc_type, DocType::Comprovante | DocType::Recibo));
    stored
        .column(
            "finance.document_payment_proofs.doc_type",
            proofs.map(|doc_type| doc_type.as_str()),
        )
        .await;
    let service = PaymentModality::ALL
        .iter()
        .filter(|modality| match modality {
            PaymentModality::Term | PaymentModality::OnDelivery => true,
            PaymentModality::OnFixation => false,
        });
    stored
        .column(
            "finance.service_contracts.payment_modality",
            service.map(|modality| modality.as_str()),
        )
        .await;
    let sold = variants!(MovementKind: Entry, Exit, Transfer, Adjustment, Loss, Reversal)
        .into_iter()
        .filter(|kind| match kind {
            MovementKind::Exit | MovementKind::Transfer => true,
            MovementKind::Entry
            | MovementKind::Adjustment
            | MovementKind::Loss
            | MovementKind::Reversal => false,
        });
    stored
        .column(
            "finance.sales.movement_kind",
            sold.map(|kind| kind.as_str()),
        )
        .await;
    stored
        .row(
            "finance.contracts.shortfall_owed_by",
            all!(ShortfallDebtor),
            &[("kind", Some("sale"))],
        )
        .await;
    let offsets = ReversalReason::ALL.iter().filter(|reason| match reason {
        ReversalReason::TicketReversed
        | ReversalReason::AllocationEnded
        | ReversalReason::SaleCanceled
        | ReversalReason::BuyerChanged
        | ReversalReason::RemainderRepriced
        | ReversalReason::FixationReleased
        | ReversalReason::PurchaseUndone
        | ReversalReason::PurchaseRejected
        | ReversalReason::InputPurchaseUndone
        | ReversalReason::WithdrawalUndone
        | ReversalReason::WithdrawalCanceled
        | ReversalReason::FreightUndone
        | ReversalReason::StatementReversed
        | ReversalReason::ContractReopened
        | ReversalReason::WithholdingLeftMonth => true,
        ReversalReason::NotCharged => false,
    });
    stored
        .row(
            "finance.offsets.reason_code",
            offsets.map(|reason| reason.as_str()),
            &[("purpose", Some("reversal"))],
        )
        .await;
    let commissions = ReversalReason::ALL.iter().filter(|reason| match reason {
        ReversalReason::TicketReversed
        | ReversalReason::AllocationEnded
        | ReversalReason::SaleCanceled
        | ReversalReason::BuyerChanged
        | ReversalReason::FixationReleased
        | ReversalReason::NotCharged => true,
        ReversalReason::RemainderRepriced
        | ReversalReason::PurchaseUndone
        | ReversalReason::PurchaseRejected
        | ReversalReason::InputPurchaseUndone
        | ReversalReason::WithdrawalUndone
        | ReversalReason::WithdrawalCanceled
        | ReversalReason::FreightUndone
        | ReversalReason::StatementReversed
        | ReversalReason::ContractReopened
        | ReversalReason::WithholdingLeftMonth => false,
    });
    stored
        .row(
            "finance.commission_reversals.reason_code",
            commissions.map(|reason| reason.as_str()),
            &[("reason", Some("x"))],
        )
        .await;
    let reason = WithholdingReason::parse("reason", "motivo do teste").unwrap();
    let rate = WithholdingRate::new(1).unwrap();
    let day = NaiveDate::default();
    let notices = variants!(
        WithholdingChange: TaxRemoved {
            purchase_id: id,
            reason: reason.clone()
        },
        RateChanged {
            reason: reason.clone(),
            previous: rate,
            rate
        },
        MonthMoved {
            purchase_id: id,
            previous: day,
            month: day
        },
        TaxStopped {
            reason: reason.clone()
        },
        ProducerStopped {
            producer_id: id,
            reason: reason.clone()
        },
    );
    stored
        .column(
            "finance.withholding_notices.kind",
            notices.iter().map(|notice| notice.kind()),
        )
        .await;
    stored
        .column(
            "finance.titles.created_by_kind",
            ["user", "assistant", "system", "integration"],
        )
        .await;
    stored
        .column(
            "finance.account_period_closes.reopen_cause",
            ["account", "earlier_account"],
        )
        .await;
    stored
        .column(
            "finance.month_closes.reopen_cause",
            ["account_reopen", "month_reopen"],
        )
        .await;
    stored
        .column("finance.bank_statements.format", ["ofx"])
        .await;
    stored
        .column("finance.month_close_marks.kind", ["sefaz_cancellation"])
        .await;
    stored.assert();
}
