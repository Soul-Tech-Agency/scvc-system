"use client";

import { MoreHorizontal } from "lucide-react";
import Link from "next/link";
import { Fragment, useId } from "react";

import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";

export type RowAction =
  | { kind: "link"; label: string; href: string }
  | { kind: "select"; label: string; onSelect: () => void; ariaLabel?: string; disabledHint?: string | null }
  | { kind: "destructive"; label: string; onSelect: () => void; disabledHint?: string | null };

function HintedItem({
  action,
}: {
  action: Extract<RowAction, { kind: "select" | "destructive" }>;
}) {
  const hintId = useId();
  const disabled = Boolean(action.disabledHint);
  return (
    <DropdownMenuItem
      variant={action.kind === "destructive" ? "destructive" : "default"}
      aria-label={action.kind === "select" && action.ariaLabel ? action.ariaLabel : undefined}
      aria-disabled={disabled || undefined}
      aria-describedby={disabled ? hintId : undefined}
      className="flex-col items-start gap-0.5 max-md:min-h-11 aria-disabled:cursor-not-allowed"
      onSelect={(event) => {
        if (disabled) {
          event.preventDefault();
          return;
        }
        action.onSelect();
      }}
    >
      <span className={disabled ? "opacity-70" : undefined}>{action.label}</span>
      {disabled ? (
        <span id={hintId} className="text-xs text-muted-foreground">
          {action.disabledHint}
        </span>
      ) : null}
    </DropdownMenuItem>
  );
}

export function RowActions({
  label,
  actions,
  visibleLabel = false,
}: {
  label: string;
  actions: readonly RowAction[];
  visibleLabel?: boolean;
}) {
  if (actions.length === 0) return null;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        {visibleLabel ? (
          <Button type="button" variant="outline" className="max-sm:h-11">
            <MoreHorizontal aria-hidden="true" data-icon="inline-start" />
            {label}
          </Button>
        ) : (
          <Button
            type="button"
            variant="ghost"
            size="icon"
            aria-label={label}
            className="max-md:size-11"
          >
            <MoreHorizontal aria-hidden="true" />
          </Button>
        )}
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto min-w-48">
        {actions.map((action, index) => {
          if (action.kind === "link") {
            return (
              <DropdownMenuItem key={action.label} asChild className="max-md:min-h-11">
                <Link href={action.href}>{action.label}</Link>
              </DropdownMenuItem>
            );
          }
          if (action.kind === "select" && action.disabledHint) {
            return <HintedItem key={action.label} action={action} />;
          }
          if (action.kind === "select") {
            return (
              <DropdownMenuItem
                key={action.label}
                aria-label={action.ariaLabel}
                className="max-md:min-h-11"
                onSelect={action.onSelect}
              >
                {action.label}
              </DropdownMenuItem>
            );
          }
          return (
            <Fragment key={action.label}>
              {index > 0 ? <DropdownMenuSeparator /> : null}
              <HintedItem action={action} />
            </Fragment>
          );
        })}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
