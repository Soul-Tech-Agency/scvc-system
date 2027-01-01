# Registro de alterações

**Route:** `/auditoria/alteracoes` · **Layout:** App · **Users:** the owner and the manager who need to know who changed what; read-only for everyone · **Permission to open:** owner or `change_record:read`

Rules: `backend/crates/audit/CLAUDE.md` (ChangeRecord, Records are never edited or deleted, Anonymization, Usecases: get / list, Retention), `backend/docs/gateways-and-audit.md` (Audit). Patterns: `design-system.md` 6.1, 6.2 (period), 6.6, 7.4 (seconds), 8, 9.

## Purpose

Answer "who changed this, and when". Every change to data in the company is a row: who did it (a person, an integration key, or the system), what they did, to which record, and when. The detail (`change-record.md`) shows what changed.

The records cannot be edited or deleted. When a person or a partner is erased from the system, their personal data in old records becomes "anonimizado", but the record stays. Reading the audit is audited too, and the page says so.

Not on this screen, on purpose: the records that have no company (sign-up, login, a person's own profile, a contact change). They are only for the platform's admins, who do not exist yet (audit "Pending"); the API does not return them.

## Layout

```
+------------------------------------------------------------------------------+
| Registro de alterações                                                       |
| 1.248 registros                                                              |
| Quem mudou o quê, e quando. Os registros não podem ser editados nem          |
| apagados. Consultar esta página também fica registrado.                      |
|                                                                              |
| [ Período: Últimos 7 dias v ] [ Quem fez: Todos v ] [ Registro: Todos v ]    |
| [ Ação: Todas v ] [ Assistente: Todos v ]  Limpar filtros                                           |
| +--------------------------------------------------------------------------+ |
| | O que foi feito          Quem fez        Registro                Quando  | |
| |--------------------------------------------------------------------------| |
| | Alteração de parceiro    Ana Souza       Parceiro                         | |
| |                                          João da Silva  14/10/2026 14:30:07 | |
| | Registro de movimento    Automação da balança  Movimento  14/10/2026 14:12:55 | |
| | Cadastro de produto      Lauro Tavares (Você)  Produto                    | |
| |                                          Diesel S10     14/10/2026 09:02:41 | |
| +--------------------------------------------------------------------------+ |
| 1–20 de 1.248      Linhas por página [20 v]        < Anterior 1 2 3 Próxima > |
+------------------------------------------------------------------------------+
```

Phone (360 px): the period and "Quem fez" inline, the other three inside a "Filtros" sheet (6.2: three or more filters go into a `Sheet`); each row is a list item: the action as a link on the first line, "Quem fez" and the date below in `text-muted-foreground`, the record (entity and name) on the last line.

## Components

`PageHeader`, `FilterBar` (`PeriodFilter`, comboboxes), `DataTable` with `mobileRow` and the pager, `Badge` (outline, "Você"), `DateTime` (with seconds), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`.

## Filters

The default view is the last 7 days, newest first (the API's order is `occurred_at DESC, id DESC`), 20 per page. A change in a filter goes back to page 1.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Período | "Período: Últimos 7 dias" | the presets of 6.2; default Últimos 7 dias | `periodo`, `de`, `ate` | `from`, `to` (ISO 8601 with offset, both optional, both included; 6.2) |
| Quem fez | "Quem fez: Todos" | Todos; Você; the company's members by name; the integration keys by name. Searchable; each option has a hint ("Pessoa" or "Chave de integração") | `quem` (the id) | `actor_id`: for a person it is the **user's** id (`user_id` of the member, not the member's `id`), for a key the key's id |
| Registro | "Registro: Todos" | Todos; the kinds of record, in the business's words (table below). Searchable | `entidade` (the API's value, `partner`) | `entity` |
| Ação | "Ação: Todas" | Todas; the actions, grouped by kind of record. With a kind chosen, only its actions. Choosing another kind clears the action when it does not belong to the new kind. The one action that belongs to several kinds is `audit.records.anonymize` ("Anonimização de dados pessoais"): the record's kind is that of what was erased, so it is offered under Conta de acesso, Parceiro, and Companhia | `acao` (the API's value, `party.partner.update`) | `action` |
| Assistente | "Assistente: Todos" | Todos; the assistant connections the viewer can see, each as "{membro} · {assistente}" with the hint "conectado em {data}" (the API returns only active connections). Searchable ("Buscar assistente"; small texts as in `change-records.md`). Source: `GET /assistant-connections?view=company` for the owner, `view=own` for anyone else, `per_page=100` (`auth_assistant_connection_list`); the member's name comes from `GET /members` matched by `user_id`, as in `assistant-connections.md`. A viewer who is not the owner sees only his own connections | `assistente` (the connection's id) | `assistant_connection_id` (uuid, optional; `openapi.json`) |
| (chip) Um registro | "Só este registro" with an `X` | none; it appears only when the page is opened from a record ("Ver histórico") | `registro` | `entity_id` |
| (chip) Uma requisição | "Só esta requisição" with an `X` | none; it appears only when the page is opened from a record's detail | `requisicao` | `request_id` |

When `registro` or `requisicao` is in the URL and `periodo` is not, no period is sent, so the whole history of that record shows (the period is optional in the API; Q22 in `design-system.md`, 14.1). The links of a request ("Ver as outras alterações desta mesma requisição", "Ver as alterações feitas por esta requisição") carry the period: the 7 days before and after the record's day. A change of the same request recorded more than 7 days later shows only when the period is widened. Choosing a period afterwards applies it.

**"Assistente" (what the assistant did).** Answers "o que o assistente de {membro} fez" (AC-40): the list keeps only the records made through that connection. It is independent of "Quem fez", which stays the member (P-4: the member is the actor); using both narrows further. The options are the **active** connections only (the API omits revoked ones). When `assistente` in the URL is not among the options the viewer can load (a revoked connection, a link kept from before, or a connection of another member seen by a non-owner), the closed control reads "Assistente: Conexão encerrada" (the list still filters by it, "Todos" clears it; never shown while the list is loading), because the records of a past connection stay. "Limpar filtros" clears it. Rows made through an assistant carry the mark described under "Quem fez".

"Quem fez" gets its options from the members list (`GET /members`, `member:read`; the option's value is the member's `user_id`) and the keys list (`GET /integration-keys`, `integration_key:read`); a viewer without one of those permissions simply sees fewer options. The API has no list of actors, and the names in the rows come from the records themselves (below), so these two lists only feed the filter. The system (jobs and the handlers of events) has no id, so it can not be filtered; it still appears in the rows. The text filters `entidade` and `acao` are exact matches (the API compares the whole value), so they are comboboxes over the registry and never free text.

**What the closed control and the open list say.**

- **An actor the screen does not know.** When `quem` in the URL is not "Você", is not in the members and keys the viewer can read, and is not in the rows on the screen, the closed control reads "Quem fez: Pessoa não encontrada" (the list still filters by it, and "Todos" clears it). While the two lists are loading the control shows a loading state, never this text. It happens with a link kept from before, or when the viewer lacks `member:read` and `integration_key:read` and the actor is not in the page.
- **The comboboxes of the audit lists** ("Quem fez", "Registro", "Ação" here, and "Resultado" in `request-records.md`) share their small texts: the search field is labelled "Buscar {filtro em minúsculas}" ("Buscar quem fez", "Buscar registro", "Buscar ação", "Buscar resultado"); a search with no match says "Nada encontrado."; the count a screen reader hears, announced politely when the list changes, is "1 opção" or "12 opções". The first option is "Todos" ("Todas" for "Ação"), and it is not listed while the person types a search. On phones the list opens as a bottom sheet titled with the filter's name (6.12). The words are generic on purpose: "Quem fez" and "Ação" are not nouns that could take "Nenhum … encontrado.", so this is the one place where the audit does not use the "Nenhum {nome} encontrado." of the pickers.

### Names in the registry

The kinds of record and the actions are shown in words. A registry in `features/audit/lib/audit-labels.ts` holds them; each module's spec adds its rows (as for permissions in 6.10). A code that is not in the registry is shown as it came, so a new action never breaks the screen and is still filterable once it appears in the data.

**The entity labels are keyed by module and entity,** not by the entity alone, because two modules may share a name: `settings` is "Configurações do financeiro" for `finance` and "Configurações dos pedidos de compra" for `procurement`. The row's label comes from the module in its action (`procurement.settings.update`). The API's `entity` filter knows only the entity, so the "Registro" filter lists a shared name once ("Configurações") and matches both.

| `entity` | Label |
|---|---|
| `partner` | Parceiro |
| `partner_payment_account` | Conta para pagamento do parceiro |
| `partner_document` | CPF ou CNPJ do parceiro |
| `partner_tax_profile` | Perfil fiscal do parceiro |
| `partner_credit` | Crédito do cliente |
| `member` | Membro |
| `company` | Companhia |
| `company_link` | Vínculo entre fazenda e cerealista |
| `company_export` | Exportação dos dados |
| `integration_key` | Chave de integração |
| `assistant_authorization` | Pedido de acesso do assistente |
| `assistant_connection` | Conexão do assistente |
| `assistant_confirmation` | Gravação pedida pelo assistente |
| `product` | Produto |
| `product_tax` | Dados fiscais do produto |
| `quality_standard` | Padrão de classificação |
| `harvest` | Safra |
| `movement` | Movimento |
| `grain_debt_action` | Dívida de grão |
| `company_purge_request` | Pedido para apagar a companhia |
| `delivery` | Mensagem enviada |
| `scale` | Balança |
| `ticket` | Ticket |
| `participant_alias` | Código de participante da balança |
| `product_alias` | Código de produto da balança |
| `discount_alias` | Código de desconto da balança |
| `account` | Conta bancária ou caixa |
| `account_offer` | Conta oferecida a outra companhia |
| `account_period_close` | Fechamento do mês de uma conta |
| `month_close` | Fechamento do mês no financeiro |
| `account_close_settings` | Configurações do fechamento |
| `bank_statement` | Extrato bancário |
| `statement_match` | Conciliação do extrato |
| `card` | Cartão |
| `card_entry` | Lançamento na fatura |
| `card_bill_payment` | Pagamento de fatura |
| `card_label` | Cartão de outra pessoa |
| `transaction` | Lançamento |
| `transfer` | Transferência |
| `title` | Conta a pagar ou a receber |
| `settlement` | Baixa |
| `offset` | Compensação entre contas |
| `intercompany_payment` | Pagamento com conta de outra companhia |
| `intercompany_refund` | Reembolso entre companhias |
| `intercompany_settlement` | Não cobrado entre companhias |
| `sharing_link` | Vínculo para contas entre companhias |
| `shareholder_bill_mark` | Conta paga em nome do sócio |
| `shareholder_reference_price` | Preço de referência do sócio |
| `document` | Documento |
| `document_link` | Ligação do documento |
| `contract` | Contrato |
| `contract_attachment` | Via assinada do contrato |
| `fixation` | Fixação |
| `contract_link` | Ligação entre contratos |
| `purchase` | Compra de grão |
| `sale` | Venda |
| `withdrawal` | Retirada |
| `company_withdrawal` | Retirada da companhia |
| `input_purchase` | Compra de insumos |
| `freight` | Frete |
| `board_price` | Lousa |
| `category` | Categoria |
| `withholding_tax` | Imposto retido |
| `producer_withholding` | Impostos retidos do produtor |
| `partner_contract` | Contrato de sócio |
| `partner_contract_attachment` | Anexo do contrato de sócio |
| `service_contract` | Contrato de prestação de serviço |
| `service_contract_attachment` | Anexo do contrato de serviço |
| `service_statement` | Medição de serviço |
| `waiver_shortfall_charge` | Cobrança de isenção excedida |
| `settings` (`finance`) | Configurações do financeiro |
| `settings` (`procurement`) | Configurações dos pedidos de compra |
| `harvest_closing` | Fechamento de safra |
| `employee_payment` | Pagamento a funcionário |
| `scheduled_salary_launch` | Salário do mês |
| `purchase_request` | Pedido de compra |
| `quote` | Cotação |
| `quote_file` | Arquivo da cotação |
| `invoice` | Nota fiscal |
| `invoice_import` | Importação de notas |
| `invoice_import_file` | Arquivo da importação de notas |
| `number_voiding` | Inutilização de número |
| `fiscal_profile` | Perfil fiscal da companhia |
| `certificate` | Certificado digital |
| `tax_profile` | Perfil fiscal de cliente |
| `tax_rule` | Regra fiscal |
| `payroll_run` | Folha de pagamento |
| `payroll_allocation` | Rateio da folha |
| `payroll_guide` | Guia da folha |
| `payroll_import` | Importação da folha |
| `charge_profile` | Encargos da folha |
| `cost_center` | Setor da folha |
| `provision_opening` | Saldo inicial das provisões |
| `revenue_code` | Código de receita |
| `rubric` | Rubrica |
| `area` | Área |
| `sector` | Setor |
| `task` | Tarefa |
| `task_step` | Passo da tarefa |
| `task_comment` | Comentário da tarefa |
| `task_file` | Arquivo da tarefa |
| `observation` | Observação |
| `attachment` | Foto ou vídeo |
| `routine` | Rotina |
| `routine_run` | Execução da rotina |
| `report_settings` | Destinatários do relatório |
| `daily_report` | Relatório do dia enviado |
| `employee` | Funcionário |
| `time_punch` | Marcação de ponto |
| `time_punch_adjustment` | Ajuste de ponto |
| `time_sheet_closing` | Mês fechado |
| `property` | Propriedade |
| `field` | Talhão |
| `planting` | Plantio |
| `application` | Aplicação |
| `harvest_record` | Colheita |
| `machine` | Máquina |
| `dryer` | Secador |
| `silo` | Silo |
| `shift` | Turno de secagem |
| `reading` | Leitura da secagem |
| `drying_cost_items` | O que entra no custo da secagem |
| `dashboard` | Dashboard |
| `template` | Modelo de formulário |
| `issued_form` | Formulário emitido |
| `camera` | Câmera |
| `camera_stream_event` | Evento da transmissão da câmera |
| `user` | Conta de acesso (the entity of an anonymization of a person; `audit.records.anonymize`, which is also recorded with `partner` and `company` as the entity when a partner or a company is erased) |

An action is `<module>.<entity>.<usecase>`. Its label is "{noun of the usecase} de {entity in lowercase}":

| Usecase | Noun |
|---|---|
| `register`, `create` | Cadastro |
| `update` | Alteração |
| `remove` | Remoção |
| `purge` | Apagamento |
| `reverse` | Estorno |
| `confirm` | Confirmação |
| `cancel` | Cancelamento |
| `repost` | Relançamento |
| `reopen` | Reabertura |
| `restore` | Restauração |
| `send` | Envio |

("Cadastro de parceiro", "Alteração de membro", "Remoção de chave de integração", "Apagamento de produto".) The ones that read badly that way, or that are not a plain usecase, are written out. `ACTION_LABELS` in the registry is the whole list; these are the ones the specs name:

| Action | Label |
|---|---|
| `inventory.movement.register` | Registro de movimento |
| `inventory.movement.reverse` | Estorno de movimento |
| `inventory.residue_setting.update` | Alteração do produto do resíduo (the entity is the grain product) |
| `party.company_purge_request.register` | Pedido para apagar a companhia |
| `party.company_purge_request.confirm` | Confirmação do pedido para apagar a companhia |
| `party.company_purge_request.cancel` | Cancelamento do pedido para apagar a companhia |
| `party.company_purge_request.start` | Início do apagamento da companhia |
| `party.company.purge` | Apagamento da companhia |
| `notification.delivery.register` | Mensagem enviada |
| `audit.records.anonymize` | Anonimização de dados pessoais |
| `weighing.ticket.register` | Recebimento de ticket |
| `weighing.ticket.update` | Correção de ticket |
| `weighing.ticket.revert` | Desfazer lançamento de ticket |
| `weighing.ticket.request_stock` | Envio de ticket ao estoque |
| `weighing.ticket.apply_stock_result` | Resposta do estoque sobre o ticket |
| `finance.title.not_charged` | Não cobrado em conta |
| `finance.title.not_charged_reverse` | Estorno de Não cobrado |
| `finance.intercompany_settlement.create` | Não cobrado entre companhias |
| `finance.intercompany_settlement.reverse` | Estorno de Não cobrado entre companhias |
| `weighing.participant_alias.update` | Vínculo de código de participante |
| `weighing.product_alias.update` | Vínculo de código de produto |
| `finance.settlement.register` | Baixa de conta |
| `finance.settlement.remove` | Estorno de baixa |
| `finance.account.transfer` | Transferência entre contas |
| `finance.contract.close` | Encerramento de contrato |
| `finance.contract_advance.register` | Registro de adiantamento de contrato (the entity is the contract) |
| `finance.contract_advance.reverse` | Estorno de adiantamento de contrato (the same) |
| `finance.sale.cancel` | Cancelamento de venda |
| `finance.withdrawal.cancel` | Não cobrança de retirada |
| `finance.settings.update` | Alteração das configurações do financeiro (when it changes the sócios or the terms, the record names the sócios before and after as subjects) |
| `finance.settings.set_farm` | Escolha do sócio de uma fazenda (fields "Fazenda", its name, and "Parceiro", empty for "pelo CPF"; both sócios are subjects) |
| `finance.harvest_closing.close` | Fechamento de safra |
| `finance.harvest_closing.reopen` | Reabertura de fechamento |
| `finance.employee_payment.register` | Registro de pagamento a funcionário |
| `finance.employee_payment.cancel` | Cancelamento de pagamento a funcionário |
| `procurement.purchase_request.choose` | Escolha de loja |
| `procurement.purchase_request.undo_choice` | Escolha desfeita |
| `procurement.purchase_request.approve` | Aprovação da compra |
| `procurement.purchase_request.reject` | Compra não aprovada |
| `procurement.purchase_request.buy` | Compra marcada |
| `procurement.purchase_request.undo_buy` | Compra desfeita |
| `procurement.purchase_request.record_expense` | Despesa registrada |
| `procurement.settings.update` | Alteração das configurações dos pedidos de compra |
| `procurement.company_purged` | Apagamento dos dados dos pedidos de compra |
| `monitoring.camera.rotate_key` | Nova chave de câmera |
| `monitoring.camera_stream_event.register` | Evento da transmissão da câmera (the record never holds the camera's IP, Q-P1) |
| `monitoring.camera_stream_event.prune` | Limpeza dos eventos da transmissão das câmeras |
| `monitoring.company_removed` | Remoção das câmeras da companhia |
| `monitoring.company_purged` | Apagamento dos dados das câmeras |
| `tasks.task.change_status` | Mudança de status de tarefa |
| `tasks.task.seen` | Tarefa marcada como vista |
| `tasks.routine_run.conclude` | Conclusão da execução da rotina |
| `tasks.routine_run.create_due` | Execuções das rotinas criadas (by the system, one record per company and pass, with how many) |
| `tasks.daily_report.send` | Envio do relatório do dia |
| `staff.employee.register` | Cadastro de funcionário |
| `staff.employee.update` | Alteração de funcionário |
| `staff.employee.terminate` | Desligamento de funcionário |
| `staff.employee.remove` | Remoção de funcionário |
| `staff.employee.change_kind` | Mudança do tipo de funcionário |
| `staff.employee.invite` | Convite para bater o ponto |
| `staff.employee.show_account_name` | Nome da conta visto para liberar o ponto |
| `staff.employee.work_schedule_set` | Alteração do horário previsto |
| `staff.employee.work_schedule_remove` | Remoção do horário previsto |
| `staff.employee.absence_register` | Registro de ausência |
| `staff.employee.absence_remove` | Remoção de ausência |
| `staff.employee.salary_set` | Salário informado ou alterado |
| `staff.employee.salary_raise` | Novo valor do salário |
| `staff.employee.salary_stop` | Salário parou de ser lançado |
| `staff.employee.salary_resume` | Salário voltou a ser lançado |
| `staff.employee.salary_launch` | Salário do mês lançado |
| `staff.employee.salary_launch_edit` | Correção do salário do mês |
| `staff.employee.salary_launch_cancel` | Cancelamento do salário do mês |
| `staff.employee.salary_launch_settled` | Próximos salários lançados após o pagamento |
| `staff.employee.salary_launch_amount` | Resposta do financeiro sobre o valor do salário |
| `staff.employee.salary_launch_amount_resent` | Valor do salário enviado de novo ao financeiro |
| `staff.time_punch.register` | Registro de ponto |
| `staff.time_punch.change` | Alteração de marcação |
| `staff.time_punch.disregard` | Marcação desconsiderada |
| `staff.time_punch.check_role` | Entrada ou Saída conferida |
| `staff.time_sheet_closing.register` | Fechamento do mês |
| `staff.time_sheet_closing.reopen` | Reabertura do mês |
| `staff.partner_purged` | Dados do parceiro apagados dos funcionários |
| `staff.company_purged` | Apagamento dos dados dos funcionários |
| `staff.salary_launch_run` | Rotina que lança os salários |
| `staff.termination_run` | Rotina que avisa os desligamentos |
| `farming.application.cancel` | Cancelamento de aplicação |
| `farming.application.resend` | Aplicação lançada de novo |
| `farming.application.apply_stock_result` | Resposta do estoque à aplicação |
| `<module>.company_purged`, `<module>.partner_purged`, `<module>.product_purged` (a subscriber that erased or unlinked data) | one name per module: "Apagamento dos dados do estoque", "Dados do parceiro apagados dos tickets" |

Every action, kind of record, and saved field of every module has a name. `features/audit/lib/server-names.test.ts` reads the Rust files that write the history (the use cases and services of each module, and what `infra/` and `app/` write) to keep it so: a new one without a name fails there, and the message says the file where the name goes. It leaves out what no company's history shows (signing in, a person's own account, clean-ups, the purge of a company). It can't see the codes inside a value: those are added by hand (`change-record.md`, "Codes in words").

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| O que foi feito | the action in words, as a link to `/auditoria/alteracoes/{id}` | left | `action` |
| Quem fez | see below | left | `actor_kind`, `actor_id` |
| Registro | the kind of record in words; below it, in `text-muted-foreground`, the record's name when the saved data has one (`after.name`, else `before.name`: a partner, a product, a harvest), or "Dado anonimizado" when that value was anonymized, or "Dado restrito" when it came as `[restricted]` | left | `entity`, `before`, `after` |
| Quando | `DateTime` with seconds | right, `tabular-nums` | `occurred_at` |

**Quem fez:**

| `actor_kind` | Shows |
|---|---|
| `user` | `actor_name` (Q18, decided), with the outline `Badge` "Você" when `actor_id` is the viewer's user id (`GET /me`). A person who left the company still has a name, because the name is the user's. `actor_name` is `null` only when the account was removed or erased: "Conta removida", with the `title` "A conta desta pessoa foi removida do sistema." |
| `integration` | `actor_name` (the key's name, revoked keys included); without it, "Chave de integração" |
| `system` | "Sistema" |
| `anonymous` | "Sem login" (not expected in a company's records) |

**"via assistente".** When `assistant_connection_id` is not null, the "Quem fez" cell adds, after the name (and the "Você" badge), a `Badge` `outline` with the `Bot` icon (decorative) and the text "via assistente". The cell's accessible name reads "{actor_name} (via assistente)": the mark is text, never only an icon or color (AC-9, AC-12, AC-40). The member stays the actor (P-4): name, "Você" and the "Quem fez" filter do not change. API field: `assistant_connection_id` (`ChangeRecordData`, `RequestRecordData`, `RequestRecordSummaryData`).

The row never shows an id. The order is the API's.

## Row actions

None in a menu: the first column is the link, and the detail has the related links.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the list; change filters or page | changes the URL, then the query | `GET /change-records?page=&per_page=&from=&to=&actor_id=&action=&entity=&entity_id=&request_id=&assistant_connection_id=` (`audit_change_record_list`) → `{ data, meta }`, newest first (`occurred_at`, then `id`). Errors: 422 `invalid` on `to` when it is before `from`; 400 `bad_request` for a time without its offset; 403 without `change_record:read` |
| Limpar filtros | clears `quem`, `entidade`, `acao`, `assistente`, `registro`, `requisicao`; the period goes back to Últimos 7 dias; page 1 | same list call |
| Open a record | goes to its detail | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty (no filter but the default period) | `Empty` with icon `History`, title "Nenhuma alteração neste período", text "Quando alguém cadastrar, alterar ou remover algo, o registro aparece aqui. Escolha um período maior para ver mais.", button "Mudar o período" (opens the period popover) |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum registro corresponde ao período e aos filtros escolhidos. Confira o período ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| Loaded | the rows; the count under the title ("1.248 registros", "1 registro") |

## Responsive

360 px as above. The primary area has no button (the page only reads). From 768 px the four columns show; between 768 and 1023 px "Registro" goes below "O que foi feito" in the same cell, so the table keeps three columns.

## Accessibility

- Table `caption` "Registros de alterações"; the first column is the link; the last column header "Quando" is a real `th`. The result count changes with the filters and is announced politely ("21 registros encontrados").
- The comboboxes are labelled by their visible name ("Quem fez", "Registro", "Ação"), have a listbox and arrow keys; the chips have a button named "Remover o filtro: só este registro".
- The anonymized values are text ("Dado anonimizado"), not a blank, and have the icon `EyeOff` as a second signal.
- The restricted values are text ("Dado restrito"), not a blank, and have the icon `Lock` as a second signal.

## Acceptance criteria covered

None (no feature spec). Derived from the audit module: owner or `change_record:read` can list; only the company's records; newest first; the filters are a period, `actor_id`, `action`, `entity`, `entity_id`, and `request_id`; there is no way to edit or delete a record; anonymized values are shown as such.

## Open points

- The route, the parameters, and the fields are confirmed in `openapi.json` (`ChangeRecordData`: `id`, `request_id`, `actor_kind`, `actor_id`, `actor_name`, `action`, `entity`, `entity_id`, `before`, `after`, `occurred_at`, `anonymized_at`). Names of people (Q18) and the optional period (Q22) were answered by the API (`design-system.md`, 14.1).
- The records without a company (sign-up, login, a person's own profile, a contact change) are not returned, so a viewer never sees them here.
- `notification.delivery.register` records one row per message sent, for each person, including every login code (the code itself is never saved). If those rows have a company, they fill this list. The screen shows what the API returns; if it becomes noise, the answer is a default filter or hiding that action in the API, a decision for the product owner.
- The saved `before` and `after` are the entity's state as each module builds it; their shape is not in the docs. The detail shows them generically (`change-record.md`) and each module's spec may add the labels of its fields.
- The foundation lists (partners, members, keys) can add "Ver histórico" to their row menus, linking here with `entidade` and `registro` (6.1). The lists of `tasks` link with `entidade=task`, `observation`, `routine`, `sector`, or `area`; `staff` with `employee`; `procurement` with `purchase_request`; `farming` and `drying` with `field`, `property`, `planting`, `application`, `harvest_record`, `dryer`, `silo`, or `shift`. The harvest screens do not link "Ver histórico" yet; if wanted, the closing's page links `entidade=harvest_closing&registro={id}`.

## Open points (assistant filter)

- **Revoked connections in the filter.** `GET /assistant-connections` returns only connections **not revoked** (`openapi.json`), so the "Assistente" options are the active ones. The records of a revoked connection stay in the audit; they are reached by the link "Ver tudo desta conexão" of a record's detail (`assistente` in the URL), and the closed control then reads "Assistente: Conexão encerrada". Recommendation to backend (not required for F5): a list that includes revoked connections (with `revoked_at`) would let the filter label them "revogada em {data}".
- **One company per record (ADR 0005, AC-52).** The records and the "Assistente" filter show only what the assistant did **in this company**: the connection's other companies never appear, no option or row names them, and "Ver tudo desta conexão" lists this company's records only. A request refused because it named a company outside the connection is recorded with no company, so it is not here (the member's own records keep it). Removing a company from a connection is recorded under that company (`auth.assistant_connection.remove_company`); ending a whole connection is recorded once under each company it had. The labels of these two actions in the registry (`audit-labels.ts`) are proposed as "Remoção de empresa do assistente" and "Revogação do assistente" (PO to confirm).
