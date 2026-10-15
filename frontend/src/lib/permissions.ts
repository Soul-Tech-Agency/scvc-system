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

export const PERMISSION_ACTIONS = ["read", "create", "update", "delete"] as const;

export type PermissionAction = (typeof PERMISSION_ACTIONS)[number];

export const RESOURCE_LABELS: Readonly<Record<string, string>> = {
  company: "Dados da companhia",
  member: "Membros",
  partner: "Parceiros",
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
  invoice: "Notas fiscais",
  tax_rule: "Regras fiscais",
  tax_profile: "Perfis fiscais de cliente",
  partner_tax_profile: "Perfis fiscais dos parceiros",
  product_tax: "Dados fiscais dos produtos",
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
};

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
