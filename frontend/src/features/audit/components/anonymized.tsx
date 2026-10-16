import { EyeOff } from "lucide-react";

import { cn } from "@/lib/utils";

export const ANONYMIZED_DATA_TEXT = "Dado anonimizado";
export const ANONYMIZED_DATA_TITLE = "Dado pessoal anonimizado porque a pessoa foi apagada do sistema.";
export const ANONYMIZED_TEXT = "Anonimizado";

export function AnonymizedData({ className }: { className?: string }) {
  return (
    <span title={ANONYMIZED_DATA_TITLE} className={cn("inline-flex items-center gap-1 italic", className)}>
      <EyeOff aria-hidden="true" className="size-4 shrink-0" />
      {ANONYMIZED_DATA_TEXT}
    </span>
  );
}

export function Anonymized({ className }: { className?: string }) {
  return (
    <span className={cn("inline-flex items-center gap-1", className)}>
      <EyeOff aria-hidden="true" className="size-4 shrink-0" />
      {ANONYMIZED_TEXT}
    </span>
  );
}
