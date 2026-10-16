import type { LucideIcon } from "lucide-react";
import { useId, type ReactNode, type Ref } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { cn } from "@/lib/utils";

export const SITUATION_PREFIX = "Situação:";

export type StatusBlockVariant = "default" | "info" | "success" | "warning" | "destructive";

export function StatusBlock({
  variant,
  icon: Icon,
  title,
  headingId,
  headingRef,
  children,
  className,
}: {
  variant: StatusBlockVariant;
  icon: LucideIcon;
  title: string;
  headingId?: string;
  headingRef?: Ref<HTMLHeadingElement>;
  children?: ReactNode;
  className?: string;
}) {
  const fallbackId = useId();
  const id = headingId ?? fallbackId;
  return (
    <Alert variant={variant} role="region" aria-labelledby={id} className={cn("py-4", className)}>
      <Icon aria-hidden="true" className="size-5" />
      <AlertTitle>
        <h2 id={id} ref={headingRef} tabIndex={-1} className="text-base font-semibold outline-none">
          <span className="sr-only">{SITUATION_PREFIX} </span>
          {` ${title}`}
        </h2>
      </AlertTitle>
      {children ? (
        <AlertDescription className="flex flex-col items-start gap-3 text-pretty">{children}</AlertDescription>
      ) : null}
    </Alert>
  );
}
