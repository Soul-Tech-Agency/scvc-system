"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState, type MouseEvent } from "react";
import { useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField, type FormFieldRenderProps } from "@/components/shared/form-field";
import { Quantity } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { QuantityInput } from "@/components/shared/quantity-input";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { sayReadError } from "@/lib/api/say-read-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import {
  GRAIN_CATEGORY,
  PRODUCT_CATEGORIES,
  allowedUnits,
  categoryLabel,
  productCategory,
  productSubcategory,
  subcategoryLabel,
} from "@/lib/product-categories";
import { productQueryOptions, type Product } from "@/lib/records/products";
import { isProductUnit, type ProductUnit } from "@/lib/units";

import { useProduct, useRegisterProduct, useUpdateProduct } from "../api/products";
import { optionCountText } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { suggestedName } from "../lib/stock-math";
import {
  hasPackage,
  hasSubcategories,
  productCreateSchema,
  productRenameSchema,
  type ProductCreateInput,
  type ProductCreateValues,
  type ProductRenameInput,
  type ProductRenameValues,
} from "../schemas/product-schema";
import { BlocksSkeleton, ConflictAlert, ReadOnlyNotice, TitleSkeleton } from "./detail-parts";
import { RadioField } from "@/components/shared/radio-field";
import { RemoveProductDialog } from "./remove-dialogs";

const LIST_PATH = "/estoque/produtos";
const TRAIL = [{ label: "Produtos", href: LIST_PATH }] as const;
const NAME_HELP = "Como o produto aparece nas listas e nos movimentos.";
const PACKAGE_LABEL = "Quilos por embalagem (saco ou big bag)";
const PACKAGE_HELP = "Por enquanto só fica guardado: a compra e o estoque continuam em quilos.";
const PACKAGE_EDIT_HELP = `${PACKAGE_HELP} Mudar este peso não altera saldos, compras nem recebimentos já salvos.`;

export const UNIT_LABELS: Readonly<Record<ProductUnit, string>> = {
  kilogram: "Quilograma (kg)",
  liter: "Litro (L)",
  unit: "Unidade (un)",
};

const CATEGORY_OPTIONS = PRODUCT_CATEGORIES.map(({ value, label }) => ({ value, label }));

const TYPE_TEXTS = {
  Tipo: {
    placeholder: "Escolha o tipo",
    searchLabel: "Buscar tipo",
    emptyText: "Nenhum tipo encontrado.",
    countText: optionCountText("tipo", "tipos"),
  },
  Cultura: {
    placeholder: "Escolha a cultura",
    searchLabel: "Buscar cultura",
    emptyText: "Nenhuma cultura encontrada.",
    countText: optionCountText("cultura", "culturas"),
  },
  Combustível: {
    placeholder: "Escolha o combustível",
    searchLabel: "Buscar combustível",
    emptyText: "Nenhum combustível encontrado.",
    countText: optionCountText("combustível", "combustíveis"),
  },
} as const;

const CREATE_ERRORS: ApiErrorOptions<ProductCreateInput> = {
  codes: { product_name_in_use: "name", conflict: "alert", network: "toast" },
};

const RENAME_ERRORS: ApiErrorOptions<ProductRenameInput> = {
  codes: { product_name_in_use: "name", conflict: "none" },
};

function packageInput({
  field,
  controlProps,
}:
  | FormFieldRenderProps<ProductCreateInput, "package_grams">
  | FormFieldRenderProps<ProductRenameInput, "package_grams">) {
  return (
    <QuantityInput
      {...controlProps}
      ref={field.ref}
      name={field.name}
      value={field.value}
      onChange={field.onChange}
      onBlur={field.onBlur}
      unit="kg"
    />
  );
}

function unitText(unit: string): string {
  return isProductUnit(unit) ? UNIT_LABELS[unit] : unit;
}

function fixedUnitText(category: string, unit: ProductUnit): string {
  if (category === GRAIN_CATEGORY) return `${UNIT_LABELS[unit]}. Grãos são sempre em quilos.`;
  if (category === "fuel") return `${UNIT_LABELS[unit]}. O combustível define a unidade.`;
  return `${UNIT_LABELS[unit]}.`;
}

function typeLabelOf(category: string | null): string {
  return (category && productCategory(category)?.typeLabel) || "Tipo";
}

function unitsFor(category: string | null, subcategory: string | null): readonly ProductUnit[] {
  if (!category) return [];
  return allowedUnits(category, hasSubcategories(category) ? subcategory : null);
}

function nameFor(category: string | null, subcategory: string | null): string {
  if (!category || !subcategory || !hasSubcategories(category)) return "";
  const option = productSubcategory(category, subcategory);
  return option ? suggestedName(option.label) : "";
}

function UnitField({
  form,
  onChosen,
}: {
  form: UseFormReturn<ProductCreateInput, unknown, ProductCreateValues>;
  onChosen: () => void;
}) {
  const category = useWatch({ control: form.control, name: "category" });
  const subcategory = useWatch({ control: form.control, name: "subcategory" });
  const needsType = hasSubcategories(category);
  const units = unitsFor(category, subcategory);
  const fixed = units.length === 1 ? units[0] : null;
  const grainNote =
    category === GRAIN_CATEGORY ? "O estoque de grãos também aparece em sacas (sc) de 60 kg." : null;
  if (!category || (needsType && !subcategory && fixed === null)) return null;
  if (fixed) {
    return (
      <FieldSet className="gap-0">
        <FieldLegend variant="label">Unidade</FieldLegend>
        <p className="text-sm">{fixedUnitText(category, fixed)}</p>
        {grainNote ? <FieldDescription className="mt-2">{grainNote}</FieldDescription> : null}
      </FieldSet>
    );
  }
  return (
    <RadioField
      control={form.control}
      name="unit"
      legend="Unidade"
      options={units.map((unit) => ({ value: unit, label: UNIT_LABELS[unit] }))}
      note={grainNote}
      onValueChange={onChosen}
    />
  );
}

function ProductCreateForm() {
  const router = useRouter();
  const formId = useId();
  const register = useRegisterProduct();
  const another = useRef(false);
  const nameTyped = useRef(false);
  const unitChosen = useRef(false);
  const focusAfterSave = useRef(false);
  const [status, setStatus] = useState("");
  const form = useForm<ProductCreateInput, unknown, ProductCreateValues>({
    resolver: zodResolver(productCreateSchema),
    mode: "onTouched",
    defaultValues: { category: null, subcategory: null, unit: null, package_grams: null, name: "" },
  });
  const category = useWatch({ control: form.control, name: "category" });
  const unit = useWatch({ control: form.control, name: "unit" });
  const packaged = hasPackage(category, unit);
  const { isSubmitting } = useFormState({ control: form.control });
  const typeLabel = typeLabelOf(category);

  useEffect(() => {
    form.setFocus("category");
  }, [form]);

  useEffect(() => {
    if (isSubmitting || !focusAfterSave.current) return;
    focusAfterSave.current = false;
    form.setFocus(hasSubcategories(form.getValues("category")) ? "subcategory" : "name");
  }, [isSubmitting, form]);

  const fitUnit = (nextCategory: string | null, nextSubcategory: string | null) => {
    const units = unitsFor(nextCategory, nextSubcategory);
    const current = form.getValues("unit");
    if (units.length === 1) {
      unitChosen.current = false;
      form.setValue("unit", units[0], { shouldDirty: true });
    } else if (current !== null && (!unitChosen.current || !units.some((unit) => unit === current))) {
      unitChosen.current = false;
      form.setValue("unit", null, { shouldDirty: true });
    }
  };

  const suggestName = (nextCategory: string | null, nextSubcategory: string | null) => {
    if (nameTyped.current) return;
    form.setValue("name", nameFor(nextCategory, nextSubcategory), { shouldDirty: true });
  };

  const announcePackage = () => {
    const next = hasPackage(form.getValues("category"), form.getValues("unit"));
    if (next !== packaged) setStatus(next ? "Campos da embalagem mostrados" : "Campos da embalagem ocultos");
  };

  const chooseCategory = (next: string | null) => {
    form.setValue("subcategory", null, { shouldDirty: true });
    fitUnit(next, null);
    suggestName(next, null);
    announcePackage();
  };

  const chooseUnit = () => {
    unitChosen.current = true;
    announcePackage();
  };

  const chooseSubcategory = (next: string | null) => {
    const current = form.getValues("category");
    fitUnit(current, next);
    suggestName(current, next);
  };

  const onSubmit = async (values: ProductCreateValues) => {
    await register.mutateAsync({
      name: values.name,
      category: values.category,
      unit: values.unit,
      ...(values.subcategory ? { subcategory: values.subcategory } : {}),
      ...(values.package_grams === null ? {} : { package_grams: values.package_grams }),
    });
    notify.success("Produto cadastrado.");
    if (!another.current) {
      router.push(LIST_PATH);
      return;
    }
    another.current = false;
    nameTyped.current = false;
    unitChosen.current = false;
    const units = unitsFor(values.category, null);
    form.reset({
      category: values.category,
      subcategory: null,
      unit: units.length === 1 ? units[0] : null,
      package_grams: null,
      name: "",
    });
    focusAfterSave.current = true;
    setStatus("Produto cadastrado. Formulário limpo, categoria mantida.");
  };

  const submitAnother = () => {
    another.current = true;
    setStatus("");
    const element = document.getElementById(formId);
    if (element instanceof HTMLFormElement) element.requestSubmit();
  };

  const resetIntent = (event: MouseEvent<HTMLDivElement>) => {
    if (event.target instanceof Element && event.target.closest('button[type="submit"]')) {
      another.current = false;
    }
  };

  const subcategoryOptions = category
    ? (productCategory(category)?.subcategories ?? []).map(({ value, label }) => ({ value, label }))
    : [];

  return (
    <div className="mx-auto w-full max-w-2xl" onClickCapture={resetIntent}>
      <PageHeader
        title="Novo produto"
        breadcrumb={<PageBreadcrumb trail={TRAIL} current="Novo produto" />}
        actions={
          <Button
            type="button"
            variant="outline"
            className="w-full md:hidden"
            onClick={submitAnother}
          >
            Salvar e cadastrar outro
          </Button>
        }
      />
      <p role="status" className="sr-only">
        {status}
      </p>
      <Form id={formId} form={form} onSubmit={onSubmit} apiErrors={CREATE_ERRORS} className="gap-4">
        <FormField
          control={form.control}
          name="category"
          label="Categoria"
          render={({ field, controlProps }) => (
            <OptionCombobox
              {...controlProps}
              ref={field.ref}
              value={field.value}
              onChange={(next) => {
                field.onChange(next);
                chooseCategory(next);
              }}
              onBlur={field.onBlur}
              options={CATEGORY_OPTIONS}
              placeholder="Escolha a categoria"
              searchLabel="Buscar categoria"
              emptyText="Nenhuma categoria encontrada."
              countText={optionCountText("categoria", "categorias")}
            />
          )}
        />
        {hasSubcategories(category) || category === null ? (
          <FormField
            control={form.control}
            name="subcategory"
            label={typeLabel}
            description={category === null ? "Escolha a categoria primeiro." : undefined}
            render={({ field, controlProps }) => (
              <OptionCombobox
                {...controlProps}
                ref={field.ref}
                value={field.value}
                onChange={(next) => {
                  field.onChange(next);
                  chooseSubcategory(next);
                }}
                onBlur={field.onBlur}
                disabled={category === null}
                options={subcategoryOptions}
                {...TYPE_TEXTS[typeLabel === "Cultura" || typeLabel === "Combustível" ? typeLabel : "Tipo"]}
              />
            )}
          />
        ) : null}
        <UnitField form={form} onChosen={chooseUnit} />
        {packaged ? (
          <FormField
            control={form.control}
            name="package_grams"
            label={PACKAGE_LABEL}
            optional
            description={PACKAGE_HELP}
            render={packageInput}
          />
        ) : null}
        <FormField
          control={form.control}
          name="name"
          label="Nome"
          description={NAME_HELP}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              autoComplete="off"
              onChange={(event) => {
                nameTyped.current = true;
                field.onChange(event);
              }}
            />
          )}
        />
        <p className="text-sm text-muted-foreground">
          Categoria, tipo e unidade não poderão ser alterados depois.
        </p>
        <FormActions
          submitLabel="Cadastrar produto"
          pendingLabel="Cadastrando…"
          onCancel={() => router.push(LIST_PATH)}
          secondaryAction={
            <Button type="button" variant="secondary" onClick={submitAnother}>
              Salvar e cadastrar outro
            </Button>
          }
        />
      </Form>
    </div>
  );
}

function ProductValues({ product }: { product: Product }) {
  return (
    <LabeledValueList>
      <LabeledValue label="Categoria" value={categoryLabel(product.category)} />
      {product.subcategory ? (
        <LabeledValue
          label={typeLabelOf(product.category)}
          value={subcategoryLabel(product.category, product.subcategory)}
        />
      ) : null}
      <LabeledValue label="Unidade" value={unitText(product.unit)} />
    </LabeledValueList>
  );
}

function ProductRenameForm({ product }: { product: Product }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const update = useUpdateProduct(product.id);
  const [conflict, setConflict] = useState<string | null>(null);
  const form = useForm<ProductRenameInput, unknown, ProductRenameValues>({
    resolver: zodResolver(productRenameSchema),
    mode: "onTouched",
    defaultValues: { name: product.name, package_grams: product.package_grams ?? null },
  });
  const { dirtyFields } = useFormState({ control: form.control });

  const onSubmit = async (values: ProductRenameValues) => {
    setConflict(null);
    try {
      await update.mutateAsync({
        ...(dirtyFields.name ? { name: values.name } : {}),
        ...(dirtyFields.package_grams ? { package_grams: values.package_grams } : {}),
      });
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setConflict(error.message);
      throw error;
    }
    notify.success("Alterações salvas.");
    router.push(LIST_PATH);
  };

  const refresh = async () => {
    const fresh = await queryClient.fetchQuery({ ...productQueryOptions(product.id), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    form.reset({ name: fresh.name, package_grams: fresh.package_grams ?? null });
    setConflict(null);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={RENAME_ERRORS} className="gap-4">
      {conflict ? <ConflictAlert message={conflict} onRefresh={() => void refresh()} /> : null}
      <ProductValues product={product} />
      <p className="text-sm text-muted-foreground">
        Categoria, tipo e unidade não podem ser alterados.
      </p>
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        description={NAME_HELP}
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" />
        )}
      />
      {hasPackage(product.category, product.unit) ? (
        <FormField
          control={form.control}
          name="package_grams"
          label={PACKAGE_LABEL}
          optional
          description={PACKAGE_EDIT_HELP}
          render={packageInput}
        />
      ) : null}
      <FormActions
        submitLabel="Salvar"
        pendingLabel="Salvando…"
        onCancel={() => router.push(LIST_PATH)}
      />
    </Form>
  );
}

function ProductReadOnly({ product }: { product: Product }) {
  const router = useRouter();
  return (
    <div className="flex flex-col gap-4">
      <ReadOnlyNotice />
      <LabeledValueList>
        <LabeledValue label="Nome" value={product.name} />
        {hasPackage(product.category, product.unit) ? (
          <LabeledValue
            label="Quilos por embalagem"
            value={<Quantity value={product.package_grams} unit="kg" />}
          />
        ) : null}
      </LabeledValueList>
      <ProductValues product={product} />
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:w-full"
          onClick={() => router.push(LIST_PATH)}
        >
          Voltar
        </Button>
      </div>
    </div>
  );
}

function ProductEdit({ id }: { id: string }) {
  const router = useRouter();
  const product = useProduct(id);
  const canUpdate = useCan("product:update");
  const canDelete = useCan("product:delete");
  const [confirming, setConfirming] = useState(false);

  if (product.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current="Produto" />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton />
      </div>
    );
  }
  if (product.isLoadingError && isForbidden(product.error)) return <ForbiddenState />;
  if (product.isLoadingError && isNotFound(product.error)) return <NotFoundState listName="produtos" listHref={LIST_PATH} />;
  if (!product.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title="Produto" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Produto" />} />
        <ErrorAlert message={errorMessage(product.error)} onRetry={() => void product.refetch()} />
      </div>
    );
  }

  const data = product.data;
  const leave = () => router.push(LIST_PATH);
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={data.name} />
      <PageHeader
        title={data.name}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={data.name} />}
        actions={
          canDelete ? (
            <Button
              type="button"
              variant="outline"
              className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
              onClick={() => setConfirming(true)}
            >
              Remover produto
            </Button>
          ) : null
        }
      />
      {canUpdate ? <ProductRenameForm product={data} /> : <ProductReadOnly product={data} />}
      <RemoveProductDialog
        target={data}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={leave}
        onGone={leave}
      />
    </div>
  );
}

export function ProductCreatePage() {
  const canCreate = useCan("product:create");
  return canCreate ? <ProductCreateForm /> : <ForbiddenState />;
}

export function ProductEditPage({ id }: { id: string }) {
  const canRead = useCan("product:read");
  return canRead ? <ProductEdit id={id} /> : <ForbiddenState />;
}
