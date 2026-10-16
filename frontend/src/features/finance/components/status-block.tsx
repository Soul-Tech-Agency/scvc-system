import type { LucideIcon } from "lucide-react";
import type { ReactNode, Ref } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";

export const STATUS_PREFIX = "Situação:";

export type StatusBlockVariant = "default" | "success" | "warning" | "info";

export function StatusBlock({
  variant,
  icon: Icon,
  title,
  headingRef,
  role = "status",
  children,
}: {
  variant: StatusBlockVariant;
  icon: LucideIcon;
  title: string;
  headingRef?: Ref<HTMLHeadingElement>;
  role?: "status" | "alert";
  children?: ReactNode;
}) {
  return (
    <Alert variant={variant} role={role}>
      <Icon aria-hidden="true" />
      <AlertTitle>
        <h2
          ref={headingRef}
          tabIndex={-1}
          className="text-base font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          <span className="sr-only">{STATUS_PREFIX}</span> {title}
        </h2>
      </AlertTitle>
      {children ? (
        <AlertDescription className="flex min-w-0 flex-col items-start gap-2 wrap-anywhere">
          {children}
        </AlertDescription>
      ) : null}
    </Alert>
  );
}
