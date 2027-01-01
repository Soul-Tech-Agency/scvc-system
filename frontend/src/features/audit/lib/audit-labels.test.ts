import { describe, expect, it } from "vitest";

import {
  actionEntities,
  actionFitsEntity,
  actionLabel,
  actionOptions,
  entityLabel,
  entityOptions,
  foundCountText,
  recordCountText,
} from "./audit-labels";

describe("audit labels", () => {
  it("names the kinds of record and falls back to the code", () => {
    expect(entityLabel("partner")).toBe("Parceiro");
    expect(entityLabel("integration_key")).toBe("Chave de integração");
    expect(entityLabel("user")).toBe("Conta de acesso");
    expect(entityLabel("exemplo")).toBe("exemplo");
    expect(entityLabel("constructor")).toBe("constructor");
  });

  it("names the settings by the module of the action", () => {
    expect(entityLabel("settings", "finance.settings.update")).toBe("Configurações do financeiro");
    expect(entityLabel("settings", "procurement.settings.update")).toBe("Configurações dos pedidos de compra");
    expect(actionLabel("finance.settings.set_farm")).toBe("Escolha do sócio de uma fazenda");
    expect(actionFitsEntity("finance.settings.set_farm", "settings")).toBe(true);
    expect(entityOptions().filter((option) => option.value === "settings")).toEqual([
      { value: "settings", label: "Configurações" },
    ]);
  });

  it("composes an action from the usecase noun and the kind of record", () => {
    expect(actionLabel("party.partner.register")).toBe("Cadastro de parceiro");
    expect(actionLabel("party.member.update")).toBe("Alteração de membro");
    expect(actionLabel("party.partner_payment_account.update")).toBe("Alteração de conta para pagamento do parceiro");
    expect(actionLabel("auth.integration_key.remove")).toBe("Remoção de chave de integração");
    expect(actionLabel("inventory.product.purge")).toBe("Apagamento de produto");
    expect(actionLabel("weighing.ticket.repost")).toBe("Relançamento de ticket");
    expect(actionLabel("finance.service_contract.reopen")).toBe("Reabertura de contrato de prestação de serviço");
    expect(actionLabel("procurement.quote_file.send")).toBe("Envio de arquivo da cotação");
  });

  it("uses the written-out names first", () => {
    expect(actionLabel("inventory.movement.register")).toBe("Registro de movimento");
    expect(actionLabel("party.company.purge")).toBe("Apagamento da companhia");
    expect(actionLabel("weighing.ticket.update")).toBe("Correção de ticket");
    expect(actionLabel("weighing.ticket.do_not_post")).toBe("Marcado “Não lançar”");
    expect(actionLabel("weighing.ticket.do_not_post_undone")).toBe("“Não lançar” desfeito");
    expect(actionLabel("weighing.ticket.do_not_post_moved")).toBe("Saída passou para outro ticket");
    expect(actionLabel("weighing.ticket.single_discount_approved")).toBe("Desconto conferido");
    expect(actionLabel("weighing.ticket.possible_duplicate")).toBe("Esperando conferência de duplicado");
    expect(actionLabel("weighing.ticket.note_has_purchase")).toBe("Ticket fora do estoque: nota com compra de insumos");
    expect(actionLabel("weighing.ticket.manual_approved")).toBe("Ticket manual aprovado");
    expect(actionLabel("weighing.ticket.manual_refused")).toBe("Ticket manual recusado");
    expect(actionLabel("finance.withdrawal.cancel")).toBe("Não cobrança de retirada");
    expect(actionLabel("finance.company_withdrawal.update")).toBe("Motivo da retirada da companhia");
    expect(actionLabel("finance.company_withdrawal.apply_movement")).toBe("Retirada da companhia desfeita");
    expect(actionLabel("audit.records.anonymize")).toBe("Anonimização de dados pessoais");
    expect(actionLabel("party.partner_document.register")).toBe("Cadastro de CPF ou CNPJ do parceiro");
    expect(actionLabel("printable_forms.template.draft.start")).toBe("Rascunho de modelo de formulário iniciado");
    expect(actionLabel("weighing.partner_purged")).toBe("Dados do parceiro apagados dos tickets");
  });

  it("names the partner contract attachment load change (ADR 0019 Note 4, S1c-5)", () => {
    expect(actionLabel("finance.partner_contract_attachment.update")).toBe("Alteração de anexo do contrato de sócio");
    expect(actionLabel("finance.partner_contract_attachment.create")).toBe("Envio de anexo do contrato de sócio");
    expect(actionLabel("finance.partner_contract_attachment.remove")).toBe("Remoção de anexo do contrato de sócio");
    expect(actionOptions("partner_contract_attachment").map((option) => option.value)).toEqual([
      "finance.partner_contract_attachment.create",
      "finance.partner_contract_attachment.update",
      "finance.partner_contract_attachment.remove",
    ]);
    expect(entityLabel("partner_contract_attachment")).toBe("Anexo do contrato de sócio");
    expect(actionFitsEntity("finance.partner_contract_attachment.update", "partner_contract_attachment")).toBe(true);
  });

  it("names the finance corrections and the transfer record (ADR 0022 Decision 6)", () => {
    expect(entityLabel("transfer")).toBe("Transferência");
    expect(actionLabel("finance.transaction.update")).toBe("Correção de lançamento");
    expect(actionLabel("finance.transfer.update")).toBe("Correção de transferência");
    expect(actionLabel("finance.settlement.update")).toBe("Correção de baixa");
    expect(actionFitsEntity("finance.transfer.update", "transfer")).toBe(true);
    expect(actionOptions("transfer").map((option) => option.value)).toEqual(["finance.transfer.update"]);
    expect(actionOptions("settlement").map((option) => option.value)).toEqual([
      "finance.settlement.register",
      "finance.settlement.update",
      "finance.settlement.remove",
      "finance.settlement.remove_wrong_data",
    ]);
    expect(actionOptions("intercompany_payment").map((option) => option.value)).toContain(
      "finance.intercompany_payment.remove_wrong_data",
    );
    expect(actionOptions("transaction").map((option) => option.value)).toEqual([
      "finance.transaction.register",
      "finance.transaction.update",
      "finance.transaction.remove",
    ]);
  });

  it("names the advances of a contract, offered with the contract's own actions", () => {
    expect(actionLabel("finance.contract_advance.register")).toBe("Registro de adiantamento de contrato");
    expect(actionLabel("finance.contract_advance.reverse")).toBe("Estorno de adiantamento de contrato");
    expect(actionFitsEntity("finance.contract_advance.register", "contract")).toBe(true);
    expect(actionOptions("contract").map((option) => option.value)).toEqual([
      "finance.contract.register",
      "finance.contract.update",
      "finance.contract.close",
      "finance.contract.remove",
      "finance.contract.restore",
      "finance.contract.reopen",
      "finance.contract.tolerate",
      "finance.contract.tolerance_percent",
      "finance.contract.tolerance_remove",
      "finance.contract.notice_seen",
      "finance.contract_advance.register",
      "finance.contract_advance.link",
      "finance.contract_advance.reverse",
      "finance.contract_advance.deduct",
      "finance.contract_advance.undo_deduction",
      "finance.contract_advance.give_back",
      "finance.contract_advance.undo_return",
    ]);
  });

  it("names what is decided about a broker's returned commission, a change of the broker", () => {
    expect(actionLabel("finance.broker_debit.confirm")).toBe("Devolução de corretor confirmada");
    expect(actionLabel("finance.broker_debit.decline")).toBe("Devolução de corretor recusada");
    expect(actionFitsEntity("finance.broker_debit.confirm", "partner")).toBe(true);
  });

  it("names the choice of a grain's residue product, offered with the product's own actions", () => {
    expect(actionLabel("inventory.residue_setting.update")).toBe("Alteração do produto do resíduo");
    expect(actionOptions("product").map((option) => option.value)).toEqual([
      "inventory.product.register",
      "inventory.product.update",
      "inventory.product.remove",
      "inventory.product.purge",
      "inventory.residue_setting.update",
    ]);
  });

  it("names a task marked as seen", () => {
    expect(actionLabel("tasks.task.seen")).toBe("Tarefa marcada como vista");
  });

  it("names the changes of an employee's expected hours and absences", () => {
    expect(entityLabel("employee")).toBe("Funcionário");
    expect(actionLabel("staff.employee.work_schedule_set")).toBe("Alteração do horário previsto");
    expect(actionLabel("staff.employee.work_schedule_remove")).toBe("Remoção do horário previsto");
    expect(actionLabel("staff.employee.absence_register")).toBe("Registro de ausência");
    expect(actionLabel("staff.employee.absence_remove")).toBe("Remoção de ausência");
  });

  it("names a note tied to its scale ticket and untied from it", () => {
    expect(actionLabel("fiscal.invoice.tie_ticket")).toBe("Nota ligada ao ticket");
    expect(actionLabel("fiscal.invoice.untie_ticket")).toBe("Nota desligada do ticket");
  });

  it("shows an unknown action as it came", () => {
    expect(actionLabel("exemplo.partner_purged")).toBe("exemplo.partner_purged");
    expect(actionLabel("exemplo.coisa.register")).toBe("exemplo.coisa.register");
    expect(actionLabel("party.partner.merge")).toBe("party.partner.merge");
  });

  it("knows the kind of record of each action", () => {
    expect(actionEntities("party.partner.update")).toEqual(["partner"]);
    expect(actionEntities("audit.records.anonymize")).toEqual(["user", "partner", "company"]);
    expect(actionEntities("finance.card_bill.pay")).toEqual(["card_bill_payment"]);
    expect(actionEntities("finance.card_bill.carry")).toEqual(["card_entry"]);
    expect(actionEntities("exemplo.coisa.register")).toEqual(["coisa"]);
    expect(actionEntities("weighing.partner_purged")).toEqual([]);
    expect(actionFitsEntity("audit.records.anonymize", "partner")).toBe(true);
    expect(actionFitsEntity("party.partner.update", "product")).toBe(false);
  });

  it("offers the kinds of record, plus the ones seen in the data", () => {
    const options = entityOptions(["exemplo", "partner", "exemplo"]);
    expect(options[0]).toEqual({ value: "partner", label: "Parceiro" });
    expect(options.filter((option) => option.value === "exemplo")).toEqual([{ value: "exemplo", label: "exemplo" }]);
  });

  it("offers the actions grouped by kind of record, only those of a chosen kind", () => {
    const all = actionOptions(null);
    expect(all.slice(0, 4).map((option) => option.label)).toEqual([
      "Cadastro de parceiro",
      "Alteração de parceiro",
      "Remoção de parceiro",
      "Apagamento de parceiro",
    ]);
    expect(actionOptions("movement").slice(0, 3)).toEqual([
      { value: "inventory.movement.register", label: "Registro de movimento" },
      { value: "inventory.movement.reverse", label: "Estorno de movimento" },
      { value: "inventory.movement.accept_reversal", label: "Aceite para desfazer entrada já usada" },
    ]);
    expect(actionOptions("user")).toEqual([
      { value: "audit.records.anonymize", label: "Anonimização de dados pessoais" },
    ]);
    const anonymize = { value: "audit.records.anonymize", label: "Anonimização de dados pessoais" };
    expect(actionOptions("partner")).toContainEqual(anonymize);
    expect(actionOptions("company")).toContainEqual(anonymize);
    expect(actionOptions(null).filter((option) => option.value === anonymize.value)).toHaveLength(1);
    expect(
      actionOptions("partner", [{ code: "weighing.partner_purged", entities: ["partner"] }]).at(-1),
    ).toEqual({ value: "weighing.partner_purged", label: "Dados do parceiro apagados dos tickets" });
  });

  it("counts the records", () => {
    expect(recordCountText(1)).toBe("1 registro");
    expect(recordCountText(1248)).toBe("1.248 registros");
    expect(foundCountText(1)).toBe("1 registro encontrado");
    expect(foundCountText(21)).toBe("21 registros encontrados");
  });
});

describe("assistant connection actions", () => {
  it("labels the removal of a company and the revocation of an assistant", () => {
    expect(actionLabel("auth.assistant_connection.remove_company")).toBe("Remoção de empresa do assistente");
    expect(actionLabel("auth.assistant_connection.revoke")).toBe("Revogação do assistente");
  });
});

describe("employees and the time clock", () => {
  it("names the kinds of record and the actions, offered by kind", () => {
    expect(entityLabel("time_sheet_closing")).toBe("Mês fechado");
    expect(actionLabel("staff.employee.register")).toBe("Cadastro de funcionário");
    expect(actionLabel("staff.employee.terminate")).toBe("Desligamento de funcionário");
    expect(actionLabel("staff.time_sheet_closing.reopen")).toBe("Reabertura do mês");
    expect(actionOptions("time_punch")).toEqual([
      { value: "staff.time_punch.register", label: "Registro de ponto" },
      { value: "staff.time_punch.change", label: "Alteração de marcação" },
      { value: "staff.time_punch.disregard", label: "Marcação desconsiderada" },
      { value: "staff.time_punch.check_role", label: "Entrada ou Saída conferida" },
    ]);
    expect(actionOptions("employee").every((option) => option.label !== option.value)).toBe(true);
    expect(actionFitsEntity("staff.employee.invite", "employee")).toBe(true);
  });
});

describe("camera records (CAM-AUD-01..06)", () => {
  it("names the camera kinds of record and actions", () => {
    expect(entityLabel("camera")).toBe("Câmera");
    expect(entityLabel("camera_stream_event")).toBe("Evento da transmissão da câmera");
    expect(actionLabel("monitoring.camera.register")).toBe("Cadastro de câmera");
    expect(actionLabel("monitoring.camera.rotate_key")).toBe("Nova chave de câmera");
    expect(actionLabel("monitoring.camera_stream_event.register")).toBe("Evento da transmissão da câmera");
    expect(actionLabel("monitoring.camera_stream_event.prune")).toBe("Limpeza dos eventos da transmissão das câmeras");
    expect(actionLabel("monitoring.company_removed")).toBe("Remoção das câmeras da companhia");
    expect(actionLabel("monitoring.company_purged")).toBe("Apagamento dos dados das câmeras");
  });
});
