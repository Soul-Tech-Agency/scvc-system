import type { CompanyKind } from "@/lib/navigation";

export type MemberRole = "owner" | "restricted";

export type Membership = {
  role: MemberRole;
  permissions: readonly string[];
  effective_permissions?: readonly string[];
};

export function hasPermission(
  membership: Membership | null | undefined,
  permission: string,
): boolean {
  if (!membership) return false;
  if (membership.role === "owner") return true;
  return (membership.effective_permissions ?? membership.permissions).includes(permission);
}

export function hasAnyPermission(membership: Membership | null | undefined): boolean {
  if (!membership) return false;
  if (membership.role === "owner") return true;
  return (membership.effective_permissions ?? membership.permissions).length > 0;
}

export const EVERY_MOVEMENT_CREATE = "movement:create";
export const REGISTER_MOVEMENT = ["stock_entry_exit:create", EVERY_MOVEMENT_CREATE] as const;
export const REGISTER_APPLICATION = ["field_application:create", "harvest:read", "field:read", "product:read"] as const;

export const SHARED_ACCOUNT_USE = "shared_account:use";
export const SHARED_ACCOUNT_USE_LABEL = "Usar conta de outra companhia";

export const SHAREHOLDER_ACCOUNT_READ = "shareholder_account:read";
export const SHAREHOLDER_ACCOUNT_POST = "shareholder_account:post";

export type OwnerGrantedPermission = {
  code: string;
  label: string;
  description?: string;
};

export const MANUAL_TICKET_CREATE = "manual_ticket:create";
export const MANUAL_TICKET_CREATE_LABEL = "Criar ticket manual";

export const MANUAL_TICKET_PERMISSION: OwnerGrantedPermission = {
  code: MANUAL_TICKET_CREATE,
  label: MANUAL_TICKET_CREATE_LABEL,
};

export const MANUAL_TICKET_APPROVE = "manual_ticket:manage";

export const MANUAL_TICKET_APPROVE_PERMISSION: OwnerGrantedPermission = {
  code: MANUAL_TICKET_APPROVE,
  label: "Aprovar ticket manual",
  description:
    "Aprova ou recusa os tickets digitados à mão, inclusive os próprios. Só depois disso eles entram no estoque. Exige também Ver em Tickets.",
};

export const LINKED_TICKET_UNDO_PERMISSION: OwnerGrantedPermission = {
  code: "linked_ticket:manage",
  label: "Desfazer ticket ligado a nota, contrato ou conta",
  description:
    "Desfaz o lançamento de um ticket que já tem nota, contrato ou conta. Exige também Editar em Tickets. Por enquanto, o sistema ainda não bloqueia quem não tem esta permissão.",
};

export const PAYROLL_GUIDE_MANAGE = "payroll_guide:manage";

export const PAYROLL_GUIDE_PERMISSION: OwnerGrantedPermission = {
  code: PAYROLL_GUIDE_MANAGE,
  label: "Registrar as guias de encargos da folha",
  description:
    "Registra as guias de FGTS, INSS e IRRF do mês e as vincula às contas a pagar. Vê os totais dos encargos, sem ver a folha nem o salário de ninguém.",
};

export const SHAREHOLDER_PERMISSIONS: readonly OwnerGrantedPermission[] = [
  {
    code: SHAREHOLDER_ACCOUNT_READ,
    label: "Ver conta corrente de sócios",
    description: "Ver quanto cada sócio deve à Cerealista e quanto ela deve a ele.",
  },
  {
    code: SHAREHOLDER_ACCOUNT_POST,
    label: "Lançar na conta corrente de sócios",
    description:
      "Marcar contas pagas em nome de um sócio. Exige também Ver conta corrente de sócios e Ver em Contas a pagar.",
  },
];

export const BANK_STATEMENT_PERMISSIONS: readonly OwnerGrantedPermission[] = [
  {
    code: "bank_statement:create",
    label: "Enviar extrato",
    description: "Enviar o arquivo do extrato do banco no Fechamento. Exige também Ver em Contas e caixa.",
  },
  {
    code: "bank_statement:reconcile",
    label: "Conciliar extrato",
    description:
      "Conferir o extrato do banco com os lançamentos, no Fechamento. Exige também Ver em Contas e caixa e Ver em Lançamentos.",
  },
];

const OWNER_GRANTED_LINES: readonly OwnerGrantedPermission[] = [
  ...SHAREHOLDER_PERMISSIONS,
  ...BANK_STATEMENT_PERMISSIONS,
];

export const FISCAL_OWNER_GRANTED: readonly string[] = [
  "tax_rule:create",
  "tax_rule:update",
  "tax_rule:delete",
  "fiscal_profile:read",
  "product_tax:update",
  "tax_profile:create",
  "tax_profile:update",
  "tax_profile:delete",
  "partner_tax_profile:update",
  "withholding_tax:create",
  "withholding_tax:update",
  "withholding_tax:delete",
];

export const ACCOUNTANT_PERMISSIONS: readonly string[] = [
  "tax_rule:read",
  "tax_rule:create",
  "tax_rule:update",
  "tax_profile:read",
  "tax_profile:create",
  "tax_profile:update",
  "product_tax:read",
  "product_tax:update",
  "fiscal_profile:read",
  "product:read",
];

export function isOwnerGrantedPermission(code: string): boolean {
  return (
    code === SHARED_ACCOUNT_USE ||
    code === MANUAL_TICKET_CREATE ||
    code === MANUAL_TICKET_APPROVE ||
    code === LINKED_TICKET_UNDO_PERMISSION.code ||
    code === PAYROLL_GUIDE_MANAGE ||
    OWNER_GRANTED_LINES.some((permission) => permission.code === code)
  );
}

export const PERMISSION_ACTIONS = ["read", "create", "update", "delete"] as const;

export type PermissionAction = (typeof PERMISSION_ACTIONS)[number];

export const RESOURCE_LABELS: Readonly<Record<string, string>> = {
  company: "Dados da companhia",
  member: "Membros",
  partner: "Parceiros",
  partner_payment_account: "Contas para pagamento dos parceiros",
  integration_key: "Chaves de integração",
  product: "Produtos",
  harvest: "Safras",
  movement: "Movimentos",
  stock_entry_exit: "Entradas e saídas de estoque",
  stock_balance: "Saldos de estoque",
  request_record: "Registros de requisições",
  change_record: "Registros de alterações",
  scale: "Balanças",
  ticket: "Tickets",
  manual_ticket: "Tickets manuais",
  linked_ticket: "Tickets ligados a nota, contrato ou conta",
  participant_alias: "Participantes da balança",
  product_alias: "Produtos da balança",
  discount_alias: "Descontos da balança",
  account: "Contas e caixa",
  transaction: "Lançamentos",
  title: "Contas a pagar e a receber",
  title_without_salary: "Contas a pagar e a receber, sem os salários",
  salary: "Salário de cada pessoa",
  settlement: "Baixas",
  contract: "Contratos",
  partner_contract: "Contratos de sócios",
  service_contract: "Contratos de prestação de serviço",
  service_statement: "Medições dos contratos de serviço",
  fixation: "Fixações",
  contract_link: "Ligações entre contratos",
  purchase: "Compras de grão",
  sale: "Vendas",
  board_price: "Lousa",
  freight: "Fretes",
  withdrawal: "Retiradas",
  input_purchase: "Compras de insumos",
  input_receipt: "Receber insumos",
  category: "Categorias",
  finance_report: "Relatórios financeiros",
  receiving_capacity: "Capacidade de recebimento",
  harvest_closing: "Fechamento de safra",
  withholding_tax: "Impostos retidos",
  commission: "Comissões dos corretores",
  quality_standard: "Padrões de classificação",
  invoice: "Notas fiscais",
  invoice_import: "Notas fiscais: importar notas recebidas",
  tax_rule: "Regras fiscais",
  tax_profile: "Perfis fiscais de cliente",
  partner_tax_profile: "Perfis fiscais dos parceiros",
  product_tax: "Dados fiscais dos produtos",
  fiscal_profile: "Perfil fiscal",
  employee_payment: "Pagamentos a funcionários",
  sector: "Áreas e setores",
  task: "Tarefas",
  observation: "Vistoria e observações",
  routine: "Rotinas",
  employee: "Funcionários",
  time_punch: "Ponto",
  payroll: "Folha",
  payroll_summary: "Custos de pessoal (totais)",
  purchase_request: "Pedidos de compra",
  quote: "Cotações e compra",
  purchase_approval: "Aprovação de compras",
  field: "Talhões, propriedades e plantios",
  field_application: "Aplicações nos talhões",
  field_harvest: "Colheitas dos talhões",
  field_cost: "Custos dos talhões",
  drying_cost: "Custo da secagem",
  dryer: "Secadores e silos",
  drying_shift: "Turnos de secagem",
  camera: "Câmeras",
  printable_form_template: "Modelos de formulário",
  printable_form: "Formulários",
};

const ACTION_LABELS: Record<PermissionAction, string> = {
  read: "Ver",
  create: "Criar",
  update: "Editar",
  delete: "Remover",
};

const ACTION_LABEL_OVERRIDES: Readonly<
  Record<string, Partial<Record<PermissionAction, string>>>
> = {
  integration_key: { delete: "Revogar" },
  employee_payment: { delete: "Cancelar" },
};

export const RESOURCE_HINTS: Readonly<Record<string, string>> = {
  movement:
    "Criar inclui perda, ajuste, correção, transferência sem cobrança e estorno, além de Entradas e saídas de estoque.",
  stock_entry_exit: "Só entrada, saída, venda por transferência e transferência para outra companhia.",
  input_receipt:
    "Registra o que chegou das compras de insumos e encerra o que não vem mais. Sozinha, não mostra os preços. Ainda sem efeito: o recebimento não foi ligado.",
  purchase_request: "Pedir e acompanhar. Remover cancela o pedido. Não mostra preços.",
  quote: "Preços das lojas e a compra. Editar também escolhe a loja, marca a compra e a desfaz. Dê Ver junto.",
  purchase_approval: "Criar aprova ou não aprova a compra. Dê Ver em Pedidos de compra junto.",
  field_application: "Remover cancela a aplicação. Criar também lança de novo no estoque.",
  routine: "Editar também conclui a execução de outra pessoa. Remover não apaga as execuções passadas.",
  payroll_summary: "Numa empresa pequena, o total pode ser o salário de uma pessoa.",
  camera: "Editar também gera uma nova chave para a câmera.",
  printable_form:
    "Ver modelos e formulários emitidos, inclusive os dados de parceiros e os valores de contratos impressos neles. Ver: todos os formulários emitidos. Preencher e emitir: só os que você emitiu.",
  finance_report:
    "Inclui o fechamento de safra e os cards do dashboard que usam esses números. Pelo assistente, inclui também os totais das categorias da folha (salários e encargos). Quem vê Contas a pagar vê ali o salário de cada funcionário.",
};

export type ExtraPermission = {
  code: string;
  resource: string;
  label: string;
  description: string;
  lockHelp?: string;
};

export const EXTRA_PERMISSIONS: readonly ExtraPermission[] = [
  {
    code: "camera:watch",
    resource: "camera",
    label: "Assistir às câmeras ao vivo",
    description: "Abre o vídeo ao vivo das câmeras. Já inclui Ver em Câmeras.",
    lockHelp: "Com Assistir marcado, Ver em Câmeras fica marcado e não pode ser desmarcado.",
  },
  {
    code: "printable_form:issue",
    resource: "printable_form",
    label: "Preencher e emitir",
    description: "Emitir fichas e documentos e ver só os que você emitiu",
  },
  {
    code: "printable_form_template:manage",
    resource: "printable_form_template",
    label: "Montar e publicar",
    description: "Cria, edita, publica, copia e arquiva os modelos de documento.",
  },
  {
    code: "price:negotiate",
    resource: "price",
    label: "Negociar preço",
    description:
      "Dê a quem vai poder usar um preço diferente do sugerido nas compras, nas fixações de compra, nas sacas acima de um contrato de compra e na venda de grão a produtor. Por enquanto, o sistema ainda não bloqueia quem não tem esta permissão.",
  },
];

export const NOT_CONFIGURED_LABEL = "Ainda não ligadas";
export const NOT_CONFIGURED_HELP =
  "O servidor de vídeo ainda não foi configurado. Você já pode dar estas permissões; as telas de câmeras avisam até elas serem ligadas.";

export type ImpliedPermissions = Readonly<Record<string, readonly string[]>>;

export function lockedCodes(implied: ImpliedPermissions, selected: readonly string[]): Map<string, string> {
  const locks = new Map<string, string>();
  for (const code of selected) {
    for (const target of implied[code] ?? []) {
      if (!locks.has(target)) locks.set(target, code);
    }
  }
  return locks;
}

export function extraPermission(code: string): ExtraPermission | null {
  return EXTRA_PERMISSIONS.find((extra) => extra.code === code) ?? null;
}

export function permissionLabel(code: string): string {
  const extra = extraPermission(code);
  if (extra) return extra.label;
  if (code === SHARED_ACCOUNT_USE) return SHARED_ACCOUNT_USE_LABEL;
  if (code === MANUAL_TICKET_CREATE) return MANUAL_TICKET_CREATE_LABEL;
  if (code === MANUAL_TICKET_APPROVE) return MANUAL_TICKET_APPROVE_PERMISSION.label;
  if (code === LINKED_TICKET_UNDO_PERMISSION.code) return LINKED_TICKET_UNDO_PERMISSION.label;
  if (code === PAYROLL_GUIDE_MANAGE) return PAYROLL_GUIDE_PERMISSION.label;
  const ownerGranted = OWNER_GRANTED_LINES.find((permission) => permission.code === code);
  if (ownerGranted) return ownerGranted.label;
  const parsed = parsePermission(code);
  return parsed ? `${actionLabel(parsed.resource, parsed.action)} ${resourceLabel(parsed.resource)}` : code;
}

export function impliedLockText(code: string): string {
  return `Incluído em “${permissionLabel(code)}”.`;
}

export function resourceHint(
  resource: string,
  hints: Readonly<Record<string, string>> = RESOURCE_HINTS,
): string | null {
  return Object.hasOwn(hints, resource) ? hints[resource] : null;
}

export function resourceLabel(resource: string): string {
  return RESOURCE_LABELS[resource] ?? resource;
}

export function actionLabel(resource: string, action: PermissionAction): string {
  return ACTION_LABEL_OVERRIDES[resource]?.[action] ?? ACTION_LABELS[action];
}

export function isPermissionAction(value: string): value is PermissionAction {
  return (PERMISSION_ACTIONS as readonly string[]).includes(value);
}

export function parsePermission(
  permission: string,
): { resource: string; action: PermissionAction } | null {
  const separator = permission.lastIndexOf(":");
  if (separator <= 0) return null;
  const action = permission.slice(separator + 1);
  if (!isPermissionAction(action)) return null;
  return { resource: permission.slice(0, separator), action };
}

export function permissionCode(
  resource: string,
  action: PermissionAction,
): string {
  return `${resource}:${action}`;
}

export function permissionLines(permissions: readonly string[]): string[] {
  const byResource = new Map<string, PermissionAction[]>();
  for (const code of permissions) {
    const parsed = parsePermission(code);
    if (!parsed || isOwnerGrantedPermission(code)) continue;
    byResource.set(parsed.resource, [...(byResource.get(parsed.resource) ?? []), parsed.action]);
  }
  const lines = [...byResource.entries()].map(
    ([resource, actions]) =>
      `${resourceLabel(resource)}: ${actions.map((action) => actionLabel(resource, action)).join(", ")}`,
  );
  const extras = EXTRA_PERMISSIONS.filter((extra) => permissions.includes(extra.code)).map((extra) => extra.label);
  const manual = [MANUAL_TICKET_PERMISSION, MANUAL_TICKET_APPROVE_PERMISSION, LINKED_TICKET_UNDO_PERMISSION]
    .filter((permission) => permissions.includes(permission.code))
    .map((permission) => permission.label);
  const guides = permissions.includes(PAYROLL_GUIDE_MANAGE) ? [PAYROLL_GUIDE_PERMISSION.label] : [];
  const shared = permissions.includes(SHARED_ACCOUNT_USE) ? [SHARED_ACCOUNT_USE_LABEL] : [];
  const ownerGranted = OWNER_GRANTED_LINES.filter((permission) => permissions.includes(permission.code)).map(
    (permission) => permission.label,
  );
  return [...lines, ...extras, ...manual, ...guides, ...shared, ...ownerGranted];
}

export type AppModule =
  | "party"
  | "auth"
  | "audit"
  | "inventory"
  | "weighing"
  | "finance"
  | "fiscal"
  | "tasks"
  | "staff"
  | "procurement"
  | "farming"
  | "drying"
  | "monitoring"
  | "printable_forms";

export const MODULE_KINDS: Readonly<Record<AppModule, readonly CompanyKind[]>> = {
  party: ["farm", "grain_merchant"],
  auth: ["farm", "grain_merchant"],
  audit: ["farm", "grain_merchant"],
  inventory: ["farm", "grain_merchant"],
  weighing: ["grain_merchant"],
  finance: ["farm", "grain_merchant"],
  fiscal: ["farm", "grain_merchant"],
  tasks: ["farm", "grain_merchant"],
  staff: ["farm", "grain_merchant"],
  procurement: ["farm", "grain_merchant"],
  farming: ["farm"],
  drying: ["grain_merchant"],
  monitoring: ["farm", "grain_merchant"],
  printable_forms: ["farm", "grain_merchant"],
};

export const RESOURCE_MODULES: Readonly<Record<string, AppModule>> = {
  company: "party",
  member: "party",
  partner: "party",
  partner_payment_account: "party",
  integration_key: "auth",
  product: "inventory",
  harvest: "inventory",
  movement: "inventory",
  stock_entry_exit: "inventory",
  stock_balance: "inventory",
  request_record: "audit",
  change_record: "audit",
  scale: "weighing",
  ticket: "weighing",
  manual_ticket: "weighing",
  linked_ticket: "weighing",
  participant_alias: "weighing",
  product_alias: "weighing",
  discount_alias: "weighing",
  account: "finance",
  transaction: "finance",
  title: "finance",
  title_without_salary: "finance",
  salary: "finance",
  settlement: "finance",
  contract: "finance",
  partner_contract: "finance",
  service_contract: "finance",
  service_statement: "finance",
  fixation: "finance",
  contract_link: "finance",
  purchase: "finance",
  sale: "finance",
  board_price: "finance",
  freight: "finance",
  withdrawal: "finance",
  input_purchase: "finance",
  input_receipt: "finance",
  category: "finance",
  finance_report: "finance",
  receiving_capacity: "finance",
  harvest_closing: "finance",
  withholding_tax: "finance",
  commission: "finance",
  quality_standard: "finance",
  invoice: "fiscal",
  invoice_import: "fiscal",
  tax_rule: "fiscal",
  tax_profile: "fiscal",
  partner_tax_profile: "fiscal",
  product_tax: "fiscal",
  fiscal_profile: "fiscal",
  employee_payment: "finance",
  sector: "tasks",
  task: "tasks",
  observation: "tasks",
  routine: "tasks",
  employee: "staff",
  time_punch: "staff",
  payroll: "staff",
  payroll_summary: "staff",
  purchase_request: "procurement",
  quote: "procurement",
  purchase_approval: "procurement",
  field: "farming",
  field_application: "farming",
  field_harvest: "farming",
  field_cost: "farming",
  drying_cost: "drying",
  dryer: "drying",
  drying_shift: "drying",
  camera: "monitoring",
  printable_form_template: "printable_forms",
  printable_form: "printable_forms",
};

export const RESOURCE_KINDS: Readonly<Record<string, readonly CompanyKind[]>> = {
  receiving_capacity: ["grain_merchant"],
  board_price: ["grain_merchant"],
  purchase: ["grain_merchant"],
  withholding_tax: ["grain_merchant"],
  harvest_closing: ["grain_merchant"],
  partner_contract: ["grain_merchant"],
  service_contract: ["grain_merchant"],
  service_statement: ["grain_merchant"],
  shareholder_account: ["grain_merchant"],
  price: ["grain_merchant"],
};

export function servesKind(
  resource: string,
  kind: CompanyKind,
  resourceKinds: Readonly<Record<string, readonly CompanyKind[]>> = RESOURCE_KINDS,
): boolean {
  const owner = RESOURCE_MODULES[resource];
  if (owner !== undefined && !MODULE_KINDS[owner].includes(kind)) return false;
  return !Object.hasOwn(resourceKinds, resource) || resourceKinds[resource].includes(kind);
}

export const HIDDEN_RESOURCES: ReadonlySet<string> = new Set([
  "drying_cost",
  "dryer",
  "drying_shift",
  "quality_standard",
]);

export const ROWLESS_RESOURCES: ReadonlySet<string> = new Set(["title_without_salary", "salary"]);

const MERCHANT_ONLY_CODES: ReadonlySet<string> = new Set(["withdrawal:update"]);

export function permissionsForKind(
  catalog: readonly string[],
  kind: CompanyKind,
  held: readonly string[] = [],
): string[] {
  return catalog.filter((code) => {
    const separator = code.lastIndexOf(":");
    if (separator <= 0) return true;
    const resource = code.slice(0, separator);
    return (
      (!HIDDEN_RESOURCES.has(resource) || held.includes(code)) &&
      servesKind(resource, kind) &&
      (kind === "grain_merchant" || !MERCHANT_ONLY_CODES.has(code))
    );
  });
}
