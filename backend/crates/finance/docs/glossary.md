# Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Conta bancária / caixa | `Account` (`AccountKind::Bank` / `Cash`) |
| Lançamento na conta | `Transaction` |
| Transferência entre contas | `transfer`: two transactions with origin `Transfer` and the same `transfer_id` |
| Conta a pagar / a receber | `Title` (`TitleKind::Payable` / `Receivable`) |
| Parcela | `Installment` |
| Baixa / estorno da baixa | `Settlement` / `remove` a settlement |
| Juros e multa / desconto | `interest` / `discount` |
| Contrato de compra / de venda | `Contract` (`ContractKind::Purchase` / `Sale`) |
| Safra do contrato | `Contract.harvest_id` |
| Número do contrato (ex.: 004/2026) | `Contract.number` |
| Preço fixo / a fixar | `Pricing::Fixed` / `Pricing::ToBeFixed` |
| Modalidade de pagamento: a prazo / por fixação / sobre rodas | `PaymentModality::Term` / `OnFixation` / `OnDelivery` |
| Fixação | a `Purchase` of a `ToBeFixed` purchase contract; a `Fixation` of a `ToBeFixed` sale contract |
| Preço da lousa / adicional | `board_price` / `premium` |
| Ligação entre contrato de compra e de venda | `ContractLink` |
| Coberto / descoberto / margem | computed from a contract's `ContractLink`s (see ContractLink in `docs/contracts.md`) |
| Compra de grão do produtor | `Purchase` |
| Venda (saída do estoque próprio) | `Sale` |
| Saca (60 kg) | sack |
| Lousa (o preço em vigor a partir de um momento) | `BoardPrice` |
| Retirada (o produtor tira o grão dele do armazém) | `Withdrawal` |
| Taxa de secagem e limpeza (cobrada por saca na retirada) | `drying_cleaning_fee_per_sack` |
| Acréscimo na compra para retirada (R$ 10,00 por saca) | `withdrawal_markup_per_sack` |
| Compra de insumo (diesel, adubo, sementes, peças...) | `InputPurchase` |
| Nota do fornecedor | `invoice_number` (the nota itself is attached in `fiscal`) |
| Frete / CIF / FOB | `Freight` / `FreightTerms::Cif` / `FreightTerms::Fob` |
| Categoria (setor) | `Category` |
| Despesa / receita | `CategoryKind::Expense` / `Income` |
| Imposto retido (Funrural...) | `WithholdingTax` |
| Retido por padrão | `WithholdingTax.withheld_by_default` |
| Retenção na nota / na folha (o produtor contribui na venda ou na folha de pagamento) | `ProducerWithholding.withheld` true / false |
| Imposto retido numa compra | `PurchaseWithholding` |
| Imposto retido do mês (o DARF a pagar) | `MonthlyWithholding`, with its payable |
| Dia de vencimento do imposto | `WithholdingTax.due_day` |
| Valor bruto / valor líquido (a pagar ao produtor) | `gross_value` / `net_value` |
| Corretor | `Brokerage.broker_id` (a partner, type `Broker`) |
| Corretagem (o corretor e a comissão de um contrato) | `Brokerage` |
| Comissão | `Commission` |
| Comissão por saca / percentual / valor fixo | `CommissionRate::PerSack` / `Percentage` / `Fixed` |
| Margem após comissão | `margin_after_commission_per_sack` / `margin_after_commission_total` |
| Padrão de classificação (do laudo) | `QualityStandard` (the company's, per product) / `Contract.quality_items` |
| Item do padrão (umidade, impurezas...) | `QualityItem` |
