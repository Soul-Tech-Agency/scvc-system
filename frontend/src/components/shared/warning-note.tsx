import { TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

export function WarningNote({ children }: { children: ReactNode }) {
  return (
    <span className="flex items-start gap-2 rounded-lg bg-warning-soft px-3 py-2 text-left text-sm text-warning">
      <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
      <span className="min-w-0 wrap-anywhere">{children}</span>
    </span>
  );
}
