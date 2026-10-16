import { cn } from "@/lib/utils";

import { codeName } from "../lib/labels";

export function CodeName({
  name,
  code,
  className,
}: {
  name: string | null;
  code: string | null;
  className?: string;
}) {
  return (
    <span className={cn(name === null && "text-muted-foreground", className)}>{codeName(name, code)}</span>
  );
}
