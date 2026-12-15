import type { LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

import { Alert, AlertDescription } from "@/components/ui/alert";

export const BANNER_ACTION_CLASSES = "w-full text-foreground max-md:h-11 md:w-auto md:shrink-0";

export function ShellBanner({
  variant,
  icon: Icon,
  children,
  action,
  live = true,
}: {
  variant: "info" | "warning" | "destructive";
  icon: LucideIcon;
  children: ReactNode;
  action?: ReactNode;
  live?: boolean;
}) {
  return (
    <Alert variant={variant} role={live ? "status" : undefined}>
      <Icon aria-hidden="true" className="size-5" />
      <AlertDescription className="flex flex-col gap-2 md:flex-row md:items-center md:justify-between md:gap-4">
        <p className="max-sm:text-base">{children}</p>
        {action}
      </AlertDescription>
    </Alert>
  );
}
