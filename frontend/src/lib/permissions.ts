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
