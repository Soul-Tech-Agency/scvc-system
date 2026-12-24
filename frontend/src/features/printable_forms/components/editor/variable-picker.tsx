"use client";

import { Plus } from "lucide-react";
import { useState, type ReactNode } from "react";

import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { Popover, PopoverAnchor, PopoverContent } from "@/components/ui/popover";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";

import { matchesSearch, type PickerGroup, type PickerItem } from "../../lib/catalog";

export const PICKER_TEXTS = {
  title: "Inserir variável",
  search: "Buscar variável",
  empty: "Nenhuma variável encontrada.",
  noSourceHint: "Os dados de um contrato ou de um parceiro aparecem quando você escolhe os dados do documento.",
  newFreeField: "Novo campo livre…",
  example: "ex.:",
};

export type VariablePickerProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onClosed: () => void;
  groups: readonly PickerGroup[];
  limitReason: string | null;
  freeFieldReason: string | null;
  showNoSourceHint: boolean;
  onChoose: (item: PickerItem) => void;
  onNewFreeField: () => void;
  phone: boolean;
  anchor: ReactNode;
};

function PickerBody({
  groups,
  limitReason,
  freeFieldReason,
  showNoSourceHint,
  onChoose,
  onNewFreeField,
  phone,
}: Omit<VariablePickerProps, "open" | "onOpenChange" | "onClosed" | "anchor">) {
  const [search, setSearch] = useState("");
  const visible = groups
    .map((group) => ({ ...group, items: group.items.filter((item) => matchesSearch(item, search)) }))
    .filter((group) => group.items.length > 0 || group.key === "free_fields");
  const anyItem = visible.some((group) => group.items.length > 0);
  const itemClass = phone ? "min-h-11" : undefined;
  return (
    <Command shouldFilter={false} loop={false} label={PICKER_TEXTS.search}>
      <CommandInput value={search} onValueChange={setSearch} placeholder={PICKER_TEXTS.search} aria-label={PICKER_TEXTS.search} autoFocus={!phone} className={phone ? "h-11" : undefined} />
      {limitReason ? <p className="px-3 py-2 text-sm text-destructive">{limitReason}</p> : null}
      <CommandList className="max-h-80">
        {!anyItem ? (
          <CommandEmpty>
            <span className="block">{PICKER_TEXTS.empty}</span>
            {showNoSourceHint ? <span className="mt-1 block text-muted-foreground">{PICKER_TEXTS.noSourceHint}</span> : null}
          </CommandEmpty>
        ) : null}
        {visible.map((group) => (
          <CommandGroup key={group.key} heading={group.label}>
            {group.items.map((item) => (
              <CommandItem
                key={item.id}
                value={item.id}
                disabled={limitReason !== null}
                aria-disabled={limitReason !== null}
                onSelect={() => onChoose(item)}
                className={itemClass}
              >
                <span className="flex-1">{item.label}</span>
                {item.sample ? (
                  <span className="truncate text-xs text-muted-foreground">{`${PICKER_TEXTS.example} ${item.sample}`}</span>
                ) : null}
              </CommandItem>
            ))}
            {group.key === "free_fields" ? (
              <>
                <CommandItem
                  value="new-free-field"
                  disabled={freeFieldReason !== null}
                  aria-disabled={freeFieldReason !== null}
                  onSelect={onNewFreeField}
                  className={itemClass}
                >
                  <Plus aria-hidden="true" />
                  {PICKER_TEXTS.newFreeField}
                </CommandItem>
                {freeFieldReason ? <p className="px-2 py-1 text-xs text-muted-foreground">{freeFieldReason}</p> : null}
              </>
            ) : null}
          </CommandGroup>
        ))}
      </CommandList>
    </Command>
  );
}

export function VariablePicker({ open, onOpenChange, onClosed, anchor, ...props }: VariablePickerProps) {
  if (props.phone) {
    return (
      <>
        {anchor}
        <Sheet open={open} onOpenChange={onOpenChange}>
          <SheetContent
            side="bottom"
            className="max-h-[85dvh]"
            onCloseAutoFocus={(event) => {
              event.preventDefault();
              onClosed();
            }}
          >
            <SheetHeader>
              <SheetTitle>{PICKER_TEXTS.title}</SheetTitle>
              <SheetDescription className="sr-only">{PICKER_TEXTS.search}</SheetDescription>
            </SheetHeader>
            {open ? <PickerBody {...props} /> : null}
          </SheetContent>
        </Sheet>
      </>
    );
  }
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverAnchor asChild>{anchor}</PopoverAnchor>
      <PopoverContent
        align="start"
        className="w-96 max-w-[calc(100vw-2rem)] p-0"
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          onClosed();
        }}
      >
        {open ? <PickerBody {...props} /> : null}
      </PopoverContent>
    </Popover>
  );
}
