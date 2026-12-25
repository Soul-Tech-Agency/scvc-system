import { CopyButton } from "@/components/shared/copy-button";
import { cn } from "@/lib/utils";

export const COPY_ADDRESS_LABEL = "Copiar endereço";
export const COPY_ADDRESS_NAME = "Copiar endereço do conector";

export function ConnectorAddress({ value, className }: { value: string; className?: string }) {
  return (
    <div className={cn("flex flex-col gap-2 max-sm:w-full", className)}>
      <span className="font-mono break-all select-all">{value}</span>
      <CopyButton value={value} label={COPY_ADDRESS_LABEL} accessibleName={COPY_ADDRESS_NAME} />
    </div>
  );
}
