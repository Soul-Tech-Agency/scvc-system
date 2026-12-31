import { Lock } from "lucide-react";

import { cn } from "@/lib/utils";

export const RESTRICTED_DATA_TEXT = "Dado restrito";
export const RESTRICTED_DATA_TITLE = "Você não tem permissão para ver este dado.";

export function RestrictedData({ className }: { className?: string }) {
  return (
    <span title={RESTRICTED_DATA_TITLE} className={cn("inline-flex items-center gap-1 italic", className)}>
      <Lock aria-hidden="true" className="size-4 shrink-0" />
      {RESTRICTED_DATA_TEXT}
    </span>
  );
}
