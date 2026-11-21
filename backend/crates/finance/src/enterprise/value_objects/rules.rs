use shared_kernel::DomainError;

macro_rules! rules {
    ($($name:ident => $code:literal, $message:literal;)+) => {
        $(
            pub(crate) fn $name() -> DomainError {
                DomainError::rule($code, $message)
            }
        )+
    };
}

rules! {
    category_kind_mismatch => "category_kind_mismatch", "A categoria não é do tipo certo (despesa ou receita).";
    account_has_balance => "account_has_balance", "A conta ainda tem saldo.";
    account_has_transactions => "account_has_transactions", "A conta tem lançamentos e não pode ser apagada.";
    account_locked_by_transactions => "account_has_transactions", "A conta já tem lançamentos: o tipo, o saldo de abertura e a data de abertura não podem mudar.";
    transaction_before_opening => "transaction_before_opening", "A data é anterior à abertura da conta.";
    transaction_from_settlement => "transaction_from_settlement", "Este lançamento veio de uma baixa: estorne a baixa.";
    title_total_fixed => "title_total_fixed", "O total deste título vem da operação e não pode mudar.";
    title_generated => "title_generated", "Este título foi gerado por uma operação e não pode ser excluído.";
    title_has_settlements => "title_has_settlements", "O título já tem baixas. Estorne-as antes.";
    settlement_exceeds_installment => "settlement_exceeds_installment", "O valor passa do que a parcela ainda deve.";
    settlement_total_not_positive => "settlement_total_not_positive", "O valor da baixa, com juros e desconto, precisa ser maior que zero.";
    purchase_not_pending => "purchase_not_pending", "Só é possível alterar uma compra pendente.";
    sale_not_pending => "sale_not_pending", "Só é possível alterar uma venda pendente.";
    withdrawal_not_open => "withdrawal_not_open", "Esta retirada foi cancelada ou desfeita e não pode mudar.";
    installments_total_mismatch => "installments_total_mismatch", "A soma das parcelas é diferente do valor total.";
    product_is_grain => "product_is_grain", "Compras de insumo não aceitam produtos da categoria Grãos.";
    product_not_grain => "product_not_grain", "Este produto não é da categoria Grãos.";
    harvest_crop_mismatch => "harvest_crop_mismatch", "A safra não é da cultura do produto.";
    board_price_not_in_effect => "board_price_not_in_effect", "Esta lousa não estava em vigor nessa data.";
    board_price_in_use => "board_price_in_use", "Esta lousa já foi usada em compras ou vendas.";
    system_category => "system_category", "Categorias do sistema não podem ser excluídas.";
    category_in_use => "category_in_use", "A categoria está em uso.";
    insufficient_stock => "insufficient_stock", "Saldo insuficiente.";
    account_name_in_use => "name_in_use", "Já existe uma conta com este nome.";
    category_name_in_use => "name_in_use", "Já existe uma categoria com este nome.";
}

pub(crate) fn board_price_missing(product: &str) -> DomainError {
    DomainError::rule(
        "board_price_missing",
        format!("Não há lousa de {product} em vigor nesse momento."),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(error: DomainError) -> &'static str {
        match error {
            DomainError::Rule { code, .. } => code,
            DomainError::Invalid { field, .. } => field,
        }
    }

    #[test]
    fn rules_carry_their_codes() {
        assert_eq!(code(account_name_in_use()), "name_in_use");
        assert_eq!(
            code(account_locked_by_transactions()),
            "account_has_transactions"
        );
        assert_eq!(code(title_has_settlements()), "title_has_settlements");
        assert_eq!(
            board_price_missing("Milho").to_string(),
            "Não há lousa de Milho em vigor nesse momento."
        );
    }
}
