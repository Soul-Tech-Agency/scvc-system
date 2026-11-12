import type { CompanyKind } from "@/lib/navigation";

export type MemberRole = "owner" | "restricted";

export type Membership = {
  role: MemberRole;
  permissions: readonly string[];
};

export function hasPermission(
  membership: Membership | null | undefined,
  permission: string,
): boolean {
  if (!membership) return false;
  return (
    membership.role === "owner" || membership.permissions.includes(permission)
  );
}

export const SHARED_ACCOUNT_USE = "shared_account:use";
export const SHARED_ACCOUNT_USE_LABEL = "Usar conta de outra companhia";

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
  stock_balance: "Saldos de estoque",
  request_record: "Registros de requisições",
  change_record: "Registros de alterações",
  scale: "Balanças",
  ticket: "Tickets",
  participant_alias: "Participantes da balança",
  product_alias: "Produtos da balança",
  discount_alias: "Descontos da balança",
  account: "Contas e caixa",
  transaction: "Lançamentos",
  title: "Contas a pagar e a receber",
  settlement: "Baixas",
  contract: "Contratos",
  fixation: "Fixações",
  contract_link: "Ligações entre contratos",
  purchase: "Compras de grão",
  sale: "Vendas",
  board_price: "Lousa",
  freight: "Fretes",
  withdrawal: "Retiradas",
  input_purchase: "Compras de insumos",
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
  employee_payment: "Pagamentos a funcionários",
  sector: "Áreas e setores",
  task: "Tarefas",
  observation: "Vistoria e observações",
  routine: "Rotinas",
  employee: "Funcionários",
  time_punch: "Ponto",
  purchase_request: "Pedidos de compra",
  quote: "Cotações e compra",
  purchase_approval: "Aprovação de compras",
  drying_cost: "Custo da secagem",
  dryer: "Secadores e silos",
  drying_shift: "Turnos de secagem",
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
  purchase_request: "Pedir e acompanhar. Remover cancela o pedido. Não mostra preços.",
  quote: "Preços das lojas e a compra. Editar também escolhe a loja, marca a compra e a desfaz. Dê Ver junto.",
  purchase_approval: "Criar aprova ou não aprova a compra.",
  finance_report:
    "Inclui o Resumo por categoria e o Relatório de gastos, com os totais das categorias da folha (salários e encargos). O que cada funcionário recebe só aparece com a permissão Folha.",
};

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
    if (!parsed) continue;
    byResource.set(parsed.resource, [...(byResource.get(parsed.resource) ?? []), parsed.action]);
  }
  const lines = [...byResource.entries()].map(
    ([resource, actions]) =>
      `${resourceLabel(resource)}: ${actions.map((action) => actionLabel(resource, action)).join(", ")}`,
  );
  return permissions.includes(SHARED_ACCOUNT_USE) ? [...lines, SHARED_ACCOUNT_USE_LABEL] : lines;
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
  | "drying";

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
  stock_balance: "inventory",
  request_record: "audit",
  change_record: "audit",
  scale: "weighing",
  ticket: "weighing",
  participant_alias: "weighing",
  product_alias: "weighing",
  discount_alias: "weighing",
  account: "finance",
  transaction: "finance",
  title: "finance",
  settlement: "finance",
  contract: "finance",
  fixation: "finance",
  contract_link: "finance",
  purchase: "finance",
  sale: "finance",
  board_price: "finance",
  freight: "finance",
  withdrawal: "finance",
  input_purchase: "finance",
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
  employee_payment: "finance",
  sector: "tasks",
  task: "tasks",
  observation: "tasks",
  routine: "tasks",
  employee: "staff",
  time_punch: "staff",
  purchase_request: "procurement",
  quote: "procurement",
  purchase_approval: "procurement",
  drying_cost: "drying",
  dryer: "drying",
  drying_shift: "drying",
};

export const RESOURCE_KINDS: Readonly<Record<string, readonly CompanyKind[]>> = {
  receiving_capacity: ["grain_merchant"],
  board_price: ["grain_merchant"],
  purchase: ["grain_merchant"],
  withdrawal: ["grain_merchant"],
  withholding_tax: ["grain_merchant"],
  harvest_closing: ["grain_merchant"],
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

export function permissionsForKind(
  catalog: readonly string[],
  kind: CompanyKind,
): string[] {
  return catalog.filter((code) => {
    const parsed = parsePermission(code);
    return parsed === null || servesKind(parsed.resource, kind);
  });
}
