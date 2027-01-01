import type { LucideIcon } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { ActionsMenu } from "@/components/shared/actions-menu";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export const MORE_ACTIONS_LABEL = "Mais ações";

export type HeaderLink = { label: string; href: string; icon?: LucideIcon };

export type PageHeaderProps = {
  title: string;
  badges?: ReactNode;
  description?: ReactNode;
  count?: ReactNode;
  actions?: ReactNode;
  actionsBesideTitle?: boolean;
  links?: readonly HeaderLink[];
  primaryAction?: ReactNode;
  breadcrumb?: ReactNode;
  className?: string;
};

export function PageHeader({
  title,
  badges,
  description,
  count,
  actions,
  actionsBesideTitle = false,
  links = [],
  primaryAction,
  breadcrumb,
  className,
}: PageHeaderProps) {
  const hasActions = Boolean(actions) || Boolean(primaryAction) || links.length > 0;
  const primaryBelow = actionsBesideTitle && Boolean(primaryAction);
  const linksInMenu = Boolean(primaryAction) && links.length > 0;
  return (
    <div className={cn("flex flex-col gap-3 pb-6", className)}>
      {breadcrumb}
      <div
        className={cn(
          "flex gap-4 sm:flex-row sm:items-start sm:justify-between",
          actionsBesideTitle ? "items-start justify-between" : "flex-col",
          primaryBelow && "max-sm:flex-wrap",
        )}
      >
        <div className={cn("flex min-w-0 flex-col gap-1", primaryBelow && "max-sm:flex-1")}>
          {badges ? (
            <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
              <h1 className="text-[1.75rem]/8 font-semibold tracking-tight wrap-anywhere sm:text-[1.625rem]/8">
                {title}
              </h1>
              <div data-slot="page-header-badges" className="flex flex-wrap items-center gap-2">
                {badges}
              </div>
            </div>
          ) : (
            <h1 className="text-[1.75rem]/8 font-semibold tracking-tight wrap-anywhere sm:text-[1.625rem]/8">
              {title}
            </h1>
          )}
          {count ? (
            <p className="text-sm text-muted-foreground tabular-nums">{count}</p>
          ) : null}
          {description ? (
            <p className="max-w-prose text-muted-foreground">{description}</p>
          ) : null}
        </div>
        {hasActions ? (
          <div
            className={cn(
              "flex flex-wrap items-center gap-2 sm:shrink-0 sm:flex-nowrap",
              primaryBelow && "max-sm:contents",
            )}
          >
            {actions}
            {links.map(({ label, href, icon: Icon }) => (
              <Button
                key={href}
                asChild
                variant="outline"
                className={linksInMenu ? "max-sm:hidden" : "max-sm:w-full"}
              >
                <Link href={href}>
                  {Icon ? <Icon aria-hidden="true" data-icon="inline-start" /> : null}
                  {label}
                </Link>
              </Button>
            ))}
            {primaryAction ? (
              <div
                data-slot="page-header-primary"
                className={cn("max-sm:*:w-full", linksInMenu ? "max-sm:flex-1" : "max-sm:w-full")}
              >
                {primaryAction}
              </div>
            ) : null}
            {linksInMenu ? (
              <ActionsMenu
                label={MORE_ACTIONS_LABEL}
                entries={links.map(({ label, href }) => ({ kind: "link", label, href }))}
                className="sm:hidden"
              />
            ) : null}
          </div>
        ) : null}
      </div>
    </div>
  );
}
