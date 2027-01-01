use shared_kernel::value_objects::PartnerType;

use crate::enterprise::entities::ticket::{APPROVAL_REFUSED, AWAITING_APPROVAL};
use crate::enterprise::value_objects::deletion_reason::DeletionReasonCode;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::scale_review::{
    RemovalEventKind, RemovalOutcome, ScaleRemovalStatus,
};
use crate::enterprise::value_objects::stock_status::StockStatus;

pub fn direction(direction: Direction) -> &'static str {
    match direction {
        Direction::Inbound => "Entrada",
        Direction::Outbound => "Saída",
    }
}

/// The stock never refused a manual ticket held by its approval.
pub fn stock_status(status: StockStatus, rejection: Option<&str>) -> &'static str {
    match status {
        StockStatus::Rejected if rejection == Some(AWAITING_APPROVAL) => "Esperando aprovação",
        StockStatus::Rejected if rejection == Some(APPROVAL_REFUSED) => "Recusado na aprovação",
        StockStatus::Skipped => "Fora do estoque",
        StockStatus::AwaitingLinks => "Aguardando vínculo",
        StockStatus::Requested => "Aguardando o estoque",
        StockStatus::Posted => "No estoque",
        StockStatus::Rejected => "Recusado pelo estoque",
        StockStatus::ReversalRequested => "Desfazendo no estoque",
        StockStatus::Reverted => "Lançamento desfeito",
    }
}

pub fn scale_removal_status(status: ScaleRemovalStatus) -> &'static str {
    match status {
        ScaleRemovalStatus::Open => "Excluído na balança · aguardando",
        ScaleRemovalStatus::Reverting => "Excluído na balança · estorno em andamento",
        ScaleRemovalStatus::InReview => "Excluído na balança · para revisar",
        ScaleRemovalStatus::Excluded => "Excluído na balança",
        ScaleRemovalStatus::Kept => "Mantido no sistema",
        ScaleRemovalStatus::Returned => "Voltou na balança",
    }
}

pub fn removal_outcome(outcome: RemovalOutcome) -> &'static str {
    match outcome {
        RemovalOutcome::Pending => "Pendente",
        RemovalOutcome::ReversedBySystem => "Estoque estornado automaticamente",
        RemovalOutcome::ReversedInReview => "Estornado na revisão",
        RemovalOutcome::NotInStock => "Sem estoque a estornar",
        RemovalOutcome::AlreadyReversed => "Já estava estornado",
        RemovalOutcome::Kept => "Mantido no sistema",
        RemovalOutcome::Returned => "Voltou na balança",
        RemovalOutcome::ReturnedReposted => "Voltou na balança e foi relançado",
    }
}

pub fn deletion_reason(code: DeletionReasonCode) -> &'static str {
    match code {
        DeletionReasonCode::Duplicate => "Pesagem duplicada",
        DeletionReasonCode::WrongProducer => "Produtor errado",
        DeletionReasonCode::WrongProduct => "Produto errado",
        DeletionReasonCode::WrongWeightRedone => "Peso errado (refeito em outro ticket)",
        DeletionReasonCode::TruckCancelled => "Caminhão desistiu ou cancelou",
        DeletionReasonCode::Test => "Teste",
        DeletionReasonCode::Redone => "Refeito em outro ticket",
        DeletionReasonCode::Other => "Outro",
    }
}

pub fn removal_event(kind: RemovalEventKind) -> &'static str {
    match kind {
        RemovalEventKind::Detected => "Excluído na balança",
        RemovalEventKind::ToReview => "Enviado para revisão",
        RemovalEventKind::ReversalRequested => "Estorno pedido",
        RemovalEventKind::Reversed => "Estoque estornado",
        RemovalEventKind::Excluded => "Marcado como excluído na balança",
        RemovalEventKind::Kept => "Mantido no sistema",
        RemovalEventKind::Returned => "Voltou na balança",
        RemovalEventKind::Reposted => "Relançado no estoque",
        RemovalEventKind::ReasonSet => "Motivo informado",
        RemovalEventKind::ReasonChanged => "Motivo alterado",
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

pub fn correction_field(field: &str) -> &str {
    match field {
        "scale_code" => "Código do ticket",
        "direction" => "Sentido",
        "tare_weight_kg" => "Tara",
        "gross_weight_kg" => "Peso bruto",
        "first_weighing_at" => "1ª pesagem",
        "second_weighing_at" => "2ª pesagem",
        "tractor_plate" => "Placa do cavalo",
        "trailer_plates" => "Placas da carreta",
        "product" => "Produto",
        "participants.producer" => "Produtor",
        "participants.customer" => "Cliente",
        "participants.carrier" => "Transportadora",
        "participants.driver" => "Motorista",
        "participants.grain_merchant" => "Cerealista",
        "discounts" => "Descontos",
        "third_party" => "Pesagem avulsa",
        other => other,
    }
}

pub fn stock_rejection(code: &str) -> &str {
    match code {
        "insufficient_stock" => "Saldo insuficiente",
        "product_not_found" => "Produto não encontrado",
        "owner_not_found" => "Dono não encontrado",
        "harvest_not_found" => "Safra não encontrada",
        "invalid" => "Dados inválidos",
        "product_unit_not_kilogram" => "Produto não está em quilos",
        "movement_not_found" => "Movimento não encontrado",
        "possible_duplicate" => "Possível duplicado",
        "ticket_note_has_purchase" => "Nota com compra de insumos",
        "awaiting_approval" => "Esperando aprovação",
        "approval_refused" => "Recusado na aprovação",
        "application_required" => "Só sai por aplicação",
        "title_has_settlements" => "Conta com baixa",
        "sale_invoiced" => "Venda com nota fiscal",
        other => other,
    }
}

pub fn covered_by(kind: &str) -> &str {
    match kind {
        "movement" => "Saída digitada",
        "manual_ticket" => "Ticket manual",
        other => other,
    }
}

pub fn code_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "participant" => Some("Participante"),
        "product" => Some("Produto"),
        "discount" => Some("Desconto"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_each_direction_as_users_read_it() {
        assert_eq!(
            Direction::ALL
                .iter()
                .copied()
                .map(direction)
                .collect::<Vec<_>>(),
            ["Entrada", "Saída"]
        );
    }

    #[test]
    fn names_each_stock_status_by_the_situation_the_screens_show() {
        assert_eq!(
            StockStatus::ALL
                .iter()
                .copied()
                .map(|status| stock_status(status, None))
                .collect::<Vec<_>>(),
            [
                "Fora do estoque",
                "Aguardando vínculo",
                "Aguardando o estoque",
                "No estoque",
                "Recusado pelo estoque",
                "Desfazendo no estoque",
                "Lançamento desfeito",
            ]
        );
    }

    #[test]
    fn names_each_partner_type_as_users_read_it() {
        assert_eq!(
            PartnerType::ALL
                .iter()
                .copied()
                .map(partner_type)
                .collect::<Vec<_>>(),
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

    #[test]
    fn names_each_corrected_field_by_the_word_the_ticket_page_shows() {
        assert_eq!(
            [
                "scale_code",
                "direction",
                "tare_weight_kg",
                "gross_weight_kg",
                "first_weighing_at",
                "second_weighing_at",
                "tractor_plate",
                "trailer_plates",
                "product",
                "participants.producer",
                "participants.customer",
                "participants.carrier",
                "participants.driver",
                "participants.grain_merchant",
                "discounts",
                "third_party",
            ]
            .map(correction_field),
            [
                "Código do ticket",
                "Sentido",
                "Tara",
                "Peso bruto",
                "1ª pesagem",
                "2ª pesagem",
                "Placa do cavalo",
                "Placas da carreta",
                "Produto",
                "Produtor",
                "Cliente",
                "Transportadora",
                "Motorista",
                "Cerealista",
                "Descontos",
                "Pesagem avulsa",
            ]
        );
    }

    #[test]
    fn keeps_a_corrected_field_outside_the_registry_as_it_came() {
        assert_eq!(correction_field("harvest_id"), "harvest_id");
    }

    #[test]
    fn names_each_stock_refusal_in_short_words() {
        assert_eq!(
            [
                "insufficient_stock",
                "product_not_found",
                "owner_not_found",
                "harvest_not_found",
                "invalid",
                "product_unit_not_kilogram",
                "movement_not_found",
                "possible_duplicate",
                "awaiting_approval",
                "approval_refused",
                "application_required",
                "title_has_settlements",
                "sale_invoiced",
            ]
            .map(stock_rejection),
            [
                "Saldo insuficiente",
                "Produto não encontrado",
                "Dono não encontrado",
                "Safra não encontrada",
                "Dados inválidos",
                "Produto não está em quilos",
                "Movimento não encontrado",
                "Possível duplicado",
                "Esperando aprovação",
                "Recusado na aprovação",
                "Só sai por aplicação",
                "Conta com baixa",
                "Venda com nota fiscal",
            ]
        );
    }

    #[test]
    fn keeps_an_unknown_stock_refusal_as_it_came() {
        assert_eq!(stock_rejection("quota_exceeded"), "quota_exceeded");
    }

    #[test]
    fn names_each_kind_of_scale_code_and_refuses_an_unknown_one() {
        assert_eq!(
            ["participant", "product", "discount", "plate"].map(code_kind),
            [
                Some("Participante"),
                Some("Produto"),
                Some("Desconto"),
                None
            ]
        );
    }
}
