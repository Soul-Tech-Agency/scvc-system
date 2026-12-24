"use client";

import { ChevronsUpDown, Lock } from "lucide-react";
import { useState } from "react";

import { COMBOBOX_SHEET_DESCRIPTION } from "@/components/shared/async-combobox";
import { filterOptions } from "@/components/shared/option-combobox";
import { Button } from "@/components/ui/button";
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import type { Catalog } from "../api/types";
import { catalogMetric, groupedMetrics, metricName, metricUnitText } from "../lib/metrics";
import { BUILDER } from "../lib/texts";

export function MeasureCombobox({
  id,
  value,
  catalog,
  onChange,
  onClose,
  ...aria
}: {
  id: string;
  value: string | null;
  catalog: Catalog;
  onChange: (metric: string) => void;
  onClose: () => void;
  "aria-invalid"?: boolean;
  "aria-describedby"?: string;
}) {
  const isWide = useMediaQuery("(min-width: 640px)", true);
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const isLocked = value !== null && catalogMetric(catalog, value) === null;
  const found = new Set(
    filterOptions(
      catalog.metrics.map((metric) => ({ id: metric.id, label: metric.name })),
      search,
    ).map((option) => option.id),
  );
  const groups = groupedMetrics(catalog.metrics.filter((metric) => found.has(metric.id)));

  const changeOpen = (next: boolean) => {
    setOpen(next);
    if (next) return;
    setSearch("");
    onClose();
  };

  const trigger = (
    <Button
      id={id}
      type="button"
      variant="outline"
      role="combobox"
      aria-expanded={open}
      aria-haspopup="listbox"
      aria-required
      className="w-full min-w-0 justify-between font-normal max-md:h-11 aria-invalid:border-destructive"
      {...aria}
    >
      <span className="flex min-w-0 items-center gap-2">
        {isLocked ? <Lock aria-hidden="true" className="text-muted-foreground" /> : null}
        <span className={cn("truncate", value === null && "text-muted-foreground")}>
          {value === null ? BUILDER.chooseMeasure : metricName(value, catalog)}
        </span>
      </span>
      <ChevronsUpDown aria-hidden="true" className="text-muted-foreground" />
    </Button>
  );

  const content = (
    <Command label={BUILDER.searchMeasure} shouldFilter={false} className="rounded-none bg-transparent p-0">
      <CommandInput value={search} onValueChange={setSearch} />
      <CommandList>
        <CommandEmpty>{BUILDER.noMeasure}</CommandEmpty>
        {groups.map((group) => (
          <CommandGroup key={group.id} heading={group.label ?? undefined}>
            {group.metrics.map((metric) => (
              <CommandItem
                key={metric.id}
                value={metric.id}
                data-checked={metric.id === value}
                onSelect={() => {
                  onChange(metric.id);
                  changeOpen(false);
                }}
              >
                <span className="min-w-0 wrap-anywhere">{metric.name}</span>{" "}
                <span className="ml-auto shrink-0 text-muted-foreground">{metricUnitText(metric)}</span>
              </CommandItem>
            ))}
          </CommandGroup>
        ))}
      </CommandList>
      <p aria-live="polite" className="sr-only">
        {BUILDER.measureCount(found.size)}
      </p>
    </Command>
  );

  if (!isWide) {
    return (
      <Sheet open={open} onOpenChange={changeOpen}>
        <SheetTrigger asChild>{trigger}</SheetTrigger>
        <SheetContent side="bottom" className="max-h-svh">
          <SheetHeader>
            <SheetTitle>{BUILDER.measure}</SheetTitle>
            <SheetDescription className="sr-only">{COMBOBOX_SHEET_DESCRIPTION}</SheetDescription>
          </SheetHeader>
          <div className="px-4 pb-4">{content}</div>
        </SheetContent>
      </Sheet>
    );
  }
  return (
    <Popover open={open} onOpenChange={changeOpen}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent align="start" className="w-(--radix-popover-trigger-width) min-w-72 p-0">
        {content}
      </PopoverContent>
    </Popover>
  );
}
