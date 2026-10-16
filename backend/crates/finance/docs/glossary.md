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
