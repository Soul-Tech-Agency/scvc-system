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

export type RowAction =
  | { label: string; href: string }
  | { label: string; onSelect: () => void; destructive: true };

export function RowActions({ name, actions }: { name: string; actions: readonly RowAction[] }) {
  if (actions.length === 0) return null;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label={`Ações de ${name}`}
          className="max-md:size-11"
        >
          <MoreHorizontal aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto min-w-48">
        {actions.map((action, index) => {
          if ("href" in action) {
            return (
              <DropdownMenuItem key={action.label} asChild className="max-md:min-h-11">
                <Link href={action.href}>{action.label}</Link>
              </DropdownMenuItem>
            );
          }
          return (
            <Fragment key={action.label}>
              {index > 0 ? <DropdownMenuSeparator /> : null}
              <DropdownMenuItem
                variant="destructive"
                className="max-md:min-h-11"
                onSelect={action.onSelect}
              >
                {action.label}
              </DropdownMenuItem>
            </Fragment>
          );
        })}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
