pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod register;
pub(crate) mod remove;

use crate::enterprise::entities::Title;

pub(crate) fn description(title: &Title, installment_number: i16) -> String {
    format!(
        "Baixa da parcela {installment_number} de {}",
        title.description()
    )
}
