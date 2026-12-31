import { formatCount } from "@/lib/formatters";

export type LabelOption = { value: string; label: string; description?: string };

export const FILTER_WIDTH = "md:w-56";
export const NOTHING_FOUND = "Nada encontrado.";

export const ENTITY_LABELS: Readonly<Record<string, string>> = {
  partner: "Parceiro",
  partner_payment_account: "Conta para pagamento do parceiro",
  member: "Membro",
  company: "Companhia",
  integration_key: "Chave de integração",
  product: "Produto",
  harvest: "Safra",
  movement: "Movimento",
  company_purge_request: "Pedido para apagar a companhia",
  delivery: "Mensagem enviada",
  scale: "Balança",
  ticket: "Ticket",
  participant_alias: "Código de participante da balança",
  product_alias: "Código de produto da balança",
  account: "Conta bancária ou caixa",
  card: "Cartão",
  transaction: "Lançamento",
  transfer: "Transferência",
  title: "Conta a pagar ou a receber",
  settlement: "Baixa",
  contract: "Contrato",
  fixation: "Fixação",
  contract_link: "Ligação entre contratos",
  purchase: "Compra de grão",
  sale: "Venda",
  withdrawal: "Retirada",
  company_withdrawal: "Retirada da companhia",
  input_purchase: "Compra de insumos",
  freight: "Frete",
  board_price: "Lousa",
  category: "Categoria",
  partner_contract_attachment: "Anexo do contrato de sócio",
  settings: "Configurações do financeiro",
  time_punch: "Marcação de ponto",
  time_sheet_closing: "Mês fechado",
  camera: "Câmera",
  camera_stream_event: "Evento da transmissão da câmera",
  user: "Conta de acesso",
  employee: "Funcionário",
};

export const USECASE_NOUNS: Readonly<Record<string, string>> = {
  register: "Cadastro",
  update: "Alteração",
  remove: "Remoção",
  purge: "Apagamento",
  reverse: "Estorno",
  confirm: "Confirmação",
  cancel: "Cancelamento",
  repost: "Relançamento",
};

export const ACTION_LABELS: Readonly<Record<string, string>> = {
  "inventory.movement.register": "Registro de movimento",
  "inventory.movement.reverse": "Estorno de movimento",
  "inventory.movement.accept_reversal": "Aceite para desfazer entrada já usada",
  "inventory.residue_setting.update": "Alteração do produto do resíduo",
  "inventory.negative_balance.dismiss": "Ciência do aviso de saldos negativos",
  "party.company_purge_request.register": "Pedido para apagar a companhia",
  "party.company_purge_request.confirm": "Confirmação do pedido para apagar a companhia",
  "party.company_purge_request.cancel": "Cancelamento do pedido para apagar a companhia",
  "party.company_purge_request.start": "Início do apagamento da companhia",
  "party.company.purge": "Apagamento da companhia",
  "auth.assistant_connection.remove_company": "Remoção de empresa do assistente",
  "auth.assistant_connection.revoke": "Revogação do assistente",
  "notification.delivery.register": "Mensagem enviada",
  "audit.records.anonymize": "Anonimização de dados pessoais",
  "weighing.ticket.register": "Recebimento de ticket",
  "weighing.ticket.update": "Correção de ticket",
  "weighing.ticket.revert": "Desfazer lançamento de ticket",
  "weighing.ticket.request_stock": "Envio de ticket ao estoque",
  "weighing.ticket.apply_stock_result": "Resposta do estoque sobre o ticket",
  "weighing.ticket.do_not_post": "Marcado «Não lançar»",
  "weighing.ticket.do_not_post_undone": "«Não lançar» desfeito",
  "weighing.ticket.do_not_post_moved": "Saída passou para outro ticket",
  "weighing.ticket.possible_duplicate": "Esperando conferência de duplicado",
  "weighing.ticket.single_discount_approved": "Desconto conferido",
  "weighing.ticket.weight_checked": "Peso conferido",
  "weighing.ticket.manual_approved": "Ticket manual aprovado",
  "weighing.ticket.manual_refused": "Ticket manual recusado",
  "weighing.ticket.without_harvest": "Escolha de «Sem safra»",
  "weighing.participant_alias.update": "Vínculo de código de participante",
  "weighing.product_alias.update": "Vínculo de código de produto",
  "finance.settlement.register": "Baixa de conta",
  "finance.settlement.remove": "Estorno de baixa",
  "finance.settlement.update": "Correção de baixa",
  "finance.transaction.update": "Correção de lançamento",
  "finance.transaction.remove": "Estorno de lançamento",
  "finance.transfer.update": "Correção de transferência",
  "finance.account.restore": "Conta restaurada",
  "finance.account.transfer": "Transferência entre contas",
  "finance.contract.close": "Encerramento de contrato",
  "finance.contract.tolerance_percent": "Tolerância do contrato em percentual",
  "finance.contract.notice_seen": "Aviso de contrato marcado como visto",
  "finance.contract.reopen": "Reabertura de contrato",
  "finance.contract.restore": "Contrato trazido de volta",
  "finance.contract.tolerate": "Diferença do contrato tolerada",
  "finance.contract.tolerance_remove": "Tolerância do contrato retirada",
  "finance.contract_advance.register": "Registro de adiantamento de contrato",
  "finance.contract_advance.reverse": "Estorno de adiantamento de contrato",
  "finance.sale.cancel": "Cancelamento de venda",
  "finance.withdrawal.cancel": "Não cobrança de retirada",
  "finance.company_withdrawal.update": "Motivo da retirada da companhia",
  "finance.company_withdrawal.apply_movement": "Retirada da companhia desfeita",
  "finance.partner_contract_attachment.create": "Envio de anexo do contrato de sócio",
  "finance.partner_contract_attachment.update": "Alteração de anexo do contrato de sócio",
  "finance.settings.update": "Alteração das configurações do financeiro",
  "fiscal.invoice.tie_ticket": "Nota ligada ao ticket",
  "fiscal.invoice.untie_ticket": "Nota desligada do ticket",
  "staff.employee.terminate": "Desligamento de funcionário",
  "staff.employee.change_kind": "Mudança do tipo de funcionário",
  "staff.employee.invite": "Convite para bater o ponto",
  "staff.employee.show_account_name": "Nome da conta visto para liberar o ponto",
  "staff.employee.salary_set": "Salário informado ou alterado",
  "staff.employee.salary_raise": "Novo valor do salário",
  "staff.employee.salary_stop": "Salário parou de ser lançado",
  "staff.employee.salary_resume": "Salário voltou a ser lançado",
  "staff.employee.salary_launch": "Salário do mês lançado",
  "staff.employee.salary_launch_edit": "Correção do salário do mês",
  "staff.employee.salary_launch_cancel": "Cancelamento do salário do mês",
  "staff.employee.salary_launch_settled": "Próximos salários lançados após o pagamento",
  "staff.employee.salary_launch_amount": "Resposta do financeiro sobre o valor do salário",
  "staff.employee.salary_launch_amount_resent": "Valor do salário enviado de novo ao financeiro",
  "staff.time_punch.register": "Registro de ponto",
  "staff.time_punch.change": "Alteração de marcação",
  "staff.time_punch.disregard": "Marcação desconsiderada",
  "staff.time_punch.check_role": "Entrada ou Saída conferida",
  "staff.time_sheet_closing.register": "Fechamento do mês",
  "staff.time_sheet_closing.reopen": "Reabertura do mês",
  "staff.partner_purged": "Dados do parceiro apagados dos funcionários",
  "staff.company_purged": "Apagamento dos dados dos funcionários",
  "staff.salary_launch_run": "Rotina que lança os salários",
  "staff.termination_run": "Rotina que avisa os desligamentos",
  "monitoring.camera.rotate_key": "Nova chave de câmera",
  "monitoring.camera_stream_event.register": "Evento da transmissão da câmera",
  "monitoring.camera_stream_event.prune": "Limpeza dos eventos da transmissão das câmeras",
  "monitoring.company_removed": "Remoção das câmeras da companhia",
  "monitoring.company_purged": "Apagamento dos dados das câmeras",
  "tasks.task.seen": "Tarefa marcada como vista",
  "staff.employee.work_schedule_set": "Alteração do horário previsto",
  "staff.employee.work_schedule_remove": "Remoção do horário previsto",
  "staff.employee.absence_register": "Registro de ausência",
  "staff.employee.absence_remove": "Remoção de ausência",
};

const ACTION_ENTITIES: Readonly<Record<string, readonly string[]>> = {
  "inventory.residue_setting.update": ["product"],
  "finance.contract_advance.register": ["contract"],
  "finance.contract_advance.reverse": ["contract"],
  "audit.records.anonymize": ["user", "partner", "company"],
};

const KNOWN_ACTIONS: readonly (readonly [string, string, readonly string[]])[] = [
  ["party", "partner", ["register", "update", "remove", "purge"]],
  ["party", "member", ["register", "update", "remove", "purge"]],
  ["party", "company", ["register", "update", "remove", "purge"]],
  ["auth", "integration_key", ["register", "update", "remove"]],
  ["inventory", "product", ["register", "update", "remove", "purge"]],
  ["inventory", "residue_setting", ["update"]],
  ["inventory", "harvest", ["register", "update", "remove", "purge"]],
  ["inventory", "movement", ["register", "reverse", "accept_reversal"]],
  ["party", "partner_payment_account", ["register", "update", "remove"]],
  ["party", "company_purge_request", ["register", "confirm", "cancel", "start"]],
  ["notification", "delivery", ["register"]],
  ["weighing", "scale", ["register", "update", "remove", "purge"]],
  [
    "weighing",
    "ticket",
    [
      "register",
      "update",
      "revert",
      "repost",
      "remove",
      "purge",
      "request_stock",
      "apply_stock_result",
      "do_not_post",
      "do_not_post_undone",
      "do_not_post_moved",
      "possible_duplicate",
      "single_discount_approved",
      "weight_checked",
      "manual_approved",
      "manual_refused",
      "without_harvest",
    ],
  ],
  ["weighing", "participant_alias", ["update"]],
  ["weighing", "product_alias", ["update"]],
  ["finance", "account", ["register", "update", "remove", "restore", "purge", "transfer"]],
  ["finance", "card", ["register", "update", "remove"]],
  ["finance", "transaction", ["register", "update", "remove"]],
  ["finance", "transfer", ["update"]],
  ["finance", "title", ["register", "update", "remove", "purge"]],
  ["finance", "settlement", ["register", "update", "remove"]],
  ["finance", "contract", ["register", "update", "close", "remove", "restore"]],
  ["finance", "contract_advance", ["register", "reverse"]],
  ["finance", "fixation", ["register", "remove"]],
  ["finance", "contract_link", ["register", "update", "remove"]],
  ["finance", "purchase", ["register", "update"]],
  ["finance", "sale", ["update", "cancel"]],
  ["finance", "withdrawal", ["update", "cancel"]],
  ["finance", "company_withdrawal", ["update", "apply_movement"]],
  ["finance", "input_purchase", ["register"]],
  ["finance", "freight", ["register", "update", "remove"]],
  ["finance", "board_price", ["register", "remove"]],
  ["finance", "category", ["register", "update", "remove"]],
  ["finance", "partner_contract_attachment", ["create", "update", "remove"]],
  ["finance", "settings", ["update"]],
  [
    "staff",
    "employee",
    [
      "register",
      "update",
      "terminate",
      "remove",
      "purge",
      "change_kind",
      "invite",
      "show_account_name",
      "work_schedule_set",
      "work_schedule_remove",
      "absence_register",
      "absence_remove",
      "salary_set",
      "salary_raise",
      "salary_stop",
      "salary_resume",
      "salary_launch",
      "salary_launch_edit",
      "salary_launch_cancel",
      "salary_launch_settled",
      "salary_launch_amount",
      "salary_launch_amount_resent",
    ],
  ],
  ["staff", "time_punch", ["register", "change", "disregard", "check_role"]],
  ["staff", "time_sheet_closing", ["register", "reopen"]],
  ["monitoring", "camera", ["register", "update", "remove", "rotate_key"]],
  ["monitoring", "camera_stream_event", ["register", "prune"]],
  ["audit", "records", ["anonymize"]],
];

export type ActionEntry = { code: string; entities: readonly string[] };

const ACTION_ENTRIES: readonly ActionEntry[] = KNOWN_ACTIONS.flatMap(([module, entity, usecases]) =>
  usecases.map((usecase) => {
    const code = `${module}.${entity}.${usecase}`;
    return { code, entities: own(ACTION_ENTITIES, code) ?? [entity] };
  }),
);

const ENTITY_ORDER = Object.keys(ENTITY_LABELS);

function own<T>(record: Readonly<Record<string, T>>, key: string): T | undefined {
  return Object.hasOwn(record, key) ? record[key] : undefined;
}

function lowerFirst(text: string): string {
  return text.charAt(0).toLocaleLowerCase("pt-BR") + text.slice(1);
}

export function isKnownEntity(entity: string): boolean {
  return Object.hasOwn(ENTITY_LABELS, entity);
}

export function entityLabel(entity: string): string {
  return own(ENTITY_LABELS, entity) ?? entity;
}

export function actionLabel(action: string): string {
  const written = own(ACTION_LABELS, action);
  if (written) return written;
  const parts = action.split(".");
  if (parts.length !== 3) return action;
  const noun = own(USECASE_NOUNS, parts[2]);
  const entity = own(ENTITY_LABELS, parts[1]);
  if (!noun || !entity) return action;
  return `${noun} de ${lowerFirst(entity)}`;
}

export function actionEntities(action: string): readonly string[] {
  const known = ACTION_ENTRIES.find((entry) => entry.code === action);
  if (known) return known.entities;
  const parts = action.split(".");
  return parts.length === 3 ? [parts[1]] : [];
}

export function actionFitsEntity(action: string, entity: string): boolean {
  return actionEntities(action).includes(entity);
}

function entityRank(entities: readonly string[]): number {
  const ranks = entities.map((entity) => ENTITY_ORDER.indexOf(entity)).filter((rank) => rank !== -1);
  return ranks.length === 0 ? ENTITY_ORDER.length : Math.min(...ranks);
}

export function entityOptions(seen: readonly string[] = []): LabelOption[] {
  const extra = seen.filter((entity, index) => !isKnownEntity(entity) && seen.indexOf(entity) === index);
  return [...ENTITY_ORDER, ...extra].map((entity) => ({ value: entity, label: entityLabel(entity) }));
}

export function actionOptions(
  entity: string | null,
  seen: readonly ActionEntry[] = [],
): LabelOption[] {
  const entries = [...ACTION_ENTRIES];
  for (const entry of seen) {
    if (!entries.some((known) => known.code === entry.code)) entries.push(entry);
  }
  return entries
    .map((entry, index) => ({ entry, index }))
    .filter(({ entry }) => entity === null || entry.entities.includes(entity))
    .sort((a, b) => entityRank(a.entry.entities) - entityRank(b.entry.entities) || a.index - b.index)
    .map(({ entry }) => ({ value: entry.code, label: actionLabel(entry.code) }));
}

export function recordCountText(count: number): string {
  return count === 1 ? "1 registro" : `${formatCount(count)} registros`;
}

export function foundCountText(count: number): string {
  return count === 1 ? "1 registro encontrado" : `${formatCount(count)} registros encontrados`;
}

export function optionCountText(count: number): string {
  return count === 1 ? "1 opção" : `${formatCount(count)} opções`;
}
