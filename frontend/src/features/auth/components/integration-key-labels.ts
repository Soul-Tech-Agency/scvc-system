import { formatCount } from "@/lib/formatters";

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

export function keyEndingText(lastFour: string): string {
  return `termina em ${lastFour}`;
}
