import { formatCount } from "@/lib/formatters";
import { permissionLabel } from "@/lib/permissions";

import type { IntegrationKey } from "../api/integration-keys";
import { joinNames } from "./assistant-scopes";

export const INTEGRATION_KEYS_PATH = "/chaves-de-integracao";
export const NEW_INTEGRATION_KEY_PATH = "/chaves-de-integracao/nova";
export const INTEGRATION_KEYS_TITLE = "Chaves de integração";
export const NEW_INTEGRATION_KEY_TITLE = "Nova chave";
export const KEYS_LIST_NAME = "chaves";
export const KEY_RESOURCE = "integration_key";
export const ALREADY_REVOKED_TEXT = "Essa chave já tinha sido revogada.";
export const REVOKED_TEXT = "Chave revogada.";

export function integrationKeyPath(id: string): string {
  return `${INTEGRATION_KEYS_PATH}/${id}`;
}

export function permissionCountText(count: number): string {
  return count === 1 ? "1 permissão" : `${formatCount(count)} permissões`;
}

const OPENS_THE_BILLS = ["title:read", "title_without_salary:read"];
const SHOWS_PAY = [
  "transaction:read",
  "transaction:update",
  "transaction:delete",
  "settlement:read",
  "settlement:delete",
  "title:update",
  "title:delete",
  "change_record:read",
  "employee_payment:delete",
  "employee_payment:read",
  "payroll:read",
];

export const PAY_KEYS_TEXTS = {
  why: "A permissão indicada mostra o salário de cada pessoa. Quem usa a chave continua vendo, mesmo que você tire os salários dessa pessoa. Se a chave não precisa disso, abra e desmarque a permissão, ou revogue a chave.",
  open: "Abrir a chave",
  creatorsFailed: "Não foi possível ler quem criou estas chaves.",
  retry: "Tentar de novo",
};

export function payPermissions(permissions: readonly string[]): string[] {
  if (OPENS_THE_BILLS.some((code) => permissions.includes(code))) return [];
  return SHOWS_PAY.filter((code) => permissions.includes(code));
}

export function payKeysTitle(count: number): string {
  return `${count === 1 ? "1 chave mostra" : `${formatCount(count)} chaves mostram`} salários sem ter "Ver" em Contas a pagar`;
}

export function payKeyText(integrationKey: IntegrationKey, names: ReadonlyMap<string, string> | undefined): string {
  const creator = names ? `, criada por ${names.get(integrationKey.created_by) ?? "quem não é mais membro"}` : "";
  return `${integrationKey.name}${creator}: ${joinNames(payPermissions(integrationKey.permissions).map(permissionLabel))}.`;
}

export function keyEndingText(lastFour: string): string {
  return `termina em ${lastFour}`;
}
