"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Info, Percent } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import { Controller, useForm, useWatch, type Control } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { formatPercent } from "@/lib/percent";
import { partnerKeys, partnerQueryOptions } from "@/lib/records/partners";

import { producerWithholdingKeys } from "../api/keys";
import {
  useProducerWithholdings,
  useUpdateProducerWithholdings,
  useWithholdingTaxes,
  type ProducerWithholdingTax,
} from "../api/withholdings";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { WITHHOLDING_PATHS, partnerPath } from "../lib/paths";
import { WITHHOLDING_REASON_TEXTS } from "../lib/withholdings";
import {
  changedSettings,
  leavesWithoutTax,
  producerWithholdingDefaults,
  producerWithholdingSchema,
  type ProducerWithholdingFormInput,
} from "../schemas/producer-withholding-schema";
import { READ_ONLY_TEXT, RefreshAlert } from "./detail-parts";
import { TaxActiveBadge } from "./finance-badges";
import { ChoiceOption } from "@/components/shared/radio-field";
import { WithholdingReasonField } from "./withholding-reason-field";

const PARTNERS_PATH = "/parceiros";
const TRAIL = [{ label: "Parceiros", href: PARTNERS_PATH }] as const;

export const PRODUCER_WITHHOLDINGS_TEXTS = {
  title: (name: string) => `Impostos retidos de ${name}`,
  intro: "Vale para as compras novas deste parceiro. Em cada compra você ainda pode mudar.",
  followDefault: (withheld: boolean) => `Seguir o padrão do imposto: ${withheld ? "retido na nota" : "na folha"}`,
  withheld: "Retido na nota",
  withheldHelp: "A companhia retém e paga ao governo.",
  payroll: "Na folha",
  payrollHelp: "O produtor paga. A companhia não retém.",
  inactive: "Este imposto está inativo e não é retido nas compras novas.",
  emptyTitle: "Nenhum imposto cadastrado",
  emptyText: "Cadastre os impostos que a companhia retém para definir como cada produtor é tratado.",
  emptyAction: "Cadastrar imposto",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Alterações salvas.",
  back: "Voltar",
};

const API_ERRORS: ApiErrorOptions<ProducerWithholdingFormInput> = {
  codes: { not_found: "alert", conflict: "none" },
  fields: { withholding_reason: "reason" },
};

function orderedTaxes(taxes: readonly ProducerWithholdingTax[]): ProducerWithholdingTax[] {
  return [...taxes.filter((tax) => tax.active), ...taxes.filter((tax) => !tax.active)];
}

export function taxLegend(tax: ProducerWithholdingTax, payee: string | null): string {
  const base = `${tax.name} · ${formatPercent(tax.rate)}`;
  return payee ? `${base} · pago a ${payee}` : base;
}

export function readOnlySetting(tax: ProducerWithholdingTax): string {
  if (tax.setting === null) {
    return `${tax.withheld_by_default ? "retido na nota" : "na folha"}, pelo padrão do imposto`;
  }
  return `${tax.setting ? "retido na nota" : "na folha"}, definido para este parceiro`;
}

function TaxSetting({
  control,
  index,
  tax,
  payee,
}: {
  control: Control<ProducerWithholdingFormInput>;
  index: number;
  tax: ProducerWithholdingTax;
  payee: string | null;
}) {
  const lineId = useId();
  const texts = PRODUCER_WITHHOLDINGS_TEXTS;
  const options = [
    { value: "default", label: texts.followDefault(tax.withheld_by_default), disabled: !tax.active },
    { value: "withheld", label: texts.withheld, description: texts.withheldHelp, disabled: !tax.active },
    { value: "payroll", label: texts.payroll, description: texts.payrollHelp, disabled: !tax.active },
  ];
  return (
    <Controller
      control={control}
      name={`taxes.${index}.choice`}
      render={({ field }) => (
        <FieldSet className="min-w-0 gap-0">
          <FieldLegend variant="label" className="flex flex-wrap items-center gap-2 wrap-anywhere">
            <span>{taxLegend(tax, payee)}</span>
            {tax.active ? null : <TaxActiveBadge active={false} />}
          </FieldLegend>
          {tax.active ? null : (
            <p id={lineId} className="mb-2 text-sm text-muted-foreground">
              {texts.inactive}
            </p>
          )}
          <RadioGroup
            ref={field.ref}
            name={field.name}
            value={field.value}
            disabled={!tax.active}
            onValueChange={(value) => {
              field.onChange(value);
              field.onBlur();
            }}
            className="gap-2"
          >
            {options.map((option) => (
              <ChoiceOption key={option.value} option={option} describedBy={tax.active ? undefined : lineId} />
            ))}
          </RadioGroup>
        </FieldSet>
      )}
    />
  );
}

function ProducerWithholdingsForm({
  partnerId,
  taxes,
  payees,
  onRefresh,
}: {
  partnerId: string;
  taxes: readonly ProducerWithholdingTax[];
  payees: ReadonlyMap<string, string | null>;
  onRefresh: () => Promise<void>;
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const update = useUpdateProducerWithholdings(partnerId);
  const alertRef = useRef<HTMLDivElement>(null);
  const [conflict, setConflict] = useState<string | null>(null);
  const [status, setStatus] = useState("");
  const schema = useMemo(() => producerWithholdingSchema(taxes), [taxes]);
  const form = useForm<ProducerWithholdingFormInput>({
    resolver: zodResolver(schema),
    defaultValues: producerWithholdingDefaults(taxes),
  });
  const texts = PRODUCER_WITHHOLDINGS_TEXTS;
  const asksReason = leavesWithoutTax(taxes, useWatch({ control: form.control, name: "taxes" }));

  useEffect(() => {
    if (conflict) alertRef.current?.focus();
  }, [conflict]);

  const onSubmit = async (values: ProducerWithholdingFormInput) => {
    setConflict(null);
    setStatus("");
    const body = changedSettings(taxes, values);
    let saved = taxes;
    if (body.taxes.length > 0) {
      try {
        saved = orderedTaxes((await update.mutateAsync(body)).taxes);
      } catch (error) {
        if (isApiError(error) && error.code === "conflict") setConflict(error.message);
        if (isNotFound(error)) {
          void queryClient.invalidateQueries({ queryKey: producerWithholdingKeys.detail(partnerId) });
          void queryClient.invalidateQueries({ queryKey: partnerKeys.all });
        }
        throw error;
      }
    }
    form.reset(producerWithholdingDefaults(saved));
    notify.success(texts.saved);
    setStatus(texts.saved);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-6">
      {conflict ? <RefreshAlert alertRef={alertRef} message={conflict} onRefresh={() => void onRefresh()} /> : null}
      <p role="status" className="sr-only">
        {status}
      </p>
      {taxes.map((tax, index) => (
        <TaxSetting
          key={tax.tax_id}
          control={form.control}
          index={index}
          tax={tax}
          payee={payees.get(tax.tax_id) ?? null}
        />
      ))}
      {asksReason ? (
        <WithholdingReasonField
          control={form.control}
          name="reason"
          label={WITHHOLDING_REASON_TEXTS.producerStopped}
        />
      ) : null}
      <FormActions submitLabel={texts.save} pendingLabel={texts.saving} onCancel={() => router.push(partnerPath(partnerId))} />
    </Form>
  );
}

function ProducerWithholdingsReadOnly({ partnerId, taxes }: { partnerId: string; taxes: readonly ProducerWithholdingTax[] }) {
  const router = useRouter();
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      <LabeledValueList>
        {taxes.map((tax) => (
          <LabeledValue
            key={tax.tax_id}
            label={tax.name}
            value={
              <span className="flex flex-wrap items-center gap-2">
                {readOnlySetting(tax)}
                {tax.active ? null : <TaxActiveBadge active={false} />}
              </span>
            }
          />
        ))}
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:w-full"
          onClick={() => router.push(partnerPath(partnerId))}
        >
          {PRODUCER_WITHHOLDINGS_TEXTS.back}
        </Button>
      </div>
    </div>
  );
}

function GroupsSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: 2 }, (_, index) => (
        <div key={index} className="flex flex-col gap-2">
          <Skeleton className="h-4 w-56" />
          <Skeleton className="h-11" />
          <Skeleton className="h-11" />
          <Skeleton className="h-11" />
        </div>
      ))}
    </div>
  );
}

function ProducerWithholdingsContent({ partnerId, nav }: { partnerId: string; nav?: ReactNode }) {
  const queryClient = useQueryClient();
  const canUpdate = useCan("withholding_tax:update");
  const canCreate = useCan("withholding_tax:create");
  const [version, setVersion] = useState(0);
  const partner = useQuery(partnerQueryOptions(partnerId));
  const settings = useProducerWithholdings(partnerId);
  const registry = useWithholdingTaxes();
  const texts = PRODUCER_WITHHOLDINGS_TEXTS;
  const taxes = useMemo(() => orderedTaxes(settings.data?.taxes ?? []), [settings.data]);
  const payees = useMemo(
    () => new Map((registry.data?.data ?? []).map((tax) => [tax.id, tax.payee_name])),
    [registry.data],
  );

  if ([partner, settings].some((query) => query.isLoadingError && isForbidden(query.error))) return <ForbiddenState />;
  if ([partner, settings].some((query) => query.isLoadingError && isNotFound(query.error))) {
    return <NotFoundState listName="parceiros" listHref={PARTNERS_PATH} />;
  }

  if (!partner.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <div className="pb-6">
          <Skeleton className="h-8 w-56" />
        </div>
        {nav}
        {partner.isPending ? (
          <GroupsSkeleton />
        ) : (
          <ErrorAlert message={errorMessage(partner.error)} onRetry={() => void partner.refetch()} />
        )}
      </div>
    );
  }

  const name = partner.data.name;
  const title = texts.title(name);

  const refresh = async () => {
    try {
      await queryClient.refetchQueries({ queryKey: producerWithholdingKeys.detail(partnerId) }, { throwOnError: true });
    } catch (error) {
      notify.error(errorMessage(error));
      return;
    }
    setVersion((current) => current + 1);
  };

  let body: ReactNode;
  if (settings.isPending || (registry.isPending && registry.fetchStatus !== "idle")) {
    body = <GroupsSkeleton />;
  } else if (!settings.data) {
    body = <ErrorAlert message={errorMessage(settings.error)} onRetry={() => void settings.refetch()} />;
  } else if (taxes.length === 0) {
    body = (
      <EmptyState
        icon={Percent}
        title={texts.emptyTitle}
        description={texts.emptyText}
        action={
          canCreate ? (
            <Button asChild>
              <Link href={WITHHOLDING_PATHS.newTax}>{texts.emptyAction}</Link>
            </Button>
          ) : undefined
        }
      />
    );
  } else if (!canUpdate) {
    body = <ProducerWithholdingsReadOnly partnerId={partnerId} taxes={taxes} />;
  } else {
    body = (
      <>
        <p className="mb-6 max-w-prose text-sm text-muted-foreground">{texts.intro}</p>
        <ProducerWithholdingsForm
          key={version}
          partnerId={partnerId}
          taxes={taxes}
          payees={payees}
          onRefresh={refresh}
        />
      </>
    );
  }

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title={title} breadcrumb={<PageBreadcrumb trail={TRAIL} current={name} />} />
      <DocumentTitle title={title} />
      {nav}
      {body}
    </div>
  );
}

export function ProducerWithholdingsPage({ partnerId, nav }: { partnerId: string; nav?: ReactNode }) {
  const canReadTaxes = useCan("withholding_tax:read");
  const canReadPartners = useCan("partner:read");
  if (!canReadTaxes || !canReadPartners) return <ForbiddenState />;
  return <ProducerWithholdingsContent partnerId={partnerId} nav={nav} />;
}
