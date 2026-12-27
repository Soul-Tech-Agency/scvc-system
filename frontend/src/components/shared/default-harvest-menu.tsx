"use client";

import { CalendarRange } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";

import { harvestOptionLine } from "@/components/shared/harvest-select";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { useDefaultHarvest } from "@/lib/harvest-filter";

export const DEFAULT_HARVEST_TEXTS = {
  label: "Safra padrão",
  help: "A safra que as telas mostram ao abrir. Em cada tela você ainda pode escolher outra.",
  all: "Todas as safras",
  loading: "Carregando…",
  error: "Não foi possível carregar. Tentar de novo.",
  empty: "Nenhuma safra cadastrada.",
} as const;

const ALL_VALUE = "__todas__";
const HELP_ID = "default-harvest-help";

export function defaultHarvestAnnouncement(name: string | null): string {
  return `${DEFAULT_HARVEST_TEXTS.label}: ${name ?? DEFAULT_HARVEST_TEXTS.all}`;
}

export function DefaultHarvestMenu() {
  const platform = useDefaultHarvest();
  const [announcement, setAnnouncement] = useState("");
  const [open, setOpen] = useState(false);
  const retryRef = useRef<HTMLDivElement>(null);
  const loaded = platform.listStatus === "success";
  const failed = platform.listStatus === "error";

  useEffect(() => {
    if (open && failed) retryRef.current?.focus();
  }, [open, failed]);

  if (!platform.canChoose) return null;

  const name = platform.harvest?.name ?? null;
  const triggerLabel = name ? `${DEFAULT_HARVEST_TEXTS.label}: ${name}` : DEFAULT_HARVEST_TEXTS.label;

  const choose = (value: string) => {
    if (!loaded || !open) return;
    const harvestId = value === ALL_VALUE ? null : value;
    platform.choose(harvestId);
    setAnnouncement(
      defaultHarvestAnnouncement(platform.harvests.find((each) => each.id === harvestId)?.name ?? null),
    );
  };

  let options: ReactNode = null;
  let aside: ReactNode = null;
  if (platform.listStatus === "pending") {
    aside = (
      <div className="flex flex-col gap-1 p-1" aria-hidden="true" data-testid="default-harvest-loading">
        <Skeleton className="h-8" />
        <Skeleton className="h-8" />
      </div>
    );
  } else if (platform.listStatus === "error") {
    aside = (
      <DropdownMenuItem
        ref={retryRef}
        onSelect={(event) => {
          event.preventDefault();
          platform.retry();
        }}
      >
        {DEFAULT_HARVEST_TEXTS.error}
      </DropdownMenuItem>
    );
  } else if (platform.harvests.length === 0) {
    aside = <p className="px-2 py-1.5 text-sm text-muted-foreground">{DEFAULT_HARVEST_TEXTS.empty}</p>;
  } else {
    options = platform.harvests.map((harvest) => (
      <DropdownMenuRadioItem key={harvest.id} value={harvest.id} textValue={harvest.name} className="max-md:min-h-11">
        <span className="flex min-w-0 flex-col items-start">
          <span className="truncate">{harvest.name}</span>
          <span className="text-muted-foreground">{harvestOptionLine(harvest)}</span>
        </span>
      </DropdownMenuRadioItem>
    ));
  }

  return (
    <>
      <DropdownMenu open={open} onOpenChange={setOpen}>
        <DropdownMenuTrigger asChild>
          <Button
            type="button"
            variant="ghost"
            aria-label={triggerLabel}
            title={triggerLabel}
            className="min-w-0 gap-1.5 px-2 max-md:size-11 max-md:px-0"
          >
            <span className="relative inline-flex">
              <CalendarRange aria-hidden="true" className="text-muted-foreground" />
              {platform.id !== null ? (
                <span
                  aria-hidden="true"
                  data-testid="default-harvest-dot"
                  className="absolute -right-0.5 -top-0.5 size-2 rounded-full bg-primary"
                />
              ) : null}
            </span>
            {name ? <span className="max-w-32 truncate max-md:hidden">{name}</span> : null}
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          align="start"
          onFocus={(event) => {
            if (failed && event.target === event.currentTarget) retryRef.current?.focus();
          }}
          className="max-h-(--radix-dropdown-menu-content-available-height) w-72 max-w-[calc(100vw-2rem)] overflow-y-auto"
        >
          <DropdownMenuLabel className="flex flex-col gap-0.5 font-normal">
            <span className="font-medium text-foreground">{DEFAULT_HARVEST_TEXTS.label}</span>
            <span id={HELP_ID} className="text-muted-foreground">
              {DEFAULT_HARVEST_TEXTS.help}
            </span>
          </DropdownMenuLabel>
          <DropdownMenuSeparator />
          <DropdownMenuRadioGroup
            aria-label={DEFAULT_HARVEST_TEXTS.label}
            aria-describedby={HELP_ID}
            value={platform.id ?? ALL_VALUE}
            onValueChange={choose}
          >
            <DropdownMenuRadioItem value={ALL_VALUE} disabled={!loaded} className="max-md:min-h-11">
              {DEFAULT_HARVEST_TEXTS.all}
            </DropdownMenuRadioItem>
            {options}
          </DropdownMenuRadioGroup>
          {aside ? (
            <>
              <DropdownMenuSeparator />
              {aside}
            </>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      <span role="status" aria-live="polite" className="sr-only">
        {open && platform.listStatus === "pending" ? DEFAULT_HARVEST_TEXTS.loading : ""}
      </span>
    </>
  );
}
