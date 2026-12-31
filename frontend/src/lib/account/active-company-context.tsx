"use client";

import { createContext, useContext, type ReactNode } from "react";

import { hasPermission, type Membership } from "@/lib/permissions";

import type { Company } from "./queries";

export type ActiveCompany = {
  company: Company;
  membership: Membership & { member_id: string | null };
  userId?: string;
};

const ActiveCompanyContext = createContext<ActiveCompany | null>(null);

export function ActiveCompanyProvider({
  value,
  children,
}: {
  value: ActiveCompany;
  children: ReactNode;
}) {
  return (
    <ActiveCompanyContext.Provider value={value}>{children}</ActiveCompanyContext.Provider>
  );
}

export function useActiveCompany(): ActiveCompany | null {
  return useContext(ActiveCompanyContext);
}

export function useCan(permission: string): boolean {
  return hasPermission(useActiveCompany()?.membership, permission);
}

export function useCanAny(permissions: string | readonly string[]): boolean {
  const membership = useActiveCompany()?.membership;
  const anyOf = typeof permissions === "string" ? [permissions] : permissions;
  return anyOf.some((permission) => hasPermission(membership, permission));
}

export function useCanAll(permissions: readonly string[]): boolean {
  const membership = useActiveCompany()?.membership;
  return permissions.every((permission) => hasPermission(membership, permission));
}

export function useIsOwner(): boolean {
  return useActiveCompany()?.membership.role === "owner";
}
