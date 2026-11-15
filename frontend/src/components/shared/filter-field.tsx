"use client";

import { useContext, useLayoutEffect, type ReactNode } from "react";

import { FilterBarContext } from "@/components/shared/filter-bar";
import { cn } from "@/lib/utils";

export type FilterKind = "select" | "combobox" | "period" | "switch";
export type FilterPhonePlacement = "inline" | "sheet";

const BAR_WIDTH: Record<FilterKind, string> = {
  select: "md:w-auto md:[&>*]:min-w-36 md:[&>*]:max-w-64",
  combobox: "md:w-auto md:[&>*]:min-w-36 md:[&>*]:max-w-64",
  period: "md:w-auto",
  switch: "md:w-auto",
};

const FILL = "w-full [&>*]:w-full!";

export type FilterFieldProps = {
  kind: FilterKind;
  phone?: FilterPhonePlacement;
  className?: string;
  children: ReactNode;
};

export function FilterField({ kind, phone = "sheet", className, children }: FilterFieldProps) {
  const { surface, registerInline } = useContext(FilterBarContext);
  const countsAsInline = surface === "phone-bar" && phone === "inline";

  useLayoutEffect(() => {
    if (!countsAsInline) return;
    return registerInline();
  }, [countsAsInline, registerInline]);

  if (surface === "phone-bar" && phone !== "inline") return null;
  if (surface === "sheet" && phone === "inline") return null;

  const fills = surface === "popover" || surface === "sheet";
  return (
    <div
      data-slot="filter-field"
      data-kind={kind}
      className={cn(
        "min-w-0",
        fills ? FILL : surface === "phone-bar" ? "w-auto shrink-0" : ["w-full", BAR_WIDTH[kind]],
        className,
      )}
    >
      {children}
    </div>
  );
}
