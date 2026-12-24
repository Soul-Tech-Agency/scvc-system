"use client";

import { Check, ChevronDown, ChevronUp, ListPlus, Plus, Trash2 } from "lucide-react";
import { useId, useRef, useState, type ReactNode } from "react";
import {
  get,
  useFieldArray,
  useFormState,
  useWatch,
  type ArrayPath,
  type FieldArray,
  type FieldValues,
  type Path,
  type PathValue,
  type UseFormReturn,
} from "react-hook-form";

import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { Button } from "@/components/ui/button";
import { Command, CommandGroup, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { normalizeSearch } from "@/lib/normalize-search";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import {
  LAUDO_SUGGESTIONS,
  LIMIT_KINDS,
  LIMIT_KIND_LABELS,
  LIMIT_UNITS,
  LIMIT_UNIT_LABELS,
  MAX_QUALITY_ITEMS,
  QUALITY_TEXT_MAX,
  isLimitKind,
  isLimitUnit,
  sameItemName,
  type LaudoSuggestion,
} from "../lib/quality";
import { QUALITY_MESSAGES, blankRow, type QualityRowInput } from "../schemas/quality-items-schema";

export const QUALITY_FIELD_TEXTS = {
  add: "Adicionar item",
  fromLaudo: "Adicionar do laudo",
  laudoDescription: "Marque os itens do laudo que o padrão exige.",
  laudoSearch: "Buscar item do laudo",
  alreadyIn: "Já está no padrão",
  cancel: "Cancelar",
  empty: "Nenhum item.",
  limitCleared: "Limite limpo: o tipo mudou.",
  item: "Item",
  kind: "Tipo de limite",
  limit: "Limite",
  allowed: "Permitido",
  text: "Texto",
  yes: "Sim",
  no: "Não",
};

export function addLaudoLabel(count: number): string {
  return count === 1 ? "Adicionar 1 item" : `Adicionar ${count} itens`;
}

function addedText(count: number): string {
  return count === 1 ? "1 item adicionado." : `${count} itens adicionados.`;
}

function movedText(position: number, total: number, from: number): string {
  return `Item ${from} movido para a posição ${position} de ${total}.`;
}

function rowFromSuggestion(suggestion: LaudoSuggestion): QualityRowInput {
  return blankRow({ name: suggestion.name, kind: suggestion.kind, unit: suggestion.unit, text: suggestion.text });
}

function sanitizeDecimal(text: string): string {
  let result = "";
  let separator = false;
  for (const character of text) {
    if (character === "," || character === ".") {
      if (separator) continue;
      separator = true;
      result += ",";
    } else if (/\d/.test(character)) {
      result += character;
    }
  }
  return result;
}

function LaudoPicker({
  rows,
  disabled,
  onAdd,
}: {
  rows: readonly QualityRowInput[];
  disabled: boolean;
  onAdd: (suggestions: LaudoSuggestion[]) => void;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [picked, setPicked] = useState<ReadonlySet<string>>(() => new Set());
  const added = useRef(false);
  const taken = (suggestion: LaudoSuggestion) => rows.some((row) => sameItemName(row.name, suggestion.name));
  const query = normalizeSearch(search);
  const listed = LAUDO_SUGGESTIONS.filter((suggestion) => normalizeSearch(suggestion.label).includes(query));

  const changeOpen = (next: boolean) => {
    setOpen(next);
    if (!next) {
      setSearch("");
      setPicked(new Set());
    }
  };

  const toggle = (label: string) =>
    setPicked((previous) => {
      const next = new Set(previous);
      if (next.has(label)) next.delete(label);
      else next.add(label);
      return next;
    });

  const confirm = () => {
    const chosen = LAUDO_SUGGESTIONS.filter((suggestion) => picked.has(suggestion.label) && !taken(suggestion));
    added.current = chosen.length > 0;
    changeOpen(false);
    if (chosen.length > 0) onAdd(chosen);
  };

  const keepFocusOnAddedItem = (event: Event) => {
    if (!added.current) return;
    added.current = false;
    event.preventDefault();
  };

  const trigger = (
    <Button type="button" variant="outline" disabled={disabled} className="max-md:h-11 max-md:w-full">
      <ListPlus aria-hidden="true" data-icon="inline-start" />
      {QUALITY_FIELD_TEXTS.fromLaudo}
    </Button>
  );

  const content = (
    <div className="flex min-h-0 flex-col gap-2">
      <Command label={QUALITY_FIELD_TEXTS.laudoSearch} shouldFilter={false} className="rounded-none bg-transparent p-0">
        <CommandInput
          value={search}
          onValueChange={setSearch}
          placeholder={QUALITY_FIELD_TEXTS.laudoSearch}
          aria-label={QUALITY_FIELD_TEXTS.laudoSearch}
        />
        <CommandList className="max-h-72">
          <CommandGroup>
            {listed.map((suggestion) => {
              const already = taken(suggestion);
              const checked = picked.has(suggestion.label);
              return (
                <CommandItem
                  key={suggestion.label}
                  value={suggestion.label}
                  disabled={already}
                  aria-checked={already ? undefined : checked}
                  data-checked={checked}
                  onSelect={() => toggle(suggestion.label)}
                  className="items-start gap-2 max-md:min-h-11"
                >
                  <span
                    aria-hidden="true"
                    data-state={checked || already ? "checked" : "unchecked"}
                    className="mt-0.5 flex size-4 shrink-0 items-center justify-center rounded-[4px] border border-input data-[state=checked]:border-primary data-[state=checked]:bg-primary data-[state=checked]:text-primary-foreground"
                  >
                    {checked || already ? <Check className="size-3.5" /> : null}
                  </span>
                  <span className="flex min-w-0 flex-col">
                    <span>{suggestion.label}</span>
                    {already ? <span className="text-muted-foreground">{QUALITY_FIELD_TEXTS.alreadyIn}</span> : null}
                  </span>
                </CommandItem>
              );
            })}
          </CommandGroup>
        </CommandList>
      </Command>
      <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
        <Button type="button" variant="outline" className="max-md:h-11" onClick={() => changeOpen(false)}>
          {QUALITY_FIELD_TEXTS.cancel}
        </Button>
        <Button type="button" className="max-md:h-11" disabled={picked.size === 0} onClick={confirm}>
          {addLaudoLabel(picked.size)}
        </Button>
      </div>
    </div>
  );

  if (!isDesktop) {
    return (
      <Sheet open={open} onOpenChange={changeOpen}>
        <SheetTrigger asChild>{trigger}</SheetTrigger>
        <SheetContent side="bottom" className="max-h-svh" onCloseAutoFocus={keepFocusOnAddedItem}>
          <SheetHeader>
            <SheetTitle>{QUALITY_FIELD_TEXTS.fromLaudo}</SheetTitle>
            <SheetDescription className="sr-only">{QUALITY_FIELD_TEXTS.laudoDescription}</SheetDescription>
          </SheetHeader>
          <div className="px-4 pb-4">{content}</div>
        </SheetContent>
      </Sheet>
    );
  }
  return (
    <Popover open={open} onOpenChange={changeOpen}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent
        align="start"
        className="max-h-(--radix-popover-content-available-height) w-96 p-2"
        aria-label={QUALITY_FIELD_TEXTS.fromLaudo}
        aria-describedby={undefined}
        onCloseAutoFocus={keepFocusOnAddedItem}
      >
        <p className="px-1 pb-1 font-medium">{QUALITY_FIELD_TEXTS.fromLaudo}</p>
        <p className="sr-only">{QUALITY_FIELD_TEXTS.laudoDescription}</p>
        {content}
      </PopoverContent>
    </Popover>
  );
}

function VisibleLabel({ visible, hidden }: { visible: string; hidden: string }) {
  return (
    <>
      <span aria-hidden="true">{visible}</span>
      <span className="sr-only">{hidden}</span>
    </>
  );
}

export type QualityItemsFieldProps<TFieldValues extends FieldValues, TTransformed extends FieldValues> = {
  form: UseFormReturn<TFieldValues, unknown, TTransformed>;
  name: ArrayPath<TFieldValues>;
  legend: ReactNode;
  emptyText?: string;
  notice?: ReactNode;
  action?: ReactNode;
  onListChange?: () => void;
  disabled?: boolean;
};

export function QualityItemsField<TFieldValues extends FieldValues, TTransformed extends FieldValues>({
  form,
  name,
  legend,
  emptyText,
  notice,
  action,
  onListChange,
  disabled = false,
}: QualityItemsFieldProps<TFieldValues, TTransformed>) {
  const id = useId();
  const listPath = name as unknown as Path<TFieldValues>;
  const { fields, append, remove, move } = useFieldArray({ control: form.control, name });
  const watched = useWatch({ control: form.control, name: listPath }) as unknown;
  const rows: QualityRowInput[] = Array.isArray(watched) ? (watched as QualityRowInput[]) : [];
  const { errors } = useFormState({ control: form.control, name: listPath });
  const listError = get(errors, name) as { message?: string; root?: { message?: string } } | undefined;
  const rootMessage = listError?.root?.message ?? listError?.message;
  const [status, setStatus] = useState("");
  const addRef = useRef<HTMLButtonElement>(null);
  const full = rows.length >= MAX_QUALITY_ITEMS;
  const fullId = `${id}-full`;
  const rootId = `${id}-error`;

  const announce = (text: string) => setStatus((previous) => (previous === text ? `${text} ` : text));
  const path = (index: number, key: keyof QualityRowInput) => `${name}.${index}.${key}` as Path<TFieldValues>;
  const set = (index: number, key: keyof QualityRowInput, value: string) =>
    form.setValue(path(index, key), value as PathValue<TFieldValues, Path<TFieldValues>>, {
      shouldDirty: true,
      shouldValidate: form.formState.isSubmitted,
    });
  const changed = () => onListChange?.();

  const focusLater = (target: Path<TFieldValues>) => window.setTimeout(() => form.setFocus(target), 0);

  const addBlank = () => {
    if (full) return;
    changed();
    append(blankRow() as FieldArray<TFieldValues, ArrayPath<TFieldValues>>, { shouldFocus: false });
    focusLater(path(rows.length, "name"));
  };

  const addSuggestions = (suggestions: LaudoSuggestion[]) => {
    const room = Math.max(MAX_QUALITY_ITEMS - rows.length, 0);
    const chosen = suggestions.slice(0, room);
    if (chosen.length === 0) return;
    changed();
    const first = chosen[0];
    const focusKey: keyof QualityRowInput = first?.kind === "yes_no" ? "allowed" : first?.kind === "text" ? "text" : "value";
    append(chosen.map(rowFromSuggestion) as FieldArray<TFieldValues, ArrayPath<TFieldValues>>[], {
      shouldFocus: false,
    });
    focusLater(path(rows.length, focusKey));
    announce(addedText(chosen.length));
  };

  const focusById = (elementId: string) => window.setTimeout(() => document.getElementById(elementId)?.focus(), 0);

  const moveRow = (from: number, to: number, fieldId: string) => {
    if (to < 0 || to >= rows.length) return;
    changed();
    move(from, to);
    announce(movedText(to + 1, rows.length, from + 1));
    const direction = to < from ? "up" : "down";
    const edge = (direction === "up" && to === 0) || (direction === "down" && to === rows.length - 1);
    focusById(`${id}-${fieldId}-${edge ? (direction === "up" ? "down" : "up") : direction}`);
  };

  const removeRow = (index: number) => {
    changed();
    const hasNext = index + 1 < fields.length;
    remove(index);
    window.setTimeout(() => {
      if (hasNext) form.setFocus(path(index, "name"));
      else addRef.current?.focus();
    }, 0);
  };

  const changeKind = (index: number, next: string) => {
    if (!isLimitKind(next) || rows[index]?.kind === next) return;
    changed();
    set(index, "kind", next);
    set(index, "value", "");
    set(index, "allowed", "");
    set(index, "text", "");
    set(index, "unit", "percent");
    announce(QUALITY_FIELD_TEXTS.limitCleared);
  };

  return (
    <fieldset
      className="flex min-w-0 flex-col gap-3"
      aria-describedby={rootMessage ? rootId : undefined}
      disabled={disabled}
    >
      <legend className="mb-3 text-base font-semibold">{legend}</legend>
      {notice}
      {action ? <div className="flex flex-wrap gap-2">{action}</div> : null}
      {rows.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          {[QUALITY_FIELD_TEXTS.empty, emptyText].filter(Boolean).join(" ")}
        </p>
      ) : (
        <ol className="flex flex-col gap-3">
          {fields.map((item, index) => {
            const row = rows[index];
            if (!row) return null;
            const number = index + 1;
            return (
              <li
                key={item.id}
                className="flex flex-col gap-3 rounded-lg border p-3 md:grid md:grid-cols-[1.5rem_minmax(0,1fr)_10rem_minmax(12rem,1fr)_auto] md:items-start md:gap-3 md:rounded-none md:border-0 md:border-b md:p-0 md:pb-3"
              >
                <p className="font-medium md:pt-8 md:text-right md:font-normal md:text-muted-foreground md:tabular-nums">
                  <span className="md:hidden">{`${QUALITY_FIELD_TEXTS.item} `}</span>
                  {number}
                </p>
                <FormField
                  control={form.control}
                  name={path(index, "name")}
                  label={<VisibleLabel visible={QUALITY_FIELD_TEXTS.item} hidden={`Nome do item ${number}`} />}
                  render={({ field, controlProps }) => (
                    <Input
                      {...controlProps}
                      ref={field.ref}
                      name={field.name}
                      value={String(field.value ?? "")}
                      onChange={(event) => {
                        changed();
                        field.onChange(event.target.value);
                      }}
                      onBlur={field.onBlur}
                      maxLength={QUALITY_TEXT_MAX}
                      autoComplete="off"
                      className="max-md:h-11"
                    />
                  )}
                />
                <FormField
                  control={form.control}
                  name={path(index, "kind")}
                  label={<VisibleLabel visible={QUALITY_FIELD_TEXTS.kind} hidden={`Tipo de limite do item ${number}`} />}
                  render={({ field, controlProps }) => (
                    <Select
                      value={String(field.value)}
                      onValueChange={(next) => changeKind(index, next)}
                      onOpenChange={(open) => {
                        if (!open) field.onBlur();
                      }}
                    >
                      <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                        <SelectValue>{isLimitKind(row.kind) ? LIMIT_KIND_LABELS[row.kind] : null}</SelectValue>
                      </SelectTrigger>
                      <SelectContent position="popper" align="start">
                        {LIMIT_KINDS.map((kind) => (
                          <SelectItem key={kind} value={kind}>
                            {LIMIT_KIND_LABELS[kind]}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  )}
                />
                {row.kind === "maximum" ? (
                  <div className="grid grid-cols-[minmax(0,1fr)_7rem] items-start gap-2">
                    <FormField
                      control={form.control}
                      name={path(index, "value")}
                      label={<VisibleLabel visible={QUALITY_FIELD_TEXTS.limit} hidden={`Limite do item ${number}`} />}
                      render={({ field, controlProps }) => (
                        <NumberTextInput
                          {...controlProps}
                          ref={field.ref}
                          name={field.name}
                          value={String(field.value ?? "")}
                          sanitize={sanitizeDecimal}
                          onChange={(next) => {
                            changed();
                            field.onChange(next);
                          }}
                          onBlur={field.onBlur}
                          inputMode="decimal"
                          className="text-right tabular-nums max-md:h-11"
                        />
                      )}
                    />
                    <FormField
                      control={form.control}
                      name={path(index, "unit")}
                      label={`Unidade do item ${number}`}
                      hideLabel
                      className="md:pt-[1.375rem] max-md:pt-[1.375rem]"
                      render={({ field, controlProps }) => (
                        <Select
                          value={String(field.value)}
                          onValueChange={(next) => {
                            if (!isLimitUnit(next)) return;
                            changed();
                            field.onChange(next);
                          }}
                          onOpenChange={(open) => {
                            if (!open) field.onBlur();
                          }}
                        >
                          <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                            <SelectValue>{isLimitUnit(row.unit) ? LIMIT_UNIT_LABELS[row.unit] : null}</SelectValue>
                          </SelectTrigger>
                          <SelectContent position="popper" align="start">
                            {LIMIT_UNITS.map((unit) => (
                              <SelectItem key={unit} value={unit}>
                                {LIMIT_UNIT_LABELS[unit]}
                              </SelectItem>
                            ))}
                          </SelectContent>
                        </Select>
                      )}
                    />
                  </div>
                ) : row.kind === "yes_no" ? (
                  <FormField
                    control={form.control}
                    name={path(index, "allowed")}
                    label={<VisibleLabel visible={QUALITY_FIELD_TEXTS.allowed} hidden={`Permitido no item ${number}`} />}
                    render={({ field, controlProps }) => (
                      <Select
                        value={String(field.value ?? "")}
                        onValueChange={(next) => {
                          if (next !== "yes" && next !== "no") return;
                          changed();
                          field.onChange(next);
                        }}
                        onOpenChange={(open) => {
                          if (!open) field.onBlur();
                        }}
                      >
                        <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                          <SelectValue>
                            {row.allowed === "yes" ? QUALITY_FIELD_TEXTS.yes : row.allowed === "no" ? QUALITY_FIELD_TEXTS.no : null}
                          </SelectValue>
                        </SelectTrigger>
                        <SelectContent position="popper" align="start">
                          <SelectItem value="yes">{QUALITY_FIELD_TEXTS.yes}</SelectItem>
                          <SelectItem value="no">{QUALITY_FIELD_TEXTS.no}</SelectItem>
                        </SelectContent>
                      </Select>
                    )}
                  />
                ) : (
                  <FormField
                    control={form.control}
                    name={path(index, "text")}
                    label={<VisibleLabel visible={QUALITY_FIELD_TEXTS.text} hidden={`Texto do item ${number}`} />}
                    render={({ field, controlProps }) => (
                      <Input
                        {...controlProps}
                        ref={field.ref}
                        name={field.name}
                        value={String(field.value ?? "")}
                        onChange={(event) => {
                          changed();
                          field.onChange(event.target.value);
                        }}
                        onBlur={field.onBlur}
                        maxLength={QUALITY_TEXT_MAX}
                        autoComplete="off"
                        className="max-md:h-11"
                      />
                    )}
                  />
                )}
                <div className="flex gap-1 md:pt-[1.375rem]">
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    id={`${id}-${item.id}-up`}
                    aria-label={`Subir o item ${number}`}
                    disabled={index === 0}
                    onClick={() => moveRow(index, index - 1, item.id)}
                    className="max-md:size-11"
                  >
                    <ChevronUp aria-hidden="true" />
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    id={`${id}-${item.id}-down`}
                    aria-label={`Descer o item ${number}`}
                    disabled={index === rows.length - 1}
                    onClick={() => moveRow(index, index + 1, item.id)}
                    className="max-md:size-11"
                  >
                    <ChevronDown aria-hidden="true" />
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    aria-label={`Remover o item ${number}`}
                    onClick={() => removeRow(index)}
                    className="max-md:size-11"
                  >
                    <Trash2 aria-hidden="true" />
                  </Button>
                </div>
              </li>
            );
          })}
        </ol>
      )}
      {rootMessage ? <FieldErrorMessage id={rootId} message={rootMessage} /> : null}
      <div className="flex flex-col gap-2 md:flex-row md:flex-wrap md:items-center">
        <Button
          ref={addRef}
          type="button"
          variant="outline"
          disabled={full}
          aria-describedby={full ? fullId : undefined}
          onClick={addBlank}
          className={cn("max-md:h-11 max-md:w-full")}
        >
          <Plus aria-hidden="true" data-icon="inline-start" />
          {QUALITY_FIELD_TEXTS.add}
        </Button>
        <LaudoPicker rows={rows} disabled={full} onAdd={addSuggestions} />
        {full ? (
          <p id={fullId} className="text-sm text-muted-foreground">
            {QUALITY_MESSAGES.tooMany}
          </p>
        ) : null}
      </div>
      <p role="status" aria-live="polite" className="sr-only">
        {status}
      </p>
    </fieldset>
  );
}
