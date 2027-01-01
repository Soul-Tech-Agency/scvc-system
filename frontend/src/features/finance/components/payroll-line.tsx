import { Lock } from "lucide-react";

export function PayrollLine({ text }: { text: string }) {
  return (
    <span className="flex items-start gap-1.5 text-muted-foreground">
      <Lock aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
      <span className="min-w-0 wrap-anywhere">{text}</span>
    </span>
  );
}
