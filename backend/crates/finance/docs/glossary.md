# Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Conta bancária / caixa / cartão | `Account` (`AccountKind::Bank` / `Cash` / `Card`) |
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
| Data e hora da compra | `purchased_on` / `purchased_at` |
| Nota do produtor (já está aqui / ainda vai chegar / não tem) | `producer_note` (`with_note` / `note_to_come` / `without_note`) |
| Ligação entre contrato de compra e de venda | `ContractLink` |
| Coberto / descoberto / margem | computed from a contract's `ContractLink`s (see ContractLink in `docs/contracts.md`) |
| Compra de grão do produtor | `Purchase` |
| Venda (saída do estoque próprio) | `Sale` |
| Saca (60 kg) | sack |
| Lousa (o preço em vigor a partir de um momento) | `BoardPrice` |
| Retirada (o produtor tira o grão dele do armazém) | `Withdrawal` |
| Retirada da companhia (grão próprio que saiu sem comprador) | `CompanyWithdrawal` |
| Taxa de secagem e limpeza (cobrada por saca na retirada) | `drying_cleaning_fee_per_sack` |
| Acréscimo na compra para retirada (R$ 10,00 por saca) | `withdrawal_markup_per_sack` |
| Contrato de prestação de serviço (limpeza, secagem) | `ServiceContract` (`docs/service-contracts.md`) |
| Linha de serviço / tipo de serviço | `ServiceLine` / `ServiceType` (`Cleaning` / `Drying`) |
| Ticket vinculado ao contrato de serviço | `ServiceTicketLink` |
| Medição (fechamento de serviço) / estorno da medição | `ServiceStatement` / `reverse` |
| Base de cobrança: peso líquido / peso final | `BillingBasis::NetBeforeDiscounts` / `FinalAfterDiscounts` |
| Isenção da taxa de retirada (saldo: medido, retirado com isenção, restante) | Withdrawal fee waiver in `docs/service-contracts.md`; `WithdrawalWaiverAllocation` (a share per covering contract), `Withdrawal.waived_quantity` (isenta), `charged_quantity` (cobrada) (W1, 2026-12-01; the old "Isenta taxa de retirada" / "Isenta até" fields were dropped) |
| Cobrança pendente por isenção excedida (aprovar / dispensar com motivo / cancelada automaticamente) | `WaiverShortfallCharge` (`docs/service-contracts.md`) |
| Reabrir contrato (de serviço) | `ReopenServiceContractUseCase` |
| Não cobrar / não cobrado / estornar o não cobrar (o dono desiste de cobrar, com motivo) | a no-bank settlement of purpose `not_charged` (one company) or `intercompany_not_charged` (two companies), `POST /titles/{id}/not-charged` and `POST /intercompany-settlements` (ADR 0042 D1, D5 and amendment #140; `docs/titles-and-settlements.md`, Waiving a charge or debt, and `docs/intercompany-payments.md`). Not the service contract's "isenção" above |
| Perdoado pelo credor (a conta a pagar que o credor perdoou) | a no-bank settlement of purpose `creditor_forgave` on a payable (#140) |
| Compra de insumo (diesel, adubo, sementes, peças...) | `InputPurchase` |
| Nota do fornecedor | `invoice_number` (the nota itself is attached in `fiscal`) |
| Pedido de compra (de `procurement`) / despesa do pedido | `purchase_request_id` on an input purchase or a manual payable |
| Frete / CIF / FOB | `Freight` / `FreightTerms::Cif` / `FreightTerms::Fob` |
| Categoria (setor) | `Category` |
| Talhão da despesa (o talhão numa safra, um plantio de `farming`) | `planting_id` |
| Despesa / receita | `CategoryKind::Expense` / `Income` |
| Imposto retido (Funrural...) | `WithholdingTax` |
| Retido por padrão | `WithholdingTax.withheld_by_default` |
| Retenção na nota / na folha (o produtor contribui na venda ou na folha de pagamento) | `ProducerWithholding.withheld` true / false |
| Imposto retido numa compra | `PurchaseWithholding` |
| Imposto retido do mês (o DARF a pagar) | `MonthlyWithholding`, with its payable |
| Competência do imposto retido (o mês da emissão da nota do produtor) | `Purchase.competence`, `competence_source` |
| Origem da competência: nota fiscal no sistema / chave de acesso da nota anexada / data de emissão digitada na nota anexada / data da compra | `competence_source` `fiscal_invoice` / `access_key` / `document` / `purchased_on` |
| Mês pago (do imposto retido) | a month whose payable has any settlement |
| Competência pendente (a nota é de outro mês, já pago, ou aguarda o recálculo) | `Purchase.competence_pending`, `competence_pending_reason` |
| Recalcular competências (simulação, aplicar, forçar) | withholding competence recompute (dry run, apply, forced) |
| Total retido do mês | a `MonthlyWithholding`'s withheld total (its `Withheld` and `Reverted` amounts) |
| Pago a mais (no imposto do mês) | what was paid on a month's payable above its withheld total, after a forced move; derived, never stored; the payable keeps the amount paid |
| Dia de vencimento do imposto | `WithholdingTax.due_day` |
| Valor bruto / valor líquido (a pagar ao produtor) | `gross_value` / `net_value` |
| Corretor | `Brokerage.broker_id` (a partner, type `Broker`) |
| Corretagem (o corretor e a comissão de um contrato) | `Brokerage` |
| Comissão | `Commission` |
| Comissão por saca / percentual / valor fixo | `CommissionRate::PerSack` / `Percentage` / `Fixed` |
| Margem após comissão | `margin_after_commission_per_sack` / `margin_after_commission_total` |
| Padrão de classificação (do laudo) | `QualityStandard` (the company's, per product) / `Contract.quality_items` |
| Item do padrão (umidade, impurezas...) | `QualityItem` |
| Funcionário | a partner of type `Employee` (his employment record is in `staff`) |
| Pagamento a funcionário | `EmployeePayment`, with its payable |
| Tipo do pagamento (salário, diária, adiantamento/vale, hora extra, férias, 13º salário, rescisão, prêmio, outros) | `EmployeePaymentKind` |
| Diária / meia diária (o diarista recebe por dia trabalhado) | `EmployeePaymentKind::DailyWage`, with its days (`half_days`) |
| Mês de referência (competência) | `EmployeePayment.reference_month` |
| Posição da safra | the harvest position (`docs/harvest-position.md`), computed, never stored |
| Comprado / vendido / sem preço | `bought` / `sold` / `bought_unpriced`, `sold_unpriced` |
| Preço médio de compra / de venda | `average_purchase_price` / `average_sale_price` |
| Ganho por saca / resultado bruto da safra | `gain_per_sack` / `gross_result` |
| A entregar / a receber em contratos | `to_deliver` / `to_receive` |
| Descoberto da safra ("faltam X sc") / sem destino | `uncovered` above 0 / below 0 (a contract's own descoberto is in ContractLink) |
| Da casa / terceiros | `OwnerGroup::House` / `OwnerGroup::ThirdParty` |
| Sócio (o grão dele não é de terceiros) | `Settings.shareholder_ids` |
| Fechar safra / fechamento da safra | `HarvestClosing` |
| Fechamento em vigor / reaberto / reabrir | `status` `closed` / `reopened` / `reopen` (with `reopen_reason`) |
| Sobra já lançada (de um fechamento reaberto) | `carried_surplus_quantity` / `carried_surplus_value` |
| Sobra técnica (o grão que sai além do que o razão tinha) | a closing's `surplus_quantity`, recorded as an adjustment of the company's own stock |
| Capacidade de recebimento ("quantas sacas posso receber de terceiros") | the receiving capacity (`docs/receiving-capacity.md`), computed, never stored |
| Caixa / a receber / a pagar a produtores / grão de terceiros | `cash` / `receivable` / `producer_payables` / `third_party` |
| Folga (entre o prazo do comprador e o do produtor) | `slack_days` |
| Dia útil | Monday to Friday, except the national holidays (see Terms in `docs/receiving-capacity.md`) |
| Extrato / linha do extrato | `BankStatement` / `StatementLine` (names proposed, `docs/period-close.md`) |
| Conciliação / conciliado / desfazer conciliação | `StatementMatch` / a matched line / unmatch |
| No extrato, falta no sistema / no sistema, falta no extrato | a line with no match / a live transaction of the month with no match |
| Conta sem extrato / com extrato | the account's statement setting (caixa, cartão, contas virtuais) |
| Saldo contado | the balance the owner types to close an account without a statement |
| Conta fechada no mês / reabrir a conta | `AccountPeriodClose` / reopen (with a reason) |
| Mês fechado no financeiro / reabrir mês / fechar mês | `MonthClose` / month reopen / month close again; not the time sheet's "mês fechado" (`staff`) |
| Alterado após o fechamento | the mark a SEFAZ cancellation leaves on a closed month |
