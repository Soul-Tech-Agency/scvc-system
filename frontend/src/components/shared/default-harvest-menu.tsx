"use client";

import { CalendarRange } from "lucide-react";
import { useState } from "react";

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

export function defaultHarvestAnnouncement(name: string | null): string {
  return `${DEFAULT_HARVEST_TEXTS.label}: ${name ?? DEFAULT_HARVEST_TEXTS.all}`;
}

export function DefaultHarvestMenu() {
  const platform = useDefaultHarvest();
  const [announcement, setAnnouncement] = useState("");

  if (!platform.canChoose) return null;

  const name = platform.harvest?.name ?? null;
  const triggerLabel = name ? `${DEFAULT_HARVEST_TEXTS.label}: ${name}` : DEFAULT_HARVEST_TEXTS.label;

  const choose = (value: string) => {
    const harvestId = value === ALL_VALUE ? null : value;
    platform.choose(harvestId);
    setAnnouncement(
      defaultHarvestAnnouncement(platform.harvests.find((each) => each.id === harvestId)?.name ?? null),
    );
  };

  let options;
  if (platform.listStatus === "pending") {
    options = (
      <div className="flex flex-col gap-1 p-1" aria-busy="true">
        <span className="sr-only">{DEFAULT_HARVEST_TEXTS.loading}</span>
        <Skeleton className="h-8" />
        <Skeleton className="h-8" />
      </div>
    );
  } else if (platform.listStatus === "error") {
    options = (
      <DropdownMenuItem
        onSelect={(event) => {
          event.preventDefault();
          platform.retry();
        }}
      >
        {DEFAULT_HARVEST_TEXTS.error}
      </DropdownMenuItem>
    );
  } else if (platform.harvests.length === 0) {
    options = <p className="px-2 py-1.5 text-sm text-muted-foreground">{DEFAULT_HARVEST_TEXTS.empty}</p>;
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
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button
            type="button"
            variant="ghost"
            aria-label={triggerLabel}
            title={triggerLabel}
            className="min-w-0 gap-1.5 px-2 max-md:size-11 max-md:px-0"
          >
            <CalendarRange aria-hidden="true" className="text-muted-foreground" />
            {name ? <span className="max-w-32 truncate max-md:hidden">{name}</span> : null}
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          align="start"
          className="max-h-(--radix-dropdown-menu-content-available-height) w-72 max-w-[calc(100vw-2rem)] overflow-y-auto"
        >
          <DropdownMenuLabel className="flex flex-col gap-0.5 font-normal">
            <span className="font-medium text-foreground">{DEFAULT_HARVEST_TEXTS.label}</span>
            <span className="text-muted-foreground">{DEFAULT_HARVEST_TEXTS.help}</span>
          </DropdownMenuLabel>
          <DropdownMenuSeparator />
          <DropdownMenuRadioGroup
            aria-label={DEFAULT_HARVEST_TEXTS.label}
            value={platform.id ?? ALL_VALUE}
            onValueChange={choose}
          >
            <DropdownMenuRadioItem value={ALL_VALUE} className="max-md:min-h-11">
              {DEFAULT_HARVEST_TEXTS.all}
            </DropdownMenuRadioItem>
            {options}
          </DropdownMenuRadioGroup>
        </DropdownMenuContent>
      </DropdownMenu>
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
    </>
  );
}
