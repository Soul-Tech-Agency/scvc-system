# Screen index and how to write a screen spec (sections 12 and 13)

## 12. Screen index

Foundation (backlog #0). Specs in `screens/<module>/`.

| Screen | Route | Spec |
|---|---|---|
| Entrar | `/entrar` | `screens/auth/sign-in.md` |
| Confirmar o código | `/confirmar` | `screens/auth/confirm.md` |
| Criar conta | `/cadastro` | `screens/party/sign-up.md` |
| Escolher a companhia | `/companhias` | `screens/party/company-picker.md` |
| Criar companhia | `/companhias/nova` | `screens/party/company-create.md` |
| Dados da companhia | `/companhia` | `screens/party/company-settings.md` |
| Vínculos entre companhias (fazenda ↔ cerealista; a section of Dados da companhia) | `/companhia` | `screens/party/company-links.md` |
| Membros | `/membros` | `screens/party/members.md` |
| Adicionar ou editar membro | `/membros/novo`, `/membros/{id}` | `screens/party/member-form.md` |
| Parceiros | `/parceiros` | `screens/party/partners.md` |
| Cadastrar ou editar parceiro | `/parceiros/novo`, `/parceiros/{id}` | `screens/party/partner-form.md` |
| Parceiro com cadastro incompleto (delta #79: form, list, banner, picker, home card, NF-e refusals) | `/parceiros/novo`, `/parceiros/{id}`, `/parceiros`, `/` | `screens/party/partner-incomplete.md` |
| Meu perfil | `/perfil` | `screens/party/profile.md` |
| Minhas sessões | `/perfil/sessoes` | `screens/auth/sessions.md` |
| Chaves de integração | `/chaves-de-integracao` | `screens/auth/integration-keys.md` |
| Criar ou editar chave | `/chaves-de-integracao/nova`, `/chaves-de-integracao/{id}` | `screens/auth/integration-key-form.md` |
| Conectar o assistente (consentimento OAuth, Bare) | `/conectar-assistente` | `screens/auth/assistant-consent.md` |
| Assistentes conectados | `/assistentes` | `screens/auth/assistant-connections.md` |
| Assistente de IA (seção de Dados da companhia) | `/companhia` | `screens/party/company-assistant.md` |

Contact change, audit, and stock (backlog #2, #4, #5):

| Screen | Route | Spec |
|---|---|---|
| Alterar e-mail ou celular (a dialog opened from Meu perfil) | none (`/perfil`) | `screens/party/contact-change.md` |
| Registro de alterações | `/auditoria/alteracoes` | `screens/audit/change-records.md` |
| Uma alteração | `/auditoria/alteracoes/{id}` | `screens/audit/change-record.md` |
| Registro de requisições | `/auditoria/requisicoes` | `screens/audit/request-records.md` |
| Uma requisição | `/auditoria/requisicoes/{id}` | `screens/audit/request-record.md` |
| Saldos | `/estoque/saldos` | `screens/inventory/stock-balances.md` |
| Movimentos | `/estoque/movimentos` | `screens/inventory/movements.md` |
| Registrar movimento | `/estoque/movimentos/novo` | `screens/inventory/movement-form.md` |
| Um movimento (com o estorno) | `/estoque/movimentos/{id}` | `screens/inventory/movement.md` |
| Saídas na cerealista (farm) | `/estoque/saidas-na-cerealista` | `screens/inventory/farm-exits.md` |
| Produtos | `/estoque/produtos` | `screens/inventory/products.md` |
| Cadastrar ou editar produto | `/estoque/produtos/novo`, `/estoque/produtos/{id}` | `screens/inventory/product-form.md` |
| Safras | `/estoque/safras` | `screens/inventory/harvests.md` |
| Cadastrar ou editar safra | `/estoque/safras/nova`, `/estoque/safras/{id}` | `screens/inventory/harvest-form.md` |
| Custos da safra | `/estoque/safras/{id}/custos` | `screens/inventory/harvest-costs.md` |
| Saídas antigas e a safra (the owner of a grain merchant) | `/estoque/safras/saidas-antigas` | `screens/inventory/old-exits.md` |
| Resíduo da limpeza | `/estoque/residuo-da-limpeza` | `screens/inventory/residue-settings.md` |
| Movimento do resíduo (the report below that form) | `/estoque/residuo-da-limpeza` | `screens/inventory/residue-report.md` |
| Dívidas de grão: what changes when quirera is owed ("Doação", "Cobrar") | `/estoque/dividas-de-grao` | `screens/inventory/residue-debt-money.md` |

The scale (backlog #6, #7, #8), grain merchants only:

| Screen | Route | Spec |
|---|---|---|
| Tickets | `/balanca/tickets` | `screens/weighing/tickets.md` |
| Um ticket (com o relançamento, o desfazer e a remoção) | `/balanca/tickets/{id}` | `screens/weighing/ticket.md` |
| Desfazer uma entrada já usada | `/balanca/tickets/{id}/desfazer` | `screens/weighing/undo-used-entry.md` |
| Cargas recusadas pelo estoque | `/balanca/tickets/recusados` | `screens/weighing/refused-loads.md` |
| "Não lançar" (dialogs, the mark, the waiting ticket, the filter) | `/balanca/tickets`, `/balanca/tickets/{id}` | `screens/weighing/ticket-do-not-post.md` |
| Corrigir ticket | `/balanca/tickets/{id}/corrigir` | `screens/weighing/ticket-correction.md` |
| Marcar ou desmarcar pesagem avulsa (a dialog opened from the list and the detail) | none | `screens/weighing/third-party-dialog.md` |
| Vincular código (a dialog opened from the code lists and the ticket) | none | `screens/weighing/link-alias-dialog.md` |
| Participantes da balança | `/balanca/codigos/participantes` | `screens/weighing/participant-aliases.md` |
| Produtos da balança | `/balanca/codigos/produtos` | `screens/weighing/product-aliases.md` |
| Descontos da balança | `/balanca/codigos/descontos` | `screens/weighing/discount-aliases.md` |
| Balança: para revisar (the queue of tickets deleted or changed at the scale, with the decisions) | `/balanca/revisao` (`?aba=exclusoes\|alteracoes`, `balanca`, `mostrar=revisar\|sem-motivo`, `busca`, `pagina`) | `screens/weighing/scale-review.md` |
| Motivo da exclusão (a dialog and a group of fields; no route) | none | `screens/weighing/scale-removal-reason.md` |
| Avisos da balança e dos tickets (four notices in the bell of the header and the counter of "Para revisar"; no route) | none | `screens/weighing/scale-review-banner.md` |
| O que a balança fez com o ticket (the scale block, the redo link, the history, "Transporte"; the marks and the filter "Na balança" of the list) | `/balanca/tickets/{id}`, `/balanca/tickets` (`balanca_status`) | `screens/weighing/ticket-scale-status.md` |
| Tickets em andamento (a block at the top of the tickets list; no route) | none | `screens/weighing/tickets-in-progress.md` |
| Estorno automático (removed, user 2026-12-29) | none | `screens/weighing/scale-auto-reversal.md` |
| Balanças | `/balanca/balancas` | `screens/weighing/scales.md` |
| Cadastrar ou editar balança | `/balanca/balancas/nova`, `/balanca/balancas/{id}` | `screens/weighing/scale-form.md` |
| Baixar o programa da balança (a dialog opened from the scales list; no route) | none | `screens/weighing/scale-program-download.md` |

The weighing specs use the module's real routes, parameters, bodies, and error codes, read from its `utoipa` annotations and DTOs (`backend/crates/weighing/src/infra/http/`) and from `backend/crates/weighing/CLAUDE.md` and its `docs/` files (Routes, Errors), with the operation ids `weighing_<entity>_<usecase>`. The module is in `backend/openapi.json` now, and `src/lib/api/schema.ts` is generated from it. The responses carry names as flat fields (`scale_name`, `product_name`, `partner_name`, `user_name`), not nested objects (Q24).

Finance and contracts (backlog #9 and #10), both company kinds. The finance specs use the module's real routes, parameters, bodies, and error codes, read from its `utoipa` annotations and DTOs (`backend/crates/finance/src/infra/http/`) and from `backend/crates/finance/CLAUDE.md` and its `docs/` files (Routes, Errors), with the operation ids `finance_<entity>_<usecase>`. The module is in `backend/openapi.json` now, and `src/lib/api/schema.ts` is generated from it. The responses carry names as flat fields (`partner_name`, `product_name`, `title_id`, ...), not nested objects (Q34). Grain trade (group Comercial):

| Screen | Route | Spec |
|---|---|---|
| Contratos | `/comercial/contratos` | `screens/finance/contracts.md` |
| Um contrato (entregas, fixações, ligações e margem) | `/comercial/contratos/{id}` | `screens/finance/contract.md` |
| Cadastrar ou editar contrato | `/comercial/contratos/novo`, `/comercial/contratos/{id}/editar` | `screens/finance/contract-form.md` |
| Contrato por valor (form, page, list, purchase, sale, totals, farm position, print) | the routes of those screens | `screens/finance/contract-by-value.md` |
| Troca por insumos no contrato de venda, e "Compensado na troca" nas contas (changes to the contract form and page, the conta, and the input purchase) | `/comercial/contratos/…`, `/financeiro/{tipo}/{id}` | `screens/finance/contract-barter.md` |
| Registrar fixação (a dialog opened from a sale contract) | none | `screens/finance/fixation-dialog.md` |
| Ligar contratos (a dialog opened from a contract) | none | `screens/finance/contract-link-dialog.md` |
| Totais dos contratos (block of the list: sale, purchase, and situation per safra and product; farm: sale only; #70 slice 1) | `/comercial/contratos` | `screens/finance/contracts-totals.md` |
| Card "Contratos: compra e venda" on the Dashboard (what is still to deliver and receive per safra and product; #70 slice 2) | `/` | `screens/finance/contracts-totals-home-card.md` |
| Vias assinadas do contrato (section of the contract, mark and filter of the list, "Dashboard" page with the counter, menu entry Dashboard in group Geral; #68 slice 6) | `/comercial/contratos/{id}`, `/comercial/contratos?assinado=nao`, `/` | `screens/finance/contract-signed-copies.md` |
| Remover um contrato digitado por engano, "Situação: Removidos" and "Trazer de volta" (#162) | `/comercial/contratos`, `/comercial/contratos/{id}` | `screens/finance/contract-by-mistake.md` |
| Adiantamentos do contrato (block of the contract with "Registrar adiantamento" and "Estornar", mark of the list, hint of the lançamentos; slice 3 built, registering switched off) | `/comercial/contratos/{id}`, `/comercial/contratos`, `/financeiro/lancamentos` | `screens/finance/contract-advances.md` |
| Lousa (with the dialog to post a price) | `/comercial/lousa` | `screens/finance/board-prices.md` |
| Compras de grão (the first tab of Compras, with the tab "Pedidos de compra") | `/comercial/compras` | `screens/finance/purchases.md` |
| Registrar compra (also a fixação of a purchase contract) | `/comercial/compras/nova` | `screens/finance/purchase-form.md` |
| Uma compra (with "Definir preço") | `/comercial/compras/{id}` | `screens/finance/purchase.md` |
| Prazo padrão da compra e da venda sem contrato (the field "Vencimento" of the purchase form and of the two price dialogs, the split page, a "Venda" in the stock's movement form, and the section "Prazos de pagamento"; FIN-02) | the routes of those screens | `screens/finance/default-term.md` |
| Vendas | `/comercial/vendas` | `screens/finance/sales.md` |
| Uma venda (with "Definir comprador e preço" and "Cancelar venda") | `/comercial/vendas/{id}` | `screens/finance/sale.md` |
| Retiradas da companhia (the second tab of Vendas: company grain that left without a sale, its reason and its cost; #156 slice 2) | `/comercial/vendas/retiradas` | `screens/finance/company-withdrawals.md` |
| Dividir a venda entre contratos (the split editor; and "Dividir ticket", a dialog opened from a sale contract; #121) | `/comercial/vendas/{id}/dividir` (`?contrato=&voltar=contrato` from a contract) | `screens/finance/sale-split.md` |
| Retiradas | `/comercial/retiradas` | `screens/finance/withdrawals.md` |
| Uma retirada (with "Definir taxa" and "Não cobrar") | `/comercial/retiradas/{id}` | `screens/finance/withdrawal.md` |
| Contratos de sócios (a sócio's sale of his own grain; never in "Contratos"; #75) | `/comercial/contratos-de-socios` | `screens/finance/partner-contracts.md` |
| Cadastrar ou editar contrato de sócio (with the seller's balance as advice) | `/comercial/contratos-de-socios/novo`, `/comercial/contratos-de-socios/{id}/editar` | `screens/finance/partner-contract-form.md` |
| Um contrato de sócio (progress, loads, "Notas do sócio") | `/comercial/contratos-de-socios/{id}` | `screens/finance/partner-contract.md` |
| Ligar uma carga a um contrato de sócio (dialog and lines on the withdrawal, the withdrawals list and the outbound ticket) | none | `screens/finance/partner-contract-link.md` |
| Contratos de prestação de serviço (the second tab of "Contratos": cleaning and drying billed to a client; never in "Compra e venda"; #84, provisional) | `/comercial/contratos/servico` | `screens/finance/service-contracts.md` |
| Cadastrar ou editar contrato de serviço (steps; the lines editor; the waiver is a line of text since W1) | `/comercial/contratos/servico/novo`, `/comercial/contratos/servico/{id}/editar` | `screens/finance/service-contract-form.md` |
| Um contrato de serviço (linked tickets, statements, signed copies, close) | `/comercial/contratos/servico/{id}` | `screens/finance/service-contract.md` |
| Sugerir tickets (choose the client's tickets to link) | `/comercial/contratos/servico/{id}/sugerir-tickets` | `screens/finance/service-contract-ticket-suggestions.md` |
| Gerar medição (choose, preview, confirm) | `/comercial/contratos/servico/{id}/medicoes/nova` | `screens/finance/service-statement-form.md` |
| Uma medição (and its estorno) | `/comercial/contratos/servico/{id}/medicoes/{medicao}` | `screens/finance/service-statement.md` |
| Contratos de serviço: every error text, the provisional register, the API additions the screens need | none | `screens/finance/service-contract-messages.md` |
| Retiradas de sócios sem taxa (the sentence in Settings, the sócio badges, the filter and the worklist "Sócios com taxa", the withdrawal's block and fee note; #123) | `/financeiro/configuracoes#socios`, `/comercial/retiradas` | `screens/finance/shareholder-withdrawal-exemption.md` |
| Isenção da taxa de secagem e limpeza por sacas medidas (the balance block and the shortfall charges on a service contract, approve and dismiss, the unlink warning, the withdrawal's waived and charged sacas; #84 W1) | `/comercial/contratos/servico/{id}#isencao`, `#cobrancas` | `screens/finance/service-contract-waiver.md` |

Money (group Financeiro). `{tipo}` is `contas-a-pagar` or `contas-a-receber`:

| Screen | Route | Spec |
|---|---|---|
| Contas a pagar, Contas a receber | `/financeiro/{tipo}` | `screens/finance/titles.md` |
| Uma conta (parcelas e baixas) | `/financeiro/{tipo}/{id}` | `screens/finance/title.md` |
| Registrar ou editar conta | `/financeiro/{tipo}/nova`, `/financeiro/{tipo}/{id}/editar` | `screens/finance/title-form.md` |
| Dar baixa e estornar a baixa (dialogs opened from the lists and the conta) | none | `screens/finance/settlement-dialog.md` |
| Estornar e lançar de novo (dialogs opened from the conta's Baixas) | none | `screens/finance/settlement-edit-dialog.md` |
| Anexar pelo assistente (the page of the assistant's link: contas, baixas, via assinada) | `/anexar` | `screens/finance/assistant-attach.md` |
| Documentos das contas (section of the conta, attach dialog, comprovante on the baixa, markers and 3 filters in the lists; payroll restriction) | none (section of `title.md`, dialogs, `titles.md`) | `screens/finance/document-attachments.md` |
| Não cobrar uma conta (dialog with preview, "Não cobrado" section, selo, filter, estorno with reason; #140 N1) | none (changes the conta's page and the lists) | `screens/finance/not-charged-dialog.md` |
| Não cobrar entre companhias (dialog with both sides, estorno in both; #140 N2) | none (changes the conta's page and the lists of an inter-company conta) | `screens/finance/not-charged-pair.md` |
| Baixar o acerto nas duas companhias (dialog, estorno in both, list of differing balances; SOC-22) | none (changes the conta's page and "Contas entre companhias") | `screens/finance/settle-both-sides.md` |
| Contas e caixa | `/financeiro/contas` | `screens/finance/accounts.md` |
| Cadastrar ou editar conta bancária, caixa ou cartão | `/financeiro/contas/nova`, `/financeiro/contas/{id}` | `screens/finance/account-form.md` |
| Contas removidas (lista e restaurar) | `/financeiro/contas/removidas` | `screens/finance/removed-accounts.md` |
| Cadastrar, editar ou remover cartão (#146) | `/financeiro/contas/cartoes/novo`, `/financeiro/contas/cartoes/{id}` | `screens/finance/cards.md` |
| Ver as faturas do cartão e uma fatura (#146) | `/financeiro/contas/cartoes/{id}/faturas`, `/financeiro/contas-a-pagar/faturas/{id}` | `screens/finance/card-bills.md` |
| Registrar uma conta paga por outra pessoa e ver os cartões de outras pessoas | a dialog of `/financeiro/contas-a-pagar/{id}` and a section of `/financeiro/contas` | `screens/finance/paid-by-other.md` |
| Conferir os cartões antes de converter (só leitura, #146) | `/financeiro/contas/conferir-cartoes` | `screens/finance/card-conversion-preview.md` |
| Contas entre companhias (vínculo e contas oferecidas, #78) | `/financeiro/contas/entre-companhias` | `screens/finance/shared-accounts.md` |
| Pagar com a conta de outra companhia (picker, aviso, rótulos, estorno nos dois lados, permissão; #78) | none (changes the settlement dialog, the conta, the lists and the extrato) | `screens/finance/intercompany-payment.md` |
| Pagar com o cartão de crédito de outra companhia, reembolsar e estornar (#146) | none (changes the settlement dialog, the conta, the card's bill and the extrato) | `screens/finance/intercompany-card.md` |
| Lançamentos | `/financeiro/lancamentos` | `screens/finance/transactions.md` |
| Receber uma compra de insumos, estornar um recebimento, e as telas sem valores de quem só recebe | none (changes `/financeiro/compras-de-insumos` and `/{id}`) | `screens/finance/input-purchase-receive.md` |
| Previsão do caixa (FIN-S4) | `/financeiro/previsao` | `screens/finance/cash-forecast.md` |
| Fechamento: lista dos meses (#129) | `/financeiro/fechamento` | `screens/finance/period-close-months.md` |
| Fechamento de um mês (contas, trava, histórico) | `/financeiro/fechamento/{aaaa-mm}` | `screens/finance/period-close-month.md` |
| Conciliação de uma conta num mês (extrato OFX, listas, fechar) | `/financeiro/fechamento/{aaaa-mm}/{conta_id}` | `screens/finance/reconciliation.md` |
| Fechamento: diálogos (enviar extrato, fechar e reabrir conta e mês, configurar) | none | `screens/finance/period-close-dialogs.md` |
| Travas do fechamento nas outras telas | none | `screens/finance/period-lock.md` |
| Novo lançamento (entrada, saída, transferência) | `/financeiro/lancamentos/novo` | `screens/finance/transaction-form.md` |
| Editar lançamento (manual or transfer) | `/financeiro/lancamentos/{id}/editar` | `screens/finance/transaction-edit.md` |
| Compras de insumos | `/financeiro/compras-de-insumos` | `screens/finance/input-purchases.md` |
| Registrar compra de insumos | `/financeiro/compras-de-insumos/nova` | `screens/finance/input-purchase-form.md` |
| Uma compra de insumos | `/financeiro/compras-de-insumos/{id}` | `screens/finance/input-purchase.md` |
| Fretes | `/financeiro/fretes` | `screens/finance/freights.md` |
| Registrar ou editar frete | `/financeiro/fretes/novo`, `/financeiro/fretes/{id}` | `screens/finance/freight-form.md` |
| Categorias (with the dialog to create and rename) | `/financeiro/categorias` | `screens/finance/categories.md` |
| Posição dos sócios e Posição do sócio (read-only: what the Cerealista owes the sócio, what he owes, grain at a reference price, the net; mark and unmark of "Pago em nome do sócio"; reference price; CSV and print; #128 S0; cerealista only) | `/financeiro/posicao-de-socios`, `/financeiro/posicao-de-socios/{partner_id}` | `screens/finance/shareholder-position.md` |
| Configurações do financeiro (with the sections Sócios, Fazendas dos sócios and Prazos de pagamento, reached by `#socios`, `#fazendas-dos-socios` and `#prazos`) | `/financeiro/configuracoes` | `screens/finance/settings.md` |

There is no list of baixas of its own: a baixa is read in its conta (`title.md`) and in the account's extrato (`transactions.md`), which are the two places people look for it.

Modules with no screen: `notification` (#3) has no route, no permission, and nothing a person sees or sets in the app; the messages it sends (e-mail and WhatsApp) are read outside the app, and the screens that start them (sign-in, sign-up, contact change, adding a member) never promise delivery.

Fiscal (backlog #11 to #13), both company kinds. The group is Fiscal, and the profile of the issuer is owner only. The fiscal specs use the module's real routes, parameters, bodies, and error codes, read from `backend/crates/fiscal/src/infra/http/` and `backend/crates/fiscal/CLAUDE.md` and its `docs/` files (Routes, Errors), with the operation ids `fiscal_<entity>_<usecase>`; the module is in `backend/openapi.json` now:

| Screen | Route | Spec |
|---|---|---|
| Notas | `/fiscal/notas` | `screens/fiscal/invoices.md` |
| Uma nota (com o reenvio e o cancelamento) | `/fiscal/notas/{id}` | `screens/fiscal/invoice.md` |
| Anexar ou editar nota recebida | `/fiscal/notas/anexar`, `/fiscal/notas/{id}/editar` | `screens/fiscal/invoice-attach-form.md` |
| Importar notas (XML, PDF ou .zip; também a página aberta pelo link do assistente) | `/fiscal/importar`, `/fiscal/importar/{id}` | `screens/fiscal/import.md` |
| Notas fiscais de uma operação e Emitir nota fiscal (a block and a dialog opened from a sale, a purchase, a purchase of supplies, and a freight) | none | `screens/fiscal/issue-invoice-dialog.md` |
| Regras fiscais (a grade) | `/fiscal/regras` | `screens/fiscal/tax-rules.md` |
| Cadastrar ou editar regra fiscal | `/fiscal/regras/nova`, `/fiscal/regras/{id}` | `screens/fiscal/tax-rule-form.md` |
| Perfis fiscais de cliente (with the dialog to create and rename) | `/fiscal/perfis` | `screens/fiscal/tax-profiles.md` |
| Perfil fiscal dos parceiros (the partners with a profile chosen, a picker for any partner, and the dialog to change it) | `/fiscal/perfis/parceiros` | `screens/fiscal/partner-tax-profiles.md` |
| Dados fiscais dos produtos (the products joined with their fiscal data, and the dialog to edit) | `/fiscal/produtos` | `screens/fiscal/product-taxes.md` |
| Perfil fiscal (dados do emitente, certificado e ambiente) | `/fiscal/perfil` | `screens/fiscal/profile.md` |
| Enviar certificado digital (a dialog opened from the profile and by `?certificado=enviar`) | none | `screens/fiscal/certificate-dialog.md` |
| Aviso de certificado a vencer (a notice in the bell of the header) | none | `screens/fiscal/certificate-expiry-notice.md` |

The company purge and the data export (backlog #14 and #22). The pages about companies that are gone use the Bare layout (3.7); the banner is in the shell (3.4). Their routes are the API as built (`party_company_request_purge`, `party_company_cancel_purge`, `party_company_request_purge_removed`, `party_company_cancel_purge_removed`, `auth_login_code_confirm_company_purge`, `data_export_company_export_list`, `data_export_company_export_download`); they are in `openapi.json` now:

| Screen | Route | Spec |
|---|---|---|
| Apagar a companhia (the request, the code, and the scheduled view) | `/companhia/apagar` | `screens/party/company-purge.md` |
| Apagar os dados de uma companhia removida | `/companhias/removidas/{id}/apagar` | `screens/party/company-purge.md` |
| Aviso de companhia a ser apagada (a banner in the shell, with the cancel) | none | `screens/party/purge-banner.md` |
| Companhias removidas | `/companhias/removidas` | `screens/party/removed-companies.md` |
| Dados exportados (the .zip of a company that was erased) | `/companhias/exportacoes` | `screens/data_export/company-exports.md` |

Batch 1 (backlog #26 to #29): taxes withheld from grain purchases, a broker on contracts, the quality standard of sale contracts, and a partner's payment accounts. The routes of these modules are the ones their docs define; they are not in `openapi.json` yet, so each spec's operation names follow the module's pattern and are confirmed when the backend is built. New screens:

| Screen | Route | Spec |
|---|---|---|
| Impostos retidos (the withheld amounts of a period, with the totals per tax) | `/financeiro/impostos-retidos` | `screens/finance/withholdings.md` |
| Compras à espera de nota (block of Impostos retidos, notices on the guide's conta and on the purchase; #155, F3) | `/financeiro/impostos-retidos`, `/financeiro/contas-a-pagar/{id}`, `/comercial/compras/{id}` | `screens/finance/missing-notes.md` |
| Guias do período (block of Impostos retidos), "Estornos" of a conta, and what a guide has a mais (#155, F5 and F6) | `/financeiro/impostos-retidos`, `/financeiro/contas-a-pagar`, `/financeiro/contas-a-pagar/{id}` | `screens/finance/guides-history.md` |
| Impostos cadastrados (the registry of withheld taxes) | `/financeiro/impostos-retidos/impostos` | `screens/finance/withholding-taxes.md` |
| Cadastrar ou editar imposto retido | `/financeiro/impostos-retidos/impostos/novo`, `/financeiro/impostos-retidos/impostos/{id}` | `screens/finance/withholding-tax-form.md` |
| Nota do produtor e impostos de uma compra | `/comercial/compras/{id}/impostos` | `screens/finance/purchase-withholding-form.md` |
| Impostos retidos de um parceiro (how each tax is withheld from a producer) | `/parceiros/{id}/impostos-retidos` | `screens/party/producer-withholdings.md` |
| Comissões (the brokers' commissions, with the totals) | `/financeiro/comissoes` | `screens/finance/commissions.md` |
| Devoluções de corretor (a paid commission of an undone load: confirm, refuse, history) | `/financeiro/comissoes/devolucoes` | `screens/finance/broker-debits.md` |
| Definir a data de pagamento ao corretor (a dialog opened from a contract and from the commissions) | none | `screens/finance/broker-due-date-dialog.md` |
| Mudar ou dar o número do contrato (a dialog opened from a contract's page, also a closed one) | none | `screens/finance/contract-number-dialog.md` |
| Contas para pagamento de um parceiro | `/parceiros/{id}/contas-para-pagamento` | `screens/party/payment-accounts.md` |
| Cadastrar (in steps) ou editar conta para pagamento | `/parceiros/{id}/contas-para-pagamento/nova`, `/parceiros/{id}/contas-para-pagamento/{conta_id}` | `screens/party/payment-account-form.md` |

Existing screens changed by batch 1: `screens/finance/purchase-form.md` (the taxes block and the net value; the contract's number in the picker), `purchase.md` and `purchases.md` (gross, withheld, and net; the commission; the contract's number), `sale.md` and `sales.md` (the commission; the contract's number), `contract-form.md` (the number, the broker, and the standard), `contract.md` and `contracts.md` (the number and its search, the broker, the standard, the margin after the commission, "How a contract is named"), `contract-link-dialog.md` and `fixation-dialog.md` (the contract's number), `commissions.md` (the contract's number), `title.md` and `titles.md` (the new origins, the principal payment account), `categories.md` (two system categories), `screens/party/partner-form.md` and `partners.md` (the type Corretor, the partner's pages), and `category-report.md` (the preset "Mês passado"). Their step plans for 6.20 are in the "When the form is converted to steps" part of each form and in the table of 6.20.

Harvest position, receiving capacity, and harvest closing (backlog #21, #31, #32), both company kinds except the panel. The routes and bodies are the module's docs (`backend/crates/finance/docs/harvest-position.md`, `receiving-capacity.md`, `board-price-and-settings.md`); the operation names follow the module's pattern (`finance_harvest_position_get`, `finance_receiving_capacity_get`, `finance_harvest_closing_preview`, `_close`, `_get`, `_list`, `_reopen`) and are confirmed when the module is in `openapi.json`:

| Screen | Route | Spec |
|---|---|---|
| Posição da safra on a farm (read-only: Produzido, Vendido em contrato, A vender, Fixado, Entregue, A entregar) | `/comercial/posicao-da-safra` | `screens/finance/harvest-position-farm.md` |
| Fechar safra (the preview and the confirmation) | `/comercial/fechamentos-de-safra/novo` | `screens/finance/harvest-closing-form.md` |
| Fechamento da safra (with the reopening, the history of the harvest's closings) | `/comercial/fechamentos-de-safra/{id}` | `screens/finance/harvest-closing.md` |

Existing screens changed by the harvest specs: `screens/weighing/ticket.md`, `tickets.md`, `ticket-correction.md`, and `third-party-dialog.md` (the stock takes the final weight; discounts with decimals and corrected only out of the stock), `screens/finance/settings.md` (the sócios and the payment terms), and `screens/inventory/movements.md` and `movement.md` (the origin Fechamento de safra).

Purchase requests and quotes (backlog #40), both company kinds. They are the second tab of Comercial's "Compras". The routes and bodies are the module's docs (`backend/crates/procurement/docs/`); the module is not in `openapi.json` yet, so each spec's operation names follow the module's pattern (`procurement_<entity>_<usecase>`) and are confirmed when the backend is built. Slice 2 (the expense) is marked.

| Screen | Route | Spec |
|---|---|---|
| Pedidos de compra | `/comercial/compras/pedidos` | `screens/procurement/purchase-requests.md` |
| Novo pedido, editar pedido | `/comercial/compras/pedidos/novo`, `/comercial/compras/pedidos/{id}/editar` | `screens/procurement/purchase-request-form.md` |
| Um pedido de compra (with the quotes, the status block, and the expense) | `/comercial/compras/pedidos/{id}` | `screens/procurement/purchase-request.md` |
| Adicionar, corrigir e remover cotação (a dialog opened from the pedido and from the list) | none | `screens/procurement/quote-dialog.md` |
| Escolher a loja e marcar a compra, with or without a quote (a dialog, five faces) | none | `screens/procurement/choose-buy-dialog.md` |
| Aprovar ou não aprovar a compra (a dialog) | none | `screens/procurement/approval-dialog.md` |
| Cancelar o pedido, desfazer a escolha, desfazer a compra (dialogs) | none | `screens/procurement/cancel-and-undo-dialogs.md` |
| Configurações dos pedidos de compra | `/comercial/compras/pedidos/configuracoes` | `screens/procurement/settings.md` |
| Lançar a despesa de um pedido, slice 2 (the finance forms opened with the request) | `/financeiro/compras-de-insumos/nova?pedido={id}`, `/financeiro/contas-a-pagar/nova?pedido={id}` | `screens/procurement/expense-from-request.md` |

Existing screens changed by the procurement specs: `screens/finance/purchases.md` (the tabs of Compras), `title-form.md` and `input-purchase-form.md` (the section "From a purchase request"), `title.md`, `titles.md`, `input-purchase.md`, and `input-purchases.md` (the request's number, "Ver pedido", and the consequence of removing or reversing the expense), and `screens/party/partner-form.md` and `partners.md` (the type Fornecedor and the parameters `tipo`, `nome`, and `retorno`).

Employees, the time clock, and employee pay (backlog #34, #36, #37), both company kinds. The employee's own screens (Início and Meu ponto) are **phone-first** (6.22); the others are desktop first. The routes and bodies are the modules' docs (`backend/crates/staff/docs/`, `backend/crates/finance/docs/employee-payments.md`); the modules are not in `openapi.json` yet, so each spec's operation names follow the module's pattern (`staff_<entity>_<usecase>`, `finance_employee_payment_<usecase>`) and are confirmed when the backend is built.

| Screen | Route | Spec |
|---|---|---|
| Início (the employee's home and the punch) | `/inicio` | `screens/staff/employee-home.md` |
| Meu ponto | `/meu-ponto` | `screens/staff/my-time.md` |
| Funcionários | `/funcionarios` | `screens/staff/employees.md` |
| Um funcionário | `/funcionarios/{id}` | `screens/staff/employee.md` |
| Cadastrar (in steps) ou editar funcionário | `/funcionarios/novo`, `/funcionarios/{id}/editar` | `screens/staff/employee-form.md` |
| Convidar para bater o ponto; Liberar o ponto (a section and two dialogs of the employee's page) | none | `screens/staff/time-clock-invite.md` |
| Dar acesso (a dialog opened from the list and the page) | none | `screens/staff/employee-access-dialog.md` |
| Desligar (a dialog that says when the access ends) | none | `screens/staff/employee-terminate-dialog.md` |
| Horário previsto; Registrar ausência (two dialogs) | none | `screens/staff/expected-hours-dialogs.md` |
| Ponto (the day of everyone) | `/ponto` | `screens/staff/time-clock-day.md` |
| Ponto de um funcionário (the month, with the cycle print, sign, close) | `/funcionarios/{id}/ponto` | `screens/staff/employee-time-sheet.md` |
| Marcações de um dia e ajustes (a sheet and three dialogs) | none | `screens/staff/punch-adjustments.md` |
| Fechar e reabrir o mês (dialogs) | none | `screens/staff/time-sheet-closing-dialogs.md` |
| Folha de ponto (the A4 page to print, 6.23) | `/funcionarios/{id}/ponto/{yyyy-MM}/folha` | `screens/staff/time-sheet-print.md` |
| Pagamentos a funcionários | `/financeiro/pagamentos-a-funcionarios` | `screens/finance/employee-payments.md` |
| Salários do mês | `/financeiro/pagamentos-a-funcionarios/salarios` | `screens/finance/month-salaries.md` |
| Resumo dos pagamentos a funcionários | `/financeiro/pagamentos-a-funcionarios/resumo` | `screens/finance/employee-payments-summary.md` |
| Registrar (in steps) pagamento a funcionário | `/financeiro/pagamentos-a-funcionarios/novo` | `screens/finance/employee-payment-form.md` |
| Um pagamento a funcionário (with the cancel) | `/financeiro/pagamentos-a-funcionarios/{id}` | `screens/finance/employee-payment.md` |

Existing screens changed by accounts without e-mail (backlog #34's shared change): `screens/party/sign-up.md` (the e-mail is optional, the channel appears only with an e-mail), `profile.md` and `contact-change.md` ("Sem e-mail" and "Adicionar e-mail"), `members.md` and `member-form.md` ("Sem e-mail"), `company-purge.md` (an owner without e-mail receives the code only by WhatsApp), `screens/auth/sign-in.md` and `confirm.md` (the hint for a person with only a celular). Changed by employee pay: `screens/finance/titles.md` and `title.md` (the origin "Pagamento a funcionário"). Changed by the type Funcionário: `screens/party/partner-form.md` and `partners.md`.

Tasks, routines, and daily inspections (backlog #35), both company kinds. The routes and bodies are the module's docs (`backend/crates/tasks/docs/`); the operations in `openapi.json` follow the module's pattern (`tasks_<entity>_<usecase>`). Designed and without a page yet: Quem recebe o relatório. The employees' screens are **phone-first** (6.22).

| Screen | Route | Spec |
|---|---|---|
| Hoje | `/tarefas/hoje` | `screens/tasks/today.md` |
| Minhas tarefas | `/tarefas/minhas` | `screens/tasks/my-tasks.md` |
| Uma tarefa | `/tarefas/{id}` | `screens/tasks/task.md` |
| Mudar o status de uma tarefa (dialogs opened from the pages above and from the list) | none | `screens/tasks/task-status-dialogs.md` |
| Tarefas | `/tarefas` | `screens/tasks/tasks.md` |
| Registrar (in steps) ou editar tarefa | `/tarefas/nova`, `/tarefas/{id}/editar` | `screens/tasks/task-form.md` |
| Resumo do mês | `/tarefas/resumo` | `screens/tasks/month-summary.md` |
| Áreas e setores (with the dialog of an área and the first use) | `/tarefas/areas` | `screens/tasks/areas-and-sectors.md` |
| Cadastrar ou editar setor | `/tarefas/setores/novo`, `/tarefas/setores/{id}` | `screens/tasks/sector-form.md` |
| Vistoria de hoje | `/tarefas/vistoria` | `screens/tasks/inspection-round.md` |
| Registrar (in steps) ou editar observação | `/tarefas/observacoes/nova`, `/tarefas/observacoes/{id}/editar` | `screens/tasks/observation-form.md` |
| Uma observação | `/tarefas/observacoes/{id}` | `screens/tasks/observation.md` |
| Observações | `/tarefas/observacoes` | `screens/tasks/observations.md` |
| Fotos e vídeos (components: choose, send, gallery, viewer) | none | `screens/tasks/attachments.md` |
| Funcionários sem login como responsáveis (picker and marks, #77) | none | `screens/tasks/employee-responsibles.md` |
| Relatório do dia | `/tarefas/relatorio` | `screens/tasks/daily-report.md` |
| Quem recebe o relatório | `/tarefas/relatorio/destinatarios` | `screens/tasks/recipients.md` |
| Rotinas | `/tarefas/rotinas` | `screens/tasks/routines.md` |
| Cadastrar (in steps) ou editar rotina | `/tarefas/rotinas/nova`, `/tarefas/rotinas/{id}` | `screens/tasks/routine-form.md` |
| Execuções das rotinas | `/tarefas/execucoes` | `screens/tasks/routine-runs.md` |
| Uma execução da rotina | `/tarefas/execucoes/{id}` | `screens/tasks/routine-run.md` |

Removed screens (user, 2026-12-24, improvement round item 2): their specs stay as history, marked **Removed** at the top (`screens/drying/`, and in `screens/finance/` `receiving-capacity.md`, `harvest-position.md`, `harvest-position-farm.md`, `quality-standards.md`, `quality-standard-form.md`, `category-report.md`, `expense-report.md` and `expense-report-print.md`). The old addresses redirect (`REMOVED_SCREENS` in `next.config.ts`).

`harvest-position-farm.md` is in use: Posição da safra left only the grain merchant.

Farming (backlog #39), **farms only**. The routes and bodies are the modules' docs (`backend/crates/farming/docs/`, `backend/crates/drying/docs/`); the modules are not in `openapi.json` yet, so each spec's operation names follow the pattern `farming_<entity>_<usecase>` and `drying_<entity>_<usecase>` and are confirmed when the backends are built.

| Screen | Route | Spec |
|---|---|---|
| Talhões | `/lavoura/talhoes` | `screens/farming/fields.md` |
| Cadastrar ou editar talhão (with the talhão's plantios) | `/lavoura/talhoes/novo`, `/lavoura/talhoes/{id}` | `screens/farming/field-form.md` |
| Propriedades (with the dialog to create and rename) | `/lavoura/propriedades` | `screens/farming/properties.md` |
| Máquinas (with the dialog to create and edit) | `/lavoura/maquinas` | `screens/farming/machines.md` |
| Adicionar, editar e remover plantio (dialogs opened from the talhão, the comparison, and the plantio) | none | `screens/farming/planting-dialog.md` |
| Um plantio (costs, applications with their dates, expenses, colheitas) | `/lavoura/plantios/{id}` | `screens/farming/planting.md` |
| Aplicações | `/lavoura/aplicacoes` | `screens/farming/applications.md` |
| Registrar aplicação (in steps) | `/lavoura/aplicacoes/nova` | `screens/farming/application-form.md` |
| Uma aplicação (with the stock's answer, "Lançar de novo", and the cancelation) | `/lavoura/aplicacoes/{id}` | `screens/farming/application.md` |
| Colheitas | `/lavoura/colheitas` | `screens/farming/harvest-records.md` |
| Registrar (in steps) ou editar colheita | `/lavoura/colheitas/nova`, `/lavoura/colheitas/{id}` | `screens/farming/harvest-record-form.md` |
| Comparação da safra | `/lavoura/comparacao` | `screens/farming/harvest-comparison.md` |

Live cameras, slice 1 (backlog #85, `docs/product/features/live-cameras.md`; module `monitoring`, both company kinds; Q161 to Q172 decided 2026-11-30; **texts provisional until the user approves them**). The routes and bodies are in `backend/openapi.json` (tag `monitoring`); the screens exist only while `FEATURE_CAMERAS` is on (navigation 4). Errors, texts, and questions: `screens/monitoring/camera-messages.md`.

| Screen | Route | Spec |
|---|---|---|
| Câmeras (the grid, with the "not configured" state) | `/cameras` | `screens/monitoring/cameras.md` |
| Cadastrar câmera (with the dialog of the URL shown once) | `/cameras/nova` | `screens/monitoring/camera-form.md` |
| Uma câmera: Ao vivo (with the removal) | `/cameras/{id}` | `screens/monitoring/camera.md` |
| Uma câmera: Configuração (edit, new key) | `/cameras/{id}/configuracao` | `screens/monitoring/camera-form.md` |
| The live player (`LivePlayer`, a component of "Ao vivo") | — | `screens/monitoring/live-player.md` |

Existing screens changed by the farming and drying specs: `screens/inventory/harvests.md` (the column "Tipo", "Ver talhões da safra"), `harvest-form.md` (the type, the name suggestion, the overlap message), `harvest-costs.md` (the link "Ver o custo por talhão"), `movements.md` and `movement.md` (the origin "Aplicação no talhão"), `screens/weighing/discount-aliases.md` (the switch "É umidade" and the `umidade` filter), and `ticket.md` and `ticket-correction.md` (the safra's type in the picker and its help).

Platform admin, slice 1 (backlog #23, `docs/product/features/platform-admin.md`), in the Admin layout (3.8) except the support dialog. The routes are under `/admin` (D1, not pt-BR on purpose); the API names are proposals, confirmed by the ADR of the admin caller.

| Screen | Route | Spec |
|---|---|---|
| Área administrativa (the layout, its sidebar and header) | `/admin` (→ `/admin/companhias`) | `screens/admin/admin-shell.md` |
| Entrar na área administrativa (the authenticator code, at entry and every 12 hours) | any `/admin/*`, drawn in place | `screens/admin/admin-verify.md` |
| Companhias (the directory of companies and owners) | `/admin/companhias` | `screens/admin/companies.md` |
| Backups (status, late notices, restore tests) | `/admin/backups` | `screens/admin/backups.md` |
| Falar com o suporte (a dialog from the user menu of the company app) | none | `screens/admin/support-contact.md` |

The admin parameters: `busca`, `tipo` (`farm`, `grain_merchant`), `situacao` (`active`, `purge_scheduled`, `removed`), `pagina`, `por_pagina` in `/admin/companhias`.

Not specified yet: the platform admin's slices 2 to 4 (support requests, account recovery, and the document dispute). Fiscal Pending items (the exact fields of a rule's taxes, the note of a sale a fixar, CC-e, inutilização, contingency) are not designed.

**URLs:** paths and query parameter names are in pt-BR; values that come from the API are kept as the API sends them. Parameters used so far: `busca`, `tipo`, `pagina`, `por_pagina` (lists; `tipo` means the filter named "Tipo" on that screen), `periodo` (with `mes-passado`, Q115), `de`, `ate` (6.2), `retorno` (the relative path to return to after signing in; any value that is not a relative path starting with a single `/` is ignored), `motivo` (`sessao` after a 401, `conta-removida` after the person removed their account). The stock, audit, and weighing parameters (`produto`, `dono`, `safra`, `categoria`, `cultura`, `entidade`, `registro`, `requisicao`, `quem`, `balanca`, `sentido`, `situacao`, `avulsa`, `corrigido`, `parceiro`, `papel`, `participante`, `produto_balanca`, `vinculado`, and so on) are in each list's spec; a yes-or-no filter keeps the API's `true` or `false`. In the stock lists one control can mean three things, so the URL keeps the screen's words and the call sends the API's booleans: `dono=companhia` is `company_stock=true`, `safra=sem-safra` is `without_harvest=true`, and `zerados=true` is `include_zero=true` (balances only). The finance parameters (each list's spec has its own table; the finance lists send `from` and `to` as dates, 6.2): `conta` (an account's id), `contrato`, `produtor`, `comprador`, `fornecedor`, `transportadora`, `parceiro`, `categoria` (in finance, a category's id), `produto`, `safra`, `situacao`, `tipo` (a contract's kind, `purchase` or `sale`; a category's, `expense` or `income`), `pagamento` (a modality: `term`, `on_fixation`, `on_delivery`), `sentido` (`in` or `out`), `origem` and `origem_id` (where a conta came from), `ticket` (a ticket's id), and `periodo`, `de`, `ate` with the due-date presets of 6.2. Batch 1 adds: `imposto` (a withheld tax's id, `withholdings.md`), `nota_guias`, `nota_mes`, `nota_guia` (the block of `missing-notes.md`), `nota` (`sim`, on a purchase's taxes page: its note arrived late, `missing-notes.md`), `corretor` (a broker's partner id, in the commissions and the contracts), `corretagem` (a brokerage's id, a chip in the commissions), `ativo` (`true` or `false`, in the registry of taxes), `numero` (a contract's whole number, in the contracts list), and `etapa` (6.20); `contrato` also filters the commissions, and `tipo` (an API value of a partner type, `broker`) is read by the partner form to check that type when it opens.

The fiscal parameters (each list's spec has its own table): `operacao=none` on `/fiscal/notas` (the notes "Sem operação"), `lote` and `arquivo` on `/parceiros/novo` (the import batch and file whose partner draft pre-fills the form; ids only, never a document in the URL), `sentido` (`issued` or `received`), `especie` (`nfe`, `cte`, `other`), `situacao` (`processing`, `authorized`, `rejected`, `denied`, `canceled`), `documento` (a CPF or CNPJ without punctuation), `operacao` and `operacao_id` (the operation a note belongs to; in the tax rules, `operacao` is the operation of the rule), `perfil` (a tax profile's id) and `destino` (`in_state` or `out_of_state`) in the rules, `origem` (`derived` or `set`) and `perfil` in the partners' profiles, `fiscal` (`true` or `false`) in the products' fiscal data, `retorno` also in the attach form, and `certificado=enviar` on `/fiscal/perfil` (opens the certificate dialog). The purge pages use `pedido` (the id of the purge request awaiting its code) on `/companhia/apagar`.

The harvest parameters: `safra` (the harvest's id, required on the position and on the closing form; the position writes the default into the URL). The settings' anchors are `#socios`, `#fazendas-dos-socios` and `#prazos`.

The tasks parameters: `status` (`open`, the default and omitted, `to_do`, `in_progress`, `done`, `canceled`, `all`; the call sends the API's values and `open` sends two), `situacao` (a task's `on_schedule`, `due_today`, `overdue`, `on_time`, `late`; an observation's `problem`, `ok`, `done`, `minor`, `moderate`, `severe`; a run's `pending`, `not_done`, `done`; each screen's spec says which), `area`, `setor` (ids; also the `setor` that opens the observation form), `responsavel` (a `user_id`, `f.{partner_id}` for an employee (#77), or, only in the list of tasks, `ex` for the people who left), `pediu`, `autor` (a `user_id`), `prioridade` (`high`, `medium`, `low`), `mes` (`yyyy-MM`), `dia` (`yyyy-MM-dd`, the day of the report), `tipo` (`inspection`, `task`, `routine_run`: where an observation was recorded), `rotina`, `tarefa`, `execucao` (ids: filters, and the context that opens the observation form), `ver` (`faltam` or `todos`: the two views of the round), and `etapa` (6.20).

The staff and employee-pay parameters: `situacao` in `/funcionarios` (`active`, the default and omitted, `terminated`, `all`; in the payments `registered`, the default and omitted, `canceled`, `todas`), `tipo` (in `/funcionarios` the kind, `registered` or `day_laborer`; in the payments the type, `salary`, `daily_wage`, `advance`, `overtime`, `vacation`, `thirteenth_salary`, `termination`, `bonus`, `other`), `parceiro` (a partner's id: the chip "Só este funcionário" of `/funcionarios`), `funcionario` (a partner's id: the filter of the payments), `dia` (`yyyy-MM-dd`, the day of `/ponto`), `mes` (`yyyy-MM`, the month of Meu ponto and of the employee's month), and, in the payments, `periodo` with the month presets (`mes`, `mes-passado`, `3m`, `6m`, `ano`, `todos`, `personalizado`) and `mes_de`, `mes_ate` (`yyyy-MM`; 6.2).

The procurement parameters: `situacao` (`em-andamento`, the default and omitted; `todas`; `falta-lancar`; or an API status: `waiting`, `quoting`, `awaiting_approval`, `approved`, `rejected`, `bought`, `canceled`), `solicitante` (the exact name of who asked, a typed name), `produto` (a product's id), `pedido` (a purchase request's id, on the two finance forms: it fills them from the request; not the `pedido` of the purge pages above), and `despesa=lancada` (on the request's page, after an expense was registered: the page waits for the finance module's answer); `busca`, `periodo`, `de`, `ate`, `pagina`, and `por_pagina` are those of 6.1 and 6.2. `tipo=supplier`, `nome`, and `retorno` are read by the partner form (`screens/party/partner-form.md`).

The farming and drying parameters: `propriedade` (a propriedade's id, or `sem` for none), `talhao` (a talhão's id), `safra` (a safra's id; **`todas`** where a list enables "Todas as safras"), `plantio` (a plantio's id: it presets a form), `unidade` (the comparison's area unit: `alq-paulista`, the default and omitted, `ha`, `alq-mineiro`), `situacao` (an application's `requested`, `posted`, `rejected`, `reversal_requested`, `canceled`), `produto`, `destino` (a partner's id; not the fiscal `destino`), `busca` (in the colheitas it is the ticket's whole code, and runs on Enter), `umidade` (`true` or `false`, in the scale's discount codes), `secador` (a dryer's id), `turno` (`day` or `night`), `operador` (a `user_id`), `grao` (a grain product's id), `hora` (`HH:mm`, the slot that opens the reading form), and `periodo`, `de`, `ate` with the presets of 6.2 (the cost of drying has no "Todo o período": both dates are required).

A word that means different things in different modules (`situacao`, `tipo`, `mes`, `pedido`, `destino`, `safra`) is read by the screen that names it, and that screen's spec says which values it takes.

---

## 13. How to write a screen spec

Each spec in `screens/<module>/<screen>.md` has, in this order:

1. Purpose, users, route, and the permission that opens it.
2. Layout: the regions, an ASCII wireframe (desktop and phone), and a Mermaid diagram for flows of more than one step. A step form (6.20) adds, right after it, the table of its steps (number, name, questions, shows when, API fields), whether it has a `Conferir` and its consequence sentence, the API field that goes to each step, what "adicionar outro" keeps, and the edit page's sections.
3. Components, by shadcn name (and the shared ones from 5.2).
4. Fields: label, type, mask, required, default, validation message, and the API field.
5. Actions: what each one does and the call it makes (the usecase's name when the route is not defined yet).
6. States and their texts: loading, empty, error, no permission, success.
7. Responsive behavior and accessibility notes.
8. The acceptance criteria it covers, when there is a feature spec.
9. Open points that depend on the backend or on a decision.

A new pattern is added to this file first; a screen spec never defines one on its own.

---
