"use client";

import { MoreHorizontal } from "lucide-react";
import Link from "next/link";
import { Fragment } from "react";

import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { cn } from "@/lib/utils";

export type MenuEntry =
  | { kind: "link"; label: string; href: string }
  | { kind: "action"; label: string; onSelect: () => void; disabledReason?: string | null }
  | { kind: "destructive"; label: string; onSelect: () => void; disabledReason?: string | null };

function ItemText({ label, reason }: { label: string; reason?: string | null }) {
  if (!reason) return <>{label}</>;
  return (
    <span className="flex flex-col">
      <span>{label}</span>
      <span className="text-xs text-muted-foreground">{reason}</span>
    </span>
  );
}

export function ActionsMenu({
  label,
  entries,
  className,
}: {
  label: string;
  entries: readonly MenuEntry[];
  className?: string;
}) {
  if (entries.length === 0) return null;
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
      <DropdownMenuContent align="end" className="w-auto min-w-52">
        {entries.map((entry, index) => {
          if (entry.kind === "link") {
            return (
              <DropdownMenuItem key={entry.label} asChild className="max-md:min-h-11">
                <Link href={entry.href}>{entry.label}</Link>
              </DropdownMenuItem>
            );
          }
          const disabled = Boolean(entry.disabledReason);
          const item = (
            <DropdownMenuItem
              key={entry.label}
              variant={entry.kind === "destructive" ? "destructive" : "default"}
              disabled={disabled}
              className="max-md:min-h-11"
              onSelect={entry.onSelect}
            >
              <ItemText label={entry.label} reason={entry.disabledReason} />
            </DropdownMenuItem>
          );
          if (entry.kind !== "destructive") return item;
          return (
            <Fragment key={entry.label}>
              {index > 0 ? <DropdownMenuSeparator /> : null}
              {item}
            </Fragment>
          );
        })}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
