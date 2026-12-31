"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Package } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { useForm, useFormState, useWatch } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { DISCARD_CHANGES, FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotAvailableState } from "@/components/shared/not-available-state";
import { PageHeader } from "@/components/shared/page-header";
import { PRODUCT_CREATE_HREF, PRODUCT_CREATE_LABEL, ProductCombobox } from "@/components/shared/product-combobox";
import { Button } from "@/components/ui/button";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import { sayReadError } from "@/lib/api/say-read-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { LEAVE_WHILE_SAVING, useLeaveGuard } from "@/lib/use-leave-guard";

import {
  residueSettingsQueryOptions,
  useResidueSettings,
  useUpdateResidueSettings,
  type ResidueSetting,
} from "../api/residue-settings";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { RESIDUE_POSTING_ACTIVE } from "../lib/residue-posting";
import {
  changedResidueSettings,
  residueSettingsDefaults,
  residueSettingsSchema,
  type ResidueSettingsValues,
} from "../schemas/residue-settings-schema";
import { BlocksSkeleton, ConflictAlert, ReadOnlyNotice } from "./detail-parts";
import { ResidueReport } from "./residue-report";

const LIST_PATH = "/estoque/produtos";

const TEXTS = {
  title: "Resíduo da limpeza",
  description:
    "Escolha o produto que recebe o resíduo da limpeza (quirera) de cada grão. O resíduo é o desconto de impureza inteiro e fica no estoque da companhia, mesmo quando o grão é de um parceiro. Escolha um produto só para o resíduo e não troque no meio da safra. Trocar o produto não move estoque: o saldo antigo continua no produto anterior.",
  notPosted: "O resíduo ainda não entra no estoque. A escolha fica guardada para quando começar.",
  options: "Na lista só aparecem produtos medidos em quilos que não são grão.",
  noProduct: "Sem produto, o resíduo deste grão não é lançado.",
  readOnly: "Você pode ver estes dados, mas não pode alterá-los. Só o dono da companhia pode alterar.",
  readOnlyNoProduct: "Nenhum: o resíduo deste grão não é lançado.",
  saved: "Produto do resíduo salvo.",
  emptyTitle: "Nenhum produto de grão",
  empty: "Cadastre um produto de grão, como Milho ou Soja, para escolher o produto do resíduo dele.",
};

const API_ERRORS: ApiErrorOptions<ResidueSettingsValues> = { codes: { conflict: "none" } };

function fieldLabel(row: ResidueSetting): string {
  return `Produto do resíduo de ${row.grain_product_name}`;
}

function ResidueSettingsForm({
  settings,
  onUnavailable,
}: {
  settings: ResidueSetting[];
  onUnavailable: () => void;
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const update = useUpdateResidueSettings();
  const [loaded, setLoaded] = useState(settings);
  const [problem, setProblem] = useState<string | null>(null);
  const form = useForm<ResidueSettingsValues, unknown, ResidueSettingsValues>({
    resolver: zodResolver(residueSettingsSchema),
    mode: "onTouched",
    defaultValues: residueSettingsDefaults(settings),
  });
  const { isDirty } = useFormState({ control: form.control });
  const guard = useLeaveGuard(isDirty);
  const question = update.isPending ? LEAVE_WHILE_SAVING : DISCARD_CHANGES;
  const products = useWatch({ control: form.control, name: "products" });

  const load = (saved: ResidueSetting[]) => {
    setLoaded(saved);
    form.reset(residueSettingsDefaults(saved));
  };

  const onSubmit = async (values: ResidueSettingsValues) => {
    setProblem(null);
    const sent = changedResidueSettings(loaded, values);
    try {
      load(await update.mutateAsync(sent));
      guard.stay();
      notify.success(TEXTS.saved);
    } catch (error) {
      if (!isApiError(error) || ![404, 409, 422].includes(error.status)) throw error;
      const { index } = error.details;
      const grain = typeof index === "number" ? sent[index]?.grain_product_id : undefined;
      if (error.status === 404 && !grain) return onUnavailable();
      if (grain && (error.code === "product_not_in_kilograms" || error.field === "residue_product_id")) {
        throw new ApiError({ status: 422, code: "invalid", message: error.message, field: `products.${grain}` });
      }
      setProblem(error.message);
      throw new ApiError({ status: 409, code: "conflict", message: error.message });
    }
  };

  const refresh = async () => {
    const fresh = await queryClient.fetchQuery({ ...residueSettingsQueryOptions(), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    load(fresh);
    setProblem(null);
    focusPageHeading();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-6">
      {problem ? <ConflictAlert message={problem} onRefresh={() => void refresh()} /> : null}
      <p className="text-sm text-muted-foreground">{TEXTS.options}</p>
      {loaded.map((row) => (
        <FormField
          key={row.grain_product_id}
          control={form.control}
          name={`products.${row.grain_product_id}`}
          label={fieldLabel(row)}
          optional
          description={products[row.grain_product_id] === null ? TEXTS.noProduct : undefined}
          render={({ field, controlProps }) => (
            <ProductCombobox
              {...controlProps}
              ref={field.ref}
              value={field.value}
              onChange={(next) => field.onChange(next)}
              onBlur={field.onBlur}
              excludeCategories={[GRAIN_CATEGORY]}
              unit="kilogram"
              clearLabel={`Limpar produto do resíduo de ${row.grain_product_name}`}
              createInNewTab
            />
          )}
        />
      ))}
      <FormActions
        submitLabel="Salvar"
        pendingLabel="Salvando…"
        submitDisabled={!isDirty}
        onCancel={() => router.push(LIST_PATH)}
        stickyWhenDirty
      />
      <ConfirmDialog
        open={guard.asking}
        onOpenChange={(open) => {
          if (!open) guard.stay();
        }}
        title={question.title}
        description={question.description}
        confirmLabel={question.confirm}
        cancelLabel={question.cancel}
        onConfirm={guard.leave}
      />
    </Form>
  );
}

function ResidueSettingsReadOnly({ settings }: { settings: ResidueSetting[] }) {
  const router = useRouter();
  return (
    <div className="flex flex-col gap-4">
      <ReadOnlyNotice text={TEXTS.readOnly} />
      <LabeledValueList>
        {settings.map((row) => (
          <LabeledValue
            key={row.grain_product_id}
            label={fieldLabel(row)}
            value={row.residue_product_name ?? TEXTS.readOnlyNoProduct}
          />
        ))}
      </LabeledValueList>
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

function NoGrainProduct() {
  const canCreate = useCan("product:create");
  return (
    <EmptyState
      icon={Package}
      title={TEXTS.emptyTitle}
      description={TEXTS.empty}
      action={
        canCreate ? (
          <Button asChild>
            <Link href={PRODUCT_CREATE_HREF}>{PRODUCT_CREATE_LABEL}</Link>
          </Button>
        ) : null
      }
    />
  );
}

function ResidueSettings() {
  const settings = useResidueSettings();
  const isOwner = useIsOwner();
  const [unavailable, setUnavailable] = useState(false);

  if (settings.isLoadingError && isForbidden(settings.error)) return <ForbiddenState />;
  if (unavailable || (settings.isLoadingError && isNotFound(settings.error))) return <NotAvailableState />;

  const content = () => {
    if (settings.isPending) return <BlocksSkeleton blocks={2} />;
    if (!settings.data) {
      return <ErrorAlert message={errorMessage(settings.error)} onRetry={() => void settings.refetch()} />;
    }
    if (settings.data.length === 0) return <NoGrainProduct />;
    if (!isOwner) return <ResidueSettingsReadOnly settings={settings.data} />;
    return <ResidueSettingsForm settings={settings.data} onUnavailable={() => setUnavailable(true)} />;
  };

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title={TEXTS.title} description={TEXTS.description} />
      {RESIDUE_POSTING_ACTIVE ? null : (
        <div className="mb-6">
          <ReadOnlyNotice text={TEXTS.notPosted} />
        </div>
      )}
      {content()}
      {settings.data?.length === 0 ? null : <ResidueReport settings={settings.data} />}
    </div>
  );
}

export function ResidueSettingsPage() {
  const canRead = useCan("product:read");
  return canRead ? <ResidueSettings /> : <ForbiddenState />;
}
