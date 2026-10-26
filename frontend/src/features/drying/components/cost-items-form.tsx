"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { AlertCircle, Check, ChevronDown, ChevronUp, Info, Plus, RefreshCw, Trash2 } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useId, useRef, useState, type FormEvent, type ReactElement } from "react";
import { Controller, useFieldArray, useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PercentInput } from "@/components/shared/percent-input";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Command, CommandGroup, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { normalizeSearch } from "@/lib/normalize-search";
import { notify } from "@/lib/notify";
import { useMediaQuery } from "@/lib/use-media-query";

import { MAX_COST_ITEMS, useCostItems, useExpenseCategories, useUpdateCostItems, type CostItem, type CostItemInput, type ExpenseCategory } from "../api/cost";
import { READ_ONLY_TEXT } from "../lib/labels";
import { CATEGORIES_PATH, COST_PATH } from "../lib/paths";
import {
  SHARE_MESSAGE,
  costItemsBodyOf,
  costItemsInputOf,
  costItemsSchema,
  sentRows,
  type CostItemRow,
  type CostItemsInput,
  type CostItemsValues,
} from "../schemas/cost-items-schema";

export const COST_ITEMS_TEXTS = {
  title: "O que entra no custo da secagem",
  crumb: "O que entra no custo",
  parent: "Custo da secagem",
  description: "Escolha as categorias de despesa que são gasto de secar e limpar e quanto de cada uma é do secador.",
  legend: "Categorias",
  share: "Percentual",
  add: "Adicionar categorias",
  pickerDescription: "Marque as categorias de despesa que entram no custo da secagem.",
  search: "Buscar categoria",
  alreadyIn: "Já está no custo",
  noneFound: "Nenhuma categoria encontrada.",
  notFound: "Não achou a categoria? Cadastre em",
  categoriesLink: "Categorias",
  newTab: "abre em outra aba",
  refresh: "Atualizar",
  cancel: "Cancelar",
  hint: "Use menos de 100% quando parte da conta não é do secador. Exemplo: 80% da energia.",
  empty: "Nenhuma categoria. Adicione as que entram no custo.",
  max: "No máximo 50 categorias.",
  noPermission: "Você não tem permissão para ver as categorias.",
  removed: "Categoria removida",
  removedLine: "Ela foi removida no financeiro e não conta mais. Ao salvar, ela sai da lista.",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Alterações salvas.",
  back: "Voltar",
  refreshCategories: "Atualizar categorias",
  emptyTitle: "Tirar tudo do custo da secagem?",
  emptyText: "O custo da secagem passa a ser R$ 0,00 até você escolher categorias de novo.",
  emptyConfirm: "Salvar sem categorias",
  loadError: "Não foi possível carregar as categorias. Tentar de novo.",
};

const TRAIL = [{ label: COST_ITEMS_TEXTS.parent, href: COST_PATH }] as const;

type CostForm = UseFormReturn<CostItemsInput, unknown, CostItemsValues>;

export function addCategoriesLabel(count: number): string {
  return count === 1 ? "Adicionar 1 categoria" : `Adicionar ${count} categorias`;
}

function addedText(count: number): string {
  return count === 1 ? "1 categoria adicionada." : `${count} categorias adicionadas.`;
}

function rowName(row: CostItemRow): string {
  return row.category_name ?? COST_ITEMS_TEXTS.removed;
}

function CategoryPicker({ rows, disabled, onAdd }: { rows: readonly CostItemRow[]; disabled: boolean; onAdd: (categories: ExpenseCategory[]) => void }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const canCreate = useCan("category:create");
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [picked, setPicked] = useState<ReadonlySet<string>>(() => new Set());
  const categories = useExpenseCategories({ enabled: open });
  const taken = (category: ExpenseCategory) => rows.some((row) => row.category_id === category.id);
  const query = normalizeSearch(search);
  const listed = (categories.data ?? []).filter((category) => normalizeSearch(category.name).includes(query));

  const changeOpen = (next: boolean) => {
    setOpen(next);
    if (!next) {
      setSearch("");
      setPicked(new Set());
    }
  };

  const toggle = (id: string) =>
    setPicked((previous) => {
      const next = new Set(previous);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const confirm = () => {
    const chosen = (categories.data ?? []).filter((category) => picked.has(category.id) && !taken(category));
    changeOpen(false);
    if (chosen.length > 0) onAdd(chosen);
  };

  const trigger = (
    <Button type="button" variant="outline" disabled={disabled} className="max-md:h-11 max-md:w-full">
      <Plus aria-hidden="true" data-icon="inline-start" />
      {COST_ITEMS_TEXTS.add}
    </Button>
  );

  const content = (
    <div className="flex flex-col gap-2">
      <Command label={COST_ITEMS_TEXTS.search} shouldFilter={false} className="rounded-none bg-transparent p-0">
        <CommandInput value={search} onValueChange={setSearch} placeholder={COST_ITEMS_TEXTS.search} aria-label={COST_ITEMS_TEXTS.search} />
        <CommandList className="max-h-72" aria-busy={categories.isPending || undefined}>
          <CommandGroup>
            {categories.isPending ? (
              <div className="flex flex-col gap-1 p-1">
                {Array.from({ length: 3 }, (_, index) => (
                  <Skeleton key={index} className="h-8" />
                ))}
              </div>
            ) : categories.isError ? (
              <CommandItem value="__retry__" onSelect={() => void categories.refetch()}>
                {COST_ITEMS_TEXTS.loadError}
              </CommandItem>
            ) : listed.length === 0 ? (
              <p className="px-2 py-1.5 text-sm text-muted-foreground">{COST_ITEMS_TEXTS.noneFound}</p>
            ) : (
              listed.map((category) => {
                const already = taken(category);
                const checked = picked.has(category.id);
                return (
                  <CommandItem
                    key={category.id}
                    value={category.id}
                    disabled={already}
                    aria-checked={already ? undefined : checked}
                    data-checked={checked}
                    onSelect={() => toggle(category.id)}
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
                      <span>{category.name}</span>
                      {already ? <span className="text-muted-foreground">{COST_ITEMS_TEXTS.alreadyIn}</span> : null}
                    </span>
                  </CommandItem>
                );
              })
            )}
          </CommandGroup>
        </CommandList>
      </Command>
      <div className="flex flex-wrap items-center gap-x-2 px-1 text-sm text-muted-foreground">
        {canCreate ? (
          <p>
            {`${COST_ITEMS_TEXTS.notFound} `}
            <Link href={CATEGORIES_PATH} target="_blank" rel="noopener noreferrer" className="underline underline-offset-3">
              {COST_ITEMS_TEXTS.categoriesLink}
              <span className="sr-only">{`, ${COST_ITEMS_TEXTS.newTab}`}</span>
            </Link>
            .
          </p>
        ) : null}
        <Button type="button" variant="link" className="h-auto px-0" onClick={() => void categories.refetch()}>
          {COST_ITEMS_TEXTS.refresh}
        </Button>
      </div>
      <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
        <Button type="button" variant="outline" className="max-md:h-11" onClick={() => changeOpen(false)}>
          {COST_ITEMS_TEXTS.cancel}
        </Button>
        <Button type="button" className="max-md:h-11" disabled={picked.size === 0} onClick={confirm}>
          {addCategoriesLabel(picked.size)}
        </Button>
      </div>
    </div>
  );

  if (!isDesktop) {
    return (
      <Sheet open={open} onOpenChange={changeOpen}>
        <SheetTrigger asChild>{trigger}</SheetTrigger>
        <SheetContent side="bottom" className="max-h-svh">
          <SheetHeader>
            <SheetTitle>{COST_ITEMS_TEXTS.add}</SheetTitle>
            <SheetDescription className="sr-only">{COST_ITEMS_TEXTS.pickerDescription}</SheetDescription>
          </SheetHeader>
          <div className="px-4 pb-4">{content}</div>
        </SheetContent>
      </Sheet>
    );
  }
  return (
    <Popover open={open} onOpenChange={changeOpen}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent align="start" className="w-96 p-2" aria-label={COST_ITEMS_TEXTS.add} aria-describedby={undefined}>
        <p className="px-1 pb-1 font-medium">{COST_ITEMS_TEXTS.add}</p>
        <p className="sr-only">{COST_ITEMS_TEXTS.pickerDescription}</p>
        {content}
      </PopoverContent>
    </Popover>
  );
}

function DesktopTip({ label, children }: { label: string; children: ReactElement }) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  if (!isDesktop) return children;
  return (
    <Tooltip>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  );
}

function CostItemsField({ form }: { form: CostForm }) {
  const id = useId();
  const canReadCategories = useCan("category:read");
  const { fields, append, remove, move } = useFieldArray({ control: form.control, name: "items" });
  const rows = useWatch({ control: form.control, name: "items" });
  const { errors } = useFormState({ control: form.control, name: "items" });
  const [status, setStatus] = useState("");
  const addRef = useRef<HTMLDivElement>(null);
  const full = rows.length >= MAX_COST_ITEMS;
  const fullId = `${id}-full`;

  const announce = (text: string) => setStatus((previous) => (previous === text ? `${text} ` : text));
  const removeId = (fieldId: string) => `${id}-${fieldId}-remove`;
  const later = (action: () => void) => window.setTimeout(action, 0);
  const focusRow = (index: number) => {
    const row = form.getValues(`items.${index}`);
    const field = fields[index];
    if (!row || !field) return;
    if (row.category_name === null) document.getElementById(removeId(field.id))?.focus();
    else form.setFocus(`items.${index}.share`);
  };

  const addCategories = (categories: ExpenseCategory[]) => {
    const chosen = categories.slice(0, Math.max(MAX_COST_ITEMS - rows.length, 0));
    if (chosen.length === 0) return;
    const start = rows.length;
    append(
      chosen.map((category) => ({ category_id: category.id, category_name: category.name, share: "100" })),
      { shouldFocus: false },
    );
    later(() => form.setFocus(`items.${start}.share`));
    announce(addedText(chosen.length));
  };

  const moveRow = (from: number, to: number, fieldId: string) => {
    if (to < 0 || to >= rows.length) return;
    const row = rows[from];
    move(from, to);
    if (row) announce(`${rowName(row)} movida para a posição ${to + 1} de ${rows.length}.`);
    const direction = to < from ? "up" : "down";
    const edge = (direction === "up" && to === 0) || (direction === "down" && to === rows.length - 1);
    later(() => document.getElementById(`${id}-${fieldId}-${edge ? (direction === "up" ? "down" : "up") : direction}`)?.focus());
  };

  const removeRow = (index: number) => {
    const hasNext = index + 1 < fields.length;
    remove(index);
    later(() => {
      if (hasNext) focusRow(index);
      else addRef.current?.querySelector("button")?.focus();
    });
  };

  return (
    <fieldset className="flex min-w-0 flex-col gap-3">
      <legend className="mb-3 text-base font-semibold">{COST_ITEMS_TEXTS.legend}</legend>
      {rows.length === 0 ? (
        <p className="text-sm text-muted-foreground">{COST_ITEMS_TEXTS.empty}</p>
      ) : (
        <ol className="flex flex-col gap-3">
          {fields.map((item, index) => {
            const row = rows[index];
            if (!row) return null;
            const name = rowName(row);
            const categoryError = errors.items?.[index]?.category_id?.message;
            const categoryErrorId = `${id}-${item.id}-category`;
            return (
              <li
                key={item.id}
                className="flex flex-col gap-3 rounded-lg border p-3 md:grid md:grid-cols-[1.5rem_minmax(0,1fr)_9rem_auto] md:items-start md:gap-3 md:rounded-none md:border-0 md:border-b md:p-0 md:pb-3"
              >
                <p className="font-medium md:pt-2 md:text-right md:font-normal md:text-muted-foreground md:tabular-nums">{index + 1}</p>
                <div className="flex min-w-0 flex-col gap-1 md:pt-2">
                  {row.category_name === null ? (
                    <>
                      <span className="flex items-center gap-2 text-muted-foreground">
                        <AlertCircle aria-hidden="true" className="size-4 text-warning" />
                        {COST_ITEMS_TEXTS.removed}
                      </span>
                      <span className="text-sm text-muted-foreground">{COST_ITEMS_TEXTS.removedLine}</span>
                    </>
                  ) : (
                    <span className="font-medium wrap-anywhere">{row.category_name}</span>
                  )}
                  {categoryError ? <FieldErrorMessage id={categoryErrorId} message={categoryError} /> : null}
                </div>
                {row.category_name === null ? (
                  <p className="text-sm tabular-nums md:pt-2">{`${String(row.share ?? "")}%`}</p>
                ) : (
                  <FormField
                    control={form.control}
                    name={`items.${index}.share`}
                    label={`${COST_ITEMS_TEXTS.share} de ${name}`}
                    hideLabel
                    render={({ field, controlProps }) => (
                      <PercentInput
                        {...controlProps}
                        ref={field.ref}
                        name={field.name}
                        value={field.value}
                        onChange={field.onChange}
                        onBlur={field.onBlur}
                        decimals={0}
                        invalidMessage={SHARE_MESSAGE}
                        inputMode="numeric"
                        className="max-md:h-11"
                      />
                    )}
                  />
                )}
                <div className="flex gap-1">
                  <DesktopTip label={`Subir a categoria ${name}`}>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      id={`${id}-${item.id}-up`}
                      aria-label={`Subir a categoria ${name}`}
                      disabled={index === 0}
                      onClick={() => moveRow(index, index - 1, item.id)}
                      className="max-md:size-11"
                    >
                      <ChevronUp aria-hidden="true" />
                    </Button>
                  </DesktopTip>
                  <DesktopTip label={`Descer a categoria ${name}`}>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      id={`${id}-${item.id}-down`}
                      aria-label={`Descer a categoria ${name}`}
                      disabled={index === rows.length - 1}
                      onClick={() => moveRow(index, index + 1, item.id)}
                      className="max-md:size-11"
                    >
                      <ChevronDown aria-hidden="true" />
                    </Button>
                  </DesktopTip>
                  <Controller
                    control={form.control}
                    name={`items.${index}.category_id`}
                    render={({ field }) => (
                      <DesktopTip label={`Remover a categoria ${name}`}>
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon"
                          id={removeId(item.id)}
                          ref={field.ref}
                          aria-label={`Remover a categoria ${name}`}
                          aria-describedby={categoryError ? categoryErrorId : undefined}
                          onClick={() => removeRow(index)}
                          className="max-md:size-11"
                        >
                          <Trash2 aria-hidden="true" />
                        </Button>
                      </DesktopTip>
                    )}
                  />
                </div>
              </li>
            );
          })}
        </ol>
      )}
      <div ref={addRef} className="flex flex-col gap-2 md:flex-row md:flex-wrap md:items-center">
        {canReadCategories ? (
          <CategoryPicker rows={rows} disabled={full} onAdd={addCategories} />
        ) : (
          <p className="text-sm text-muted-foreground">{COST_ITEMS_TEXTS.noPermission}</p>
        )}
        {full ? (
          <p id={fullId} className="text-sm text-muted-foreground">
            {COST_ITEMS_TEXTS.max}
          </p>
        ) : null}
      </div>
      <p className="text-sm text-muted-foreground">{COST_ITEMS_TEXTS.hint}</p>
      <p role="status" aria-live="polite" className="sr-only">
        {status}
      </p>
    </fieldset>
  );
}

function apiErrorsFor(rows: readonly CostItemRow[]): ApiErrorOptions<CostItemsInput> {
  const fields: Partial<Record<string, `items.${number}.share` | `items.${number}.category_id`>> = {};
  sentRows(rows).forEach((formIndex, sentIndex) => {
    fields[`items.${sentIndex}.share`] = `items.${formIndex}.share`;
    fields[`items.${sentIndex}.category_id`] = `items.${formIndex}.category_id`;
  });
  return { fields, codes: { not_found: "alert", conflict: "toast" } };
}

function CostItemsEditor({ items, onReload }: { items: CostItem[]; onReload: () => Promise<CostItem[] | undefined> }) {
  const router = useRouter();
  const update = useUpdateCostItems();
  const [confirmingEmpty, setConfirmingEmpty] = useState(false);
  const form = useForm<CostItemsInput, unknown, CostItemsValues>({
    resolver: zodResolver(costItemsSchema),
    mode: "onTouched",
    defaultValues: costItemsInputOf(items),
  });
  const rows = useWatch({ control: form.control, name: "items" });
  const { errors } = useFormState({ control: form.control });
  const missing = errors.root?.api?.type === "not_found";

  const reload = async () => {
    const fresh = await onReload();
    if (fresh) form.reset(costItemsInputOf(fresh));
  };

  const save = async (body: CostItemInput[]) => {
    try {
      await update.mutateAsync(body);
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") void reload();
      throw error;
    }
    notify.success(COST_ITEMS_TEXTS.saved);
    router.push(COST_PATH);
  };

  const askEmpty = (event: FormEvent<HTMLFormElement>) => {
    if (sentRows(form.getValues("items")).length > 0) return;
    event.preventDefault();
    event.stopPropagation();
    setConfirmingEmpty(true);
  };

  return (
    <>
      <Form form={form} onSubmit={(values) => save(costItemsBodyOf(values))} apiErrors={apiErrorsFor(rows)} onSubmitCapture={askEmpty} className="gap-6">
        {missing ? (
          <Button type="button" variant="outline" className="self-start" onClick={() => void reload()}>
            <RefreshCw aria-hidden="true" data-icon="inline-start" />
            {COST_ITEMS_TEXTS.refreshCategories}
          </Button>
        ) : null}
        <CostItemsField form={form} />
        <FormActions submitLabel={COST_ITEMS_TEXTS.save} pendingLabel={COST_ITEMS_TEXTS.saving} onCancel={() => router.push(COST_PATH)} />
      </Form>
      <ConfirmDialog
        open={confirmingEmpty}
        onOpenChange={setConfirmingEmpty}
        variant="default"
        title={COST_ITEMS_TEXTS.emptyTitle}
        description={COST_ITEMS_TEXTS.emptyText}
        cancelLabel={COST_ITEMS_TEXTS.back}
        confirmLabel={COST_ITEMS_TEXTS.emptyConfirm}
        pendingLabel={COST_ITEMS_TEXTS.saving}
        onConfirm={() => save([])}
      />
    </>
  );
}

function ReadOnlyItems({ items }: { items: CostItem[] }) {
  return (
    <div className="flex flex-col gap-6">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      {items.length === 0 ? (
        <p className="text-sm text-muted-foreground">{COST_ITEMS_TEXTS.empty}</p>
      ) : (
        <LabeledValueList>
          {items.map((item) => (
            <LabeledValue key={item.category_id} label={item.category_name ?? COST_ITEMS_TEXTS.removed} value={`${item.share}%`} />
          ))}
        </LabeledValueList>
      )}
      <Button asChild variant="outline" className="self-start max-md:h-11 max-md:w-full">
        <Link href={COST_PATH}>{COST_ITEMS_TEXTS.back}</Link>
      </Button>
    </div>
  );
}

function CostItemsView() {
  const canUpdate = useCan("drying_cost:update");
  const items = useCostItems();

  if (isApiError(items.error) && items.error.status === 403) return <ForbiddenState />;

  let body;
  if (!items.data && items.error) {
    body = <ErrorAlert message={errorMessage(items.error)} onRetry={() => void items.refetch()} />;
  } else if (!items.data) {
    body = (
      <div role="status" aria-busy="true" className="flex flex-col gap-3">
        <span className="sr-only">Carregando…</span>
        {Array.from({ length: 3 }, (_, row) => (
          <Skeleton key={row} className="h-10" />
        ))}
      </div>
    );
  } else if (canUpdate) {
    body = <CostItemsEditor items={items.data} onReload={async () => (await items.refetch()).data} />;
  } else {
    body = <ReadOnlyItems items={items.data} />;
  }

  return (
    <div className="flex max-w-2xl flex-col">
      <PageHeader
        title={COST_ITEMS_TEXTS.title}
        description={COST_ITEMS_TEXTS.description}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={COST_ITEMS_TEXTS.crumb} />}
      />
      {body}
    </div>
  );
}

export function CostItemsPage() {
  const canRead = useCan("drying_cost:read");
  return canRead ? <CostItemsView /> : <ForbiddenState />;
}
