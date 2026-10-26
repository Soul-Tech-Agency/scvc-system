"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useMemo, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb, type BreadcrumbStep } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { GRAIN_CATEGORY } from "@/lib/product-categories";

import { qualityStandardKeys } from "../api/keys";
import {
  useQualityStandard,
  useQualityStandards,
  useUpdateQualityStandard,
  type QualityStandard,
} from "../api/quality-standards";
import { REMOVED_PRODUCT_LABEL } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { COMMERCIAL_PATHS, qualityStandardPath } from "../lib/paths";
import {
  qualityItemErrorPath,
  qualityStandardSchema,
  rowsOf,
  type QualityStandardInput,
  type QualityStandardValues,
} from "../schemas/quality-items-schema";
import { BlocksSkeleton, InfoNotice, READ_ONLY_TEXT, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { QualityItemsField } from "./quality-items-field";
import { QualityItemsList } from "./quality-items-list";
import { QUALITY_STANDARDS_TEXTS, RemoveStandardDialog } from "./quality-standards-page";
import { TextLink } from "@/components/shared/text-link";

export const QUALITY_STANDARD_FORM_TEXTS = {
  newTitle: "Novo padrão",
  product: "Produto",
  productFixed: "O produto não muda.",
  items: "Itens do padrão",
  empty: "Adicione os itens do laudo que os contratos de venda exigem.",
  notice: "Mudar o padrão vale para os contratos de venda novos. Os contratos que já existem mantêm os itens deles.",
  open: "Abrir o padrão",
  submit: "Salvar padrão",
  pending: "Salvando…",
  saved: "Padrão salvo.",
  back: "Voltar",
};

export function standardTitle(product: string): string {
  return `Padrão de classificação de ${product}`;
}

const TRAIL: [BreadcrumbStep] = [{ label: QUALITY_STANDARDS_TEXTS.title, href: COMMERCIAL_PATHS.qualityStandards }];

const API_ERRORS: ApiErrorOptions<QualityStandardInput> = {
  codes: { product_not_grain: "product", conflict: "none", not_found: "alert" },
  fields: { items: "items", product_id: "product" },
};

function withItemPath(error: unknown): unknown {
  if (!isApiError(error)) return error;
  const path = qualityItemErrorPath(error.field, "items", "items");
  if (!path) return error;
  return new ApiError({ status: error.status, code: error.code, message: error.message, field: path });
}

function StandardForm({
  standard,
  takenProducts,
}: {
  standard: QualityStandard | null;
  takenProducts: readonly string[];
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const canReadProducts = useCan("product:read");
  const update = useUpdateQualityStandard();
  const [conflict, setConflict] = useState<string | null>(null);
  const schema = useMemo(() => qualityStandardSchema({ takenProducts }), [takenProducts]);
  const form = useForm<QualityStandardInput, unknown, QualityStandardValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: {
      product: standard?.product_id ?? null,
      items: standard ? rowsOf(standard.items) : [],
    },
  });
  const product = useWatch({ control: form.control, name: "product" });
  const blockers = !standard && !canReadProducts ? [PRODUCTS_NO_PERMISSION] : [];

  useEffect(() => {
    if (!standard) form.setFocus("product");
  }, [standard, form]);

  const onSubmit = async (values: QualityStandardValues) => {
    setConflict(null);
    try {
      await update.mutateAsync({ productId: values.product_id, items: values.items });
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setConflict(error.message);
      throw withItemPath(error);
    }
    notify.success(QUALITY_STANDARD_FORM_TEXTS.saved);
    router.push(COMMERCIAL_PATHS.qualityStandards);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-6">
      {conflict ? (
        <RefreshAlert
          message={conflict}
          onRefresh={() => {
            setConflict(null);
            void queryClient.invalidateQueries({ queryKey: qualityStandardKeys.all });
          }}
        />
      ) : null}
      <InfoNotice messages={blockers} />
      {standard ? (
        <>
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription>{QUALITY_STANDARD_FORM_TEXTS.notice}</AlertDescription>
          </Alert>
          <div className="flex flex-col gap-1">
            <LabeledValueList>
              <LabeledValue
                label={QUALITY_STANDARD_FORM_TEXTS.product}
                value={standard.product_name ?? REMOVED_PRODUCT_LABEL}
              />
            </LabeledValueList>
            <p className="text-sm text-muted-foreground">{QUALITY_STANDARD_FORM_TEXTS.productFixed}</p>
          </div>
        </>
      ) : (
        <FormField
          control={form.control}
          name="product"
          label={QUALITY_STANDARD_FORM_TEXTS.product}
          errorHint={() =>
            product && takenProducts.includes(product) ? (
              <TextLink href={qualityStandardPath(product)}>{QUALITY_STANDARD_FORM_TEXTS.open}</TextLink>
            ) : null
          }
          render={({ field, controlProps }) => (
            <ProductCombobox
              {...controlProps}
              ref={field.ref}
              category={GRAIN_CATEGORY}
              value={field.value}
              onChange={(next) => field.onChange(next)}
              onBlur={field.onBlur}
            />
          )}
        />
      )}
      <QualityItemsField
        form={form}
        name="items"
        legend={QUALITY_STANDARD_FORM_TEXTS.items}
        emptyText={QUALITY_STANDARD_FORM_TEXTS.empty}
      />
      <FormActions
        submitLabel={QUALITY_STANDARD_FORM_TEXTS.submit}
        pendingLabel={QUALITY_STANDARD_FORM_TEXTS.pending}
        onCancel={() => router.push(COMMERCIAL_PATHS.qualityStandards)}
        submitDisabled={blockers.length > 0}
      />
    </Form>
  );
}

function NewStandard() {
  const standards = useQualityStandards();
  const taken = useMemo(
    () => (standards.data?.data ?? []).map((standard) => standard.product_id),
    [standards.data],
  );
  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader
        title={QUALITY_STANDARD_FORM_TEXTS.newTitle}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={QUALITY_STANDARD_FORM_TEXTS.newTitle} />}
      />
      {standards.isPending ? <BlocksSkeleton blocks={3} /> : <StandardForm standard={null} takenProducts={taken} />}
    </div>
  );
}

function StandardReadOnly({ standard }: { standard: QualityStandard }) {
  const router = useRouter();
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label={QUALITY_STANDARD_FORM_TEXTS.product} value={standard.product_name ?? REMOVED_PRODUCT_LABEL} />
        <LabeledValue
          label={QUALITY_STANDARD_FORM_TEXTS.items}
          value={<QualityItemsList items={standard.items} emptyText={QUALITY_STANDARD_FORM_TEXTS.empty} />}
        />
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:h-11 max-md:w-full"
          onClick={() => router.push(COMMERCIAL_PATHS.qualityStandards)}
        >
          {QUALITY_STANDARD_FORM_TEXTS.back}
        </Button>
      </div>
    </div>
  );
}

function EditStandard({ productId }: { productId: string }) {
  const router = useRouter();
  const canUpdate = useCan("quality_standard:update");
  const standard = useQualityStandard(productId);
  const [removing, setRemoving] = useState(false);

  if (standard.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current={QUALITY_STANDARDS_TEXTS.title} />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton blocks={4} />
      </div>
    );
  }
  if (isForbidden(standard.error)) return <ForbiddenState />;
  if (isNotFound(standard.error)) {
    return <NotFoundState listName="padrões" listHref={COMMERCIAL_PATHS.qualityStandards} />;
  }
  if (!standard.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader
          title={QUALITY_STANDARDS_TEXTS.title}
          breadcrumb={<PageBreadcrumb trail={TRAIL} current={QUALITY_STANDARDS_TEXTS.title} />}
        />
        <ErrorAlert message={errorMessage(standard.error)} onRetry={() => void standard.refetch()} />
      </div>
    );
  }
  const data = standard.data;
  const product = data.product_name ?? REMOVED_PRODUCT_LABEL;
  const title = standardTitle(product);
  return (
    <div className="mx-auto w-full max-w-3xl">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={product} />}
        actions={
          canUpdate ? (
            <Button
              type="button"
              variant="outline"
              className="text-destructive max-sm:h-11"
              onClick={() => setRemoving(true)}
            >
              {QUALITY_STANDARDS_TEXTS.remove}
            </Button>
          ) : undefined
        }
      />
      {canUpdate ? <StandardForm key={data.product_id} standard={data} takenProducts={[]} /> : <StandardReadOnly standard={data} />}
      <RemoveStandardDialog
        standard={data}
        open={removing}
        onOpenChange={setRemoving}
        onRemoved={() => router.push(COMMERCIAL_PATHS.qualityStandards)}
      />
    </div>
  );
}

export function QualityStandardNewPage() {
  const canUpdate = useCan("quality_standard:update");
  return canUpdate ? <NewStandard /> : <ForbiddenState />;
}

export function QualityStandardEditPage({ productId }: { productId: string }) {
  const canRead = useCan("quality_standard:read");
  const canUpdate = useCan("quality_standard:update");
  return canRead || canUpdate ? <EditStandard productId={productId} /> : <ForbiddenState />;
}

