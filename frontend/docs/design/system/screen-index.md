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
| Membros | `/membros` | `screens/party/members.md` |
| Adicionar ou editar membro | `/membros/novo`, `/membros/{id}` | `screens/party/member-form.md` |
| Parceiros | `/parceiros` | `screens/party/partners.md` |
| Cadastrar ou editar parceiro | `/parceiros/novo`, `/parceiros/{id}` | `screens/party/partner-form.md` |
| Meu perfil | `/perfil` | `screens/party/profile.md` |
| Minhas sessões | `/perfil/sessoes` | `screens/auth/sessions.md` |
| Chaves de integração | `/chaves-de-integracao` | `screens/auth/integration-keys.md` |
| Criar ou editar chave | `/chaves-de-integracao/nova`, `/chaves-de-integracao/{id}` | `screens/auth/integration-key-form.md` |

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
| Produtos | `/estoque/produtos` | `screens/inventory/products.md` |
| Cadastrar ou editar produto | `/estoque/produtos/novo`, `/estoque/produtos/{id}` | `screens/inventory/product-form.md` |
| Safras | `/estoque/safras` | `screens/inventory/harvests.md` |
| Cadastrar ou editar safra | `/estoque/safras/nova`, `/estoque/safras/{id}` | `screens/inventory/harvest-form.md` |
| Custos da safra | `/estoque/safras/{id}/custos` | `screens/inventory/harvest-costs.md` |

The scale (backlog #6, #7, #8), grain merchants only:

| Screen | Route | Spec |
|---|---|---|
| Tickets | `/balanca/tickets` | `screens/weighing/tickets.md` |
| Um ticket (com o relançamento, o desfazer e a remoção) | `/balanca/tickets/{id}` | `screens/weighing/ticket.md` |
| Corrigir ticket | `/balanca/tickets/{id}/corrigir` | `screens/weighing/ticket-correction.md` |
| Marcar ou desmarcar pesagem avulsa (a dialog opened from the list and the detail) | none | `screens/weighing/third-party-dialog.md` |
| Vincular código (a dialog opened from the code lists and the ticket) | none | `screens/weighing/link-alias-dialog.md` |
| Participantes da balança | `/balanca/codigos/participantes` | `screens/weighing/participant-aliases.md` |
| Produtos da balança | `/balanca/codigos/produtos` | `screens/weighing/product-aliases.md` |
| Descontos da balança | `/balanca/codigos/descontos` | `screens/weighing/discount-aliases.md` |
| Balanças | `/balanca/balancas` | `screens/weighing/scales.md` |
| Cadastrar ou editar balança | `/balanca/balancas/nova`, `/balanca/balancas/{id}` | `screens/weighing/scale-form.md` |

The weighing specs use the module's real routes, parameters, bodies, and error codes, read from its `utoipa` annotations and DTOs (`backend/crates/weighing/src/infra/http/`) and from `backend/crates/weighing/CLAUDE.md` and its `docs/` files (Routes, Errors), with the operation ids `weighing_<entity>_<usecase>`. The module is in `backend/openapi.json` now, and `src/lib/api/schema.ts` is generated from it. The responses carry names as flat fields (`scale_name`, `product_name`, `partner_name`, `user_name`), not nested objects (Q24).

Finance and contracts (backlog #9 and #10), both company kinds. The finance specs use the module's real routes, parameters, bodies, and error codes, read from its `utoipa` annotations and DTOs (`backend/crates/finance/src/infra/http/`) and from `backend/crates/finance/CLAUDE.md` and its `docs/` files (Routes, Errors), with the operation ids `finance_<entity>_<usecase>`. The module is in `backend/openapi.json` now, and `src/lib/api/schema.ts` is generated from it. The responses carry names as flat fields (`partner_name`, `product_name`, `title_id`, ...), not nested objects (Q34). Grain trade (group Comercial):

| Screen | Route | Spec |
|---|---|---|
| Contratos | `/comercial/contratos` | `screens/finance/contracts.md` |
| Um contrato (entregas, fixações, ligações e margem) | `/comercial/contratos/{id}` | `screens/finance/contract.md` |
| Cadastrar ou editar contrato | `/comercial/contratos/novo`, `/comercial/contratos/{id}/editar` | `screens/finance/contract-form.md` |
| Registrar fixação (a dialog opened from a sale contract) | none | `screens/finance/fixation-dialog.md` |
| Ligar contratos (a dialog opened from a contract) | none | `screens/finance/contract-link-dialog.md` |
| Lousa (with the dialog to post a price) | `/comercial/lousa` | `screens/finance/board-prices.md` |
| Compras de grão | `/comercial/compras` | `screens/finance/purchases.md` |
| Registrar compra (also a fixação of a purchase contract) | `/comercial/compras/nova` | `screens/finance/purchase-form.md` |
| Uma compra (with "Definir preço") | `/comercial/compras/{id}` | `screens/finance/purchase.md` |
| Vendas | `/comercial/vendas` | `screens/finance/sales.md` |
| Uma venda (with "Definir comprador e preço" and "Cancelar venda") | `/comercial/vendas/{id}` | `screens/finance/sale.md` |
| Retiradas | `/comercial/retiradas` | `screens/finance/withdrawals.md` |
| Uma retirada (with "Definir taxa" and "Não cobrar") | `/comercial/retiradas/{id}` | `screens/finance/withdrawal.md` |

Money (group Financeiro). `{tipo}` is `contas-a-pagar` or `contas-a-receber`:

| Screen | Route | Spec |
|---|---|---|
| Contas a pagar, Contas a receber | `/financeiro/{tipo}` | `screens/finance/titles.md` |
| Uma conta (parcelas e baixas) | `/financeiro/{tipo}/{id}` | `screens/finance/title.md` |
| Registrar ou editar conta | `/financeiro/{tipo}/nova`, `/financeiro/{tipo}/{id}/editar` | `screens/finance/title-form.md` |
| Dar baixa e estornar a baixa (dialogs opened from the lists and the conta) | none | `screens/finance/settlement-dialog.md` |
| Contas e caixa | `/financeiro/contas` | `screens/finance/accounts.md` |
| Cadastrar ou editar conta bancária ou caixa | `/financeiro/contas/nova`, `/financeiro/contas/{id}` | `screens/finance/account-form.md` |
| Lançamentos | `/financeiro/lancamentos` | `screens/finance/transactions.md` |
| Novo lançamento (entrada, saída, transferência) | `/financeiro/lancamentos/novo` | `screens/finance/transaction-form.md` |
| Compras de insumos | `/financeiro/compras-de-insumos` | `screens/finance/input-purchases.md` |
| Registrar compra de insumos | `/financeiro/compras-de-insumos/nova` | `screens/finance/input-purchase-form.md` |
| Uma compra de insumos | `/financeiro/compras-de-insumos/{id}` | `screens/finance/input-purchase.md` |
| Fretes | `/financeiro/fretes` | `screens/finance/freights.md` |
| Registrar ou editar frete | `/financeiro/fretes/novo`, `/financeiro/fretes/{id}` | `screens/finance/freight-form.md` |
| Categorias (with the dialog to create and rename) | `/financeiro/categorias` | `screens/finance/categories.md` |
| Resumo por categoria | `/financeiro/resumo-por-categoria` | `screens/finance/category-report.md` |
| Configurações do financeiro | `/financeiro/configuracoes` | `screens/finance/settings.md` |

There is no list of baixas of its own: a baixa is read in its conta (`title.md`) and in the account's extrato (`transactions.md`), which are the two places people look for it.

Modules with no screen: `notification` (#3) has no route, no permission, and nothing a person sees or sets in the app; the messages it sends (e-mail and WhatsApp) are read outside the app, and the screens that start them (sign-in, sign-up, contact change, adding a member) never promise delivery.

Fiscal (backlog #11 to #13), both company kinds. The group is Fiscal, and the profile of the issuer is owner only. The fiscal specs use the module's real routes, parameters, bodies, and error codes, read from `backend/crates/fiscal/src/infra/http/` and `backend/crates/fiscal/CLAUDE.md` and its `docs/` files (Routes, Errors), with the operation ids `fiscal_<entity>_<usecase>`; the module is in `backend/openapi.json` now:

| Screen | Route | Spec |
|---|---|---|
| Notas | `/fiscal/notas` | `screens/fiscal/invoices.md` |
| Uma nota (com o reenvio e o cancelamento) | `/fiscal/notas/{id}` | `screens/fiscal/invoice.md` |
| Anexar ou editar nota recebida | `/fiscal/notas/anexar`, `/fiscal/notas/{id}/editar` | `screens/fiscal/invoice-attach-form.md` |
| Notas fiscais de uma operação e Emitir nota fiscal (a block and a dialog opened from a sale, a purchase, a purchase of supplies, and a freight) | none | `screens/fiscal/issue-invoice-dialog.md` |
| Regras fiscais (a grade) | `/fiscal/regras` | `screens/fiscal/tax-rules.md` |
| Cadastrar ou editar regra fiscal | `/fiscal/regras/nova`, `/fiscal/regras/{id}` | `screens/fiscal/tax-rule-form.md` |
| Perfis fiscais de cliente (with the dialog to create and rename) | `/fiscal/perfis` | `screens/fiscal/tax-profiles.md` |
| Perfil fiscal dos parceiros (the partners with a profile chosen, a picker for any partner, and the dialog to change it) | `/fiscal/perfis/parceiros` | `screens/fiscal/partner-tax-profiles.md` |
| Dados fiscais dos produtos (the products joined with their fiscal data, and the dialog to edit) | `/fiscal/produtos` | `screens/fiscal/product-taxes.md` |
| Perfil fiscal (dados do emitente, certificado e ambiente) | `/fiscal/perfil` | `screens/fiscal/profile.md` |
| Enviar certificado digital (a dialog opened from the profile and by `?certificado=enviar`) | none | `screens/fiscal/certificate-dialog.md` |
| Aviso de certificado a vencer (a banner in the shell) | none | `screens/fiscal/certificate-expiry-notice.md` |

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
| Impostos cadastrados (the registry of withheld taxes) | `/financeiro/impostos-retidos/impostos` | `screens/finance/withholding-taxes.md` |
| Cadastrar ou editar imposto retido | `/financeiro/impostos-retidos/impostos/novo`, `/financeiro/impostos-retidos/impostos/{id}` | `screens/finance/withholding-tax-form.md` |
| Mudar os impostos retidos de uma compra | `/comercial/compras/{id}/impostos` | `screens/finance/purchase-withholding-form.md` |
| Impostos retidos de um parceiro (how each tax is withheld from a producer) | `/parceiros/{id}/impostos-retidos` | `screens/party/producer-withholdings.md` |
| Comissões (the brokers' commissions, with the totals) | `/financeiro/comissoes` | `screens/finance/commissions.md` |
| Definir a data de pagamento ao corretor (a dialog opened from a contract and from the commissions) | none | `screens/finance/broker-due-date-dialog.md` |
| Mudar ou dar o número do contrato (a dialog opened from a contract's page, also a closed one) | none | `screens/finance/contract-number-dialog.md` |
| Padrões de classificação (the standard of each grain) | `/comercial/padroes-de-classificacao` | `screens/finance/quality-standards.md` |
| Definir ou editar o padrão de classificação de um produto | `/comercial/padroes-de-classificacao/novo`, `/comercial/padroes-de-classificacao/{produto_id}` | `screens/finance/quality-standard-form.md` |
| Contas para pagamento de um parceiro | `/parceiros/{id}/contas-para-pagamento` | `screens/party/payment-accounts.md` |
| Cadastrar (in steps) ou editar conta para pagamento | `/parceiros/{id}/contas-para-pagamento/nova`, `/parceiros/{id}/contas-para-pagamento/{conta_id}` | `screens/party/payment-account-form.md` |

Existing screens changed by batch 1: `screens/finance/purchase-form.md` (the taxes block and the net value; the contract's number in the picker), `purchase.md` and `purchases.md` (gross, withheld, and net; the commission; the contract's number), `sale.md` and `sales.md` (the commission; the contract's number), `contract-form.md` (the number, the broker, and the standard), `contract.md` and `contracts.md` (the number and its search, the broker, the standard, the margin after the commission, "How a contract is named"), `contract-link-dialog.md` and `fixation-dialog.md` (the contract's number), `commissions.md` (the contract's number), `title.md` and `titles.md` (the new origins, the principal payment account), `categories.md` (two system categories), `screens/party/partner-form.md` and `partners.md` (the type Corretor, the partner's pages), and `category-report.md` (the preset "Mês passado"). Their step plans for 6.20 are in the "When the form is converted to steps" part of each form and in the table of 6.20.

Not specified yet: the platform admin (#23), account recovery, and the document dispute. Fiscal Pending items (the exact fields of a rule's taxes, the note of a sale a fixar, CC-e, inutilização, contingency) are not designed.

**URLs:** paths and query parameter names are in pt-BR; values that come from the API are kept as the API sends them. Parameters used so far: `busca`, `tipo`, `pagina`, `por_pagina` (lists; `tipo` means the filter named "Tipo" on that screen), `periodo` (with `mes-passado`, Q115), `de`, `ate` (6.2), `retorno` (the relative path to return to after signing in; any value that is not a relative path starting with a single `/` is ignored), `motivo` (`sessao` after a 401, `conta-removida` after the person removed their account). The stock, audit, and weighing parameters (`produto`, `dono`, `safra`, `categoria`, `cultura`, `entidade`, `registro`, `requisicao`, `quem`, `balanca`, `sentido`, `situacao`, `avulsa`, `corrigido`, `parceiro`, `papel`, `participante`, `produto_balanca`, `vinculado`, and so on) are in each list's spec; a yes-or-no filter keeps the API's `true` or `false`. In the stock lists one control can mean three things, so the URL keeps the screen's words and the call sends the API's booleans: `dono=companhia` is `company_stock=true`, `safra=sem-safra` is `without_harvest=true`, and `zerados=true` is `include_zero=true` (balances only). The finance parameters (each list's spec has its own table; the finance lists send `from` and `to` as dates, 6.2): `conta` (an account's id), `contrato`, `produtor`, `comprador`, `fornecedor`, `transportadora`, `parceiro`, `categoria` (in finance, a category's id), `produto`, `safra`, `situacao`, `tipo` (a contract's kind, `purchase` or `sale`; a category's, `expense` or `income`), `pagamento` (a modality: `term`, `on_fixation`, `on_delivery`), `sentido` (`in` or `out`), `origem` and `origem_id` (where a conta came from), `ticket` (a ticket's id), and `periodo`, `de`, `ate` with the due-date presets of 6.2. Batch 1 adds: `imposto` (a withheld tax's id, `withholdings.md`), `corretor` (a broker's partner id, in the commissions and the contracts), `corretagem` (a brokerage's id, a chip in the commissions), `ativo` (`true` or `false`, in the registry of taxes), `numero` (a contract's whole number, in the contracts list), and `etapa` (6.20); `contrato` also filters the commissions, and `tipo` (an API value of a partner type, `broker`) is read by the partner form to check that type when it opens.

The fiscal parameters (each list's spec has its own table): `sentido` (`issued` or `received`), `especie` (`nfe`, `cte`, `other`), `situacao` (`processing`, `authorized`, `rejected`, `denied`, `canceled`), `documento` (a CPF or CNPJ without punctuation), `operacao` and `operacao_id` (the operation a note belongs to; in the tax rules, `operacao` is the operation of the rule), `perfil` (a tax profile's id) and `destino` (`in_state` or `out_of_state`) in the rules, `origem` (`derived` or `set`) and `perfil` in the partners' profiles, `fiscal` (`true` or `false`) in the products' fiscal data, `retorno` also in the attach form, and `certificado=enviar` on `/fiscal/perfil` (opens the certificate dialog). The purge pages use `pedido` (the id of the purge request awaiting its code) on `/companhia/apagar`.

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
