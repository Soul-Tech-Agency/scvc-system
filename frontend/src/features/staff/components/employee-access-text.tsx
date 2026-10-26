import { Smartphone, TriangleAlert } from "lucide-react";

import { Phone } from "@/components/shared/formatted-values";

import type { Employee } from "../api/employees";

export function AccessText({ employee }: { employee: Employee }) {
  if (employee.user_id === null) return <span className="text-muted-foreground">Sem acesso</span>;
  if (employee.user_is_member === false) {
    return (
      <span className="inline-flex items-center gap-1.5">
        <TriangleAlert aria-hidden="true" className="size-4 shrink-0 text-warning" />
        Conta fora da companhia
      </span>
    );
  }
  return (
    <span className="inline-flex items-center gap-1.5">
      <Smartphone aria-hidden="true" className="size-4 shrink-0" />
      <Phone value={employee.user_phone} />
    </span>
  );
}

export function needsAccess(employee: Employee): boolean {
  return employee.user_id === null || employee.user_is_member === false;
}
