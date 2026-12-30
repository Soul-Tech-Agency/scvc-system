import { Lock } from "lucide-react";

import { cn } from "@/lib/utils";

export const RESTRICTED_DATA_TEXT = "Dado restrito";
export const RESTRICTED_DATA_TITLE = "Você não tem permissão para ver este dado.";
export const OTHER_COMPANY_DATA_TITLE = "Este dado é da outra companhia.";

export function RestrictedData({ title = RESTRICTED_DATA_TITLE, className }: { title?: string; className?: string }) {
  return (
    <span title={title} className={cn("inline-flex items-center gap-1 italic", className)}>
      <Lock aria-hidden="true" className="size-4 shrink-0" />
      {RESTRICTED_DATA_TEXT}
    </span>
  );
}
