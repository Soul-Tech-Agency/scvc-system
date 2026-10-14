import type { ReactNode } from "react";

import { cn } from "@/lib/utils";

export type PageHeaderProps = {
  title: string;
  description?: ReactNode;
  count?: ReactNode;
  actions?: ReactNode;
  primaryAction?: ReactNode;
  breadcrumb?: ReactNode;
  className?: string;
};

export function PageHeader({
  title,
  description,
  count,
  actions,
  primaryAction,
  breadcrumb,
  className,
}: PageHeaderProps) {
  const hasActions = Boolean(actions) || Boolean(primaryAction);
  return (
    <div className={cn("flex flex-col gap-3 pb-6", className)}>
      {breadcrumb}
      <div className="flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
        <div className="flex min-w-0 flex-col gap-1">
          <h1 className="text-xl font-semibold tracking-tight sm:text-2xl">
            {title}
          </h1>
          {count ? (
            <p className="text-sm text-muted-foreground tabular-nums">{count}</p>
          ) : null}
          {description ? (
            <p className="max-w-prose text-muted-foreground">{description}</p>
          ) : null}
        </div>
        {hasActions ? (
          <div className="flex flex-wrap items-center gap-2 sm:shrink-0 sm:flex-nowrap">
            {actions}
            {primaryAction ? (
              <div
                data-slot="page-header-primary"
                className="max-sm:w-full max-sm:*:w-full"
              >
                {primaryAction}
              </div>
            ) : null}
          </div>
        ) : null}
      </div>
    </div>
  );
}
