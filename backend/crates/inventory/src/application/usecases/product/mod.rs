pub mod get;
pub mod list;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::json;

use crate::enterprise::entities::product::Product;

fn product_json(product: &Product) -> serde_json::Value {
    json!({
        "id": product.id(),
        "company_id": product.company_id(),
        "name": product.name(),
        "category": product.category().category(),
        "subcategory": product.category().subcategory(),
        "unit": product.unit().as_str(),
        "package_grams": product.package_grams(),
        "created_at": product.created_at(),
        "deleted_at": product.deleted_at(),
    })
}

fn residue_mark_refusal() -> shared_kernel::UseCaseError {
    super::rule(
        "product_is_residue_product",
        "Este produto foi o resíduo da limpeza de um grão e parceiros ainda devem dele. Ele não pode ser apagado.",
    )
}

fn residue_product_refusal(grain_name: &str) -> shared_kernel::UseCaseError {
    super::rule(
        "product_is_residue_product",
        &format!(
            "Este produto é o resíduo da limpeza de {grain_name}. Tire-o da página Resíduo da limpeza antes de remover."
        ),
    )
}

const NAME_IN_USE: &str = "Já existe um produto com este nome nesta companhia.";

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{diesel, soybean};

    #[test]
    fn the_audited_product_has_its_category_sub_item_and_unit_as_stored() {
        let json = product_json(&diesel(Uuid::now_v7()));

        assert_eq!(json["category"], "fuel");
        assert_eq!(json["subcategory"], "diesel_s10");
        assert_eq!(json["unit"], "liter");
        assert!(json["deleted_at"].is_null());
        assert_eq!(
            product_json(&soybean(Uuid::now_v7()))["subcategory"],
            "soybean"
        );
    }
}
