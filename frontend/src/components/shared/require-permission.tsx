"use client";

import type { ReactNode } from "react";

import { useCanAny } from "@/lib/account/active-company-context";

export type RequirePermissionProps = {
  permission: string | readonly string[];
  fallback?: ReactNode;
  children: ReactNode;
};

export function RequirePermission({
  permission,
  fallback = null,
  children,
}: RequirePermissionProps) {
  return useCanAny(permission) ? children : fallback;
}
