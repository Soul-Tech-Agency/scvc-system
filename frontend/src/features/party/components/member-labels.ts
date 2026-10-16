import { formatCount } from "@/lib/formatters";

import type { MemberRole } from "../api/members";

export const MEMBERS_PATH = "/membros";
export const NEW_MEMBER_PATH = "/membros/novo";

export function memberPath(id: string): string {
  return `${MEMBERS_PATH}/${id}`;
}

export function memberCountText(total: number): string {
  return `${formatCount(total)} ${total === 1 ? "membro" : "membros"}`;
}

export function permissionCountText(role: MemberRole, permissions: readonly string[]): string {
  if (role === "owner") return "Todas";
  if (permissions.length === 0) return "Nenhuma";
  if (permissions.length === 1) return "1 permissão";
  return `${formatCount(permissions.length)} permissões`;
}
