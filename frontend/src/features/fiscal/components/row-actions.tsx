"use client";

import { MoreHorizontal } from "lucide-react";
import Link from "next/link";
import { Fragment, useRef } from "react";

import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { cn } from "@/lib/utils";

export type RowAction =
  | { label: string; href: string }
  | { label: string; onSelect: () => void; disabled?: boolean; hint?: string; dialog?: boolean }
  | {
      label: string;
      onSelect: () => void;
      destructive: true;
      disabled?: boolean;
      hint?: string;
    };

export function RowActions({
  label,
  actions,
  className,
}: {
  label: string;
  actions: readonly RowAction[];
  className?: string;
}) {
  const opensDialog = useRef(false);
  if (actions.length === 0) return null;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label={label}
          className={cn("max-md:size-11", className)}
        >
          <MoreHorizontal aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        className="w-auto min-w-48"
        onCloseAutoFocus={(event) => {
          if (!opensDialog.current) return;
          opensDialog.current = false;
          event.preventDefault();
        }}
      >
        {actions.map((action, index) => {
          if ("href" in action) {
            return (
              <DropdownMenuItem key={action.label} asChild className="max-md:min-h-11">
                <Link href={action.href}>{action.label}</Link>
              </DropdownMenuItem>
            );
          }
          const destructive = "destructive" in action;
          const item = (
            <DropdownMenuItem
              key={action.label}
              variant={destructive ? "destructive" : "default"}
              disabled={action.disabled}
              className="flex-col items-start gap-0 max-md:min-h-11"
              onSelect={() => {
                opensDialog.current = destructive || ("dialog" in action && action.dialog === true);
                action.onSelect();
              }}
            >
              <span>{action.label}</span>
              {action.hint ? (
                <span className="text-xs text-muted-foreground">{action.hint}</span>
              ) : null}
            </DropdownMenuItem>
          );
          if (!destructive) return item;
          return (
            <Fragment key={action.label}>
              {index > 0 ? <DropdownMenuSeparator /> : null}
              {item}
            </Fragment>
          );
        })}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
