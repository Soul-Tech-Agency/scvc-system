import { ShieldCheck } from "lucide-react";

import { StatusBadge } from "@/components/shared/status-badge";
import { Badge } from "@/components/ui/badge";
import type { CompanyKind } from "@/lib/navigation";
import type { MemberRole } from "@/lib/permissions";

export const COMPANY_KIND_LABEL: Record<CompanyKind, string> = {
  farm: "Fazenda",
  grain_merchant: "Cerealista",
};

export const ROLE_LABEL: Record<MemberRole, string> = {
  owner: "Dono",
  restricted: "Restringido",
};

export function CompanyKindBadge({ kind, className }: { kind: CompanyKind; className?: string }) {
  return (
    <Badge variant="outline" className={className}>
      {COMPANY_KIND_LABEL[kind]}
    </Badge>
  );
}

export function RoleBadge({ role, className }: { role: MemberRole; className?: string }) {
  if (role === "owner") {
    return (
      <StatusBadge variant="default" icon={ShieldCheck} label={ROLE_LABEL.owner} className={className} />
    );
  }
  return (
    <Badge variant="secondary" className={className}>
      {ROLE_LABEL.restricted}
    </Badge>
  );
}
