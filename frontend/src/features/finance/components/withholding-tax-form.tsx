"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useId, useMemo, useRef, useState } from "react";
import { Controller, useForm } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { PercentInput } from "@/components/shared/percent-input";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { formatPercent, percentInputText } from "@/lib/percent";

import {
  useRegisterWithholdingTax,
  useUpdateWithholdingTax,
  useWithholdingTax,
  withholdingTaxQueryOptions,
  type UpdateWithholdingTaxBody,
  type WithholdingTax,
} from "../api/withholdings";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { WITHHOLDING_PATHS } from "../lib/paths";
import {
  withholdingTaxFormSchema,
  type WithholdingTaxFormInput,
  type WithholdingTaxFormValues,
} from "../schemas/withholding-tax-schema";
import { BlocksSkeleton, InfoNotice, READ_ONLY_TEXT, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { TaxActiveBadge } from "./finance-badges";
import { RadioField } from "@/components/shared/radio-field";
import { RemoveWithholdingTaxDialog } from "./withholding-tax-dialogs";

const LIST_PATH = WITHHOLDING_PATHS.taxes;
const TRAIL = [{ label: "Impostos cadastrados", href: LIST_PATH }] as const;

export const WITHHOLDING_TAX_FORM_TEXTS = {
  newTitle: "Novo imposto",
  name: "Nome",
  namePlaceholder: "Ex.: Funrural",
  rate: "Percentual",
  withheldByDefault: "Nas compras novas, este imposto começa",
  withheld: "Retido",
  withheldHelp: "A compra já começa com o imposto descontado. Você pode tirá-lo em cada compra e em cada produtor.",
  notWithheld: "Não retido",
  notWithheldHelp: "A compra começa sem o imposto. Você pode incluí-lo em cada compra e em cada produtor.",
  payee: "Pagar a",
  payeeHelp: "Quem recebe o que a companhia retém. Cadastre-o como parceiro se ainda não existir.",
  dueDay: "Dia do vencimento",
  dueDayHelp: "Dia do mês seguinte em que a companhia paga o imposto. Se o mês não tiver esse dia, vence no último.",
  active: "Ativo",
  activeHelp:
    "Desmarque para parar de reter este imposto nas compras novas. As compras que já o retiveram continuam como estão.",
  editNotice:
    "Mudar o percentual, o favorecido ou o dia vale para as compras novas e para os meses que ainda não existem. As compras que já retiveram este imposto guardam o que foi retido.",
  register: "Cadastrar imposto",
  registering: "Cadastrando…",
  save: "Salvar",
  saving: "Salvando…",
  created: "Imposto cadastrado.",
  saved: "Alterações salvas.",
  remove: "Remover imposto",
  back: "Voltar",
  situation: "Situação",
  newPurchases: "Nas compras novas",
  due: "Vencimento",
};

export function dueSentence(day: number): string {
  return `Vence no dia ${day} do mês seguinte`;
}

const API_ERRORS: ApiErrorOptions<WithholdingTaxFormInput> = {
  codes: { withholding_tax_name_in_use: "name", conflict: "none" },
  fields: {
    name: "name",
    rate: "rate",
    due_day: "dueDay",
    payee_id: "payee",
    withheld_by_default: "withheldByDefault",
  },
};

const DEFAULT_OPTIONS = [
  {
    value: "true",
    label: WITHHOLDING_TAX_FORM_TEXTS.withheld,
    description: WITHHOLDING_TAX_FORM_TEXTS.withheldHelp,
  },
  {
    value: "false",
    label: WITHHOLDING_TAX_FORM_TEXTS.notWithheld,
    description: WITHHOLDING_TAX_FORM_TEXTS.notWithheldHelp,
  },
] as const;

function defaultsOf(tax: WithholdingTax | null): WithholdingTaxFormInput {
  if (!tax) {
    return { name: "", rate: null, withheldByDefault: null, payee: null, dueDay: "", active: true };
  }
  return {
    name: tax.name,
    rate: percentInputText(tax.rate) === "" ? null : tax.rate,
    withheldByDefault: tax.withheld_by_default ? "true" : "false",
    payee: tax.payee_id,
    dueDay: String(tax.due_day),
    active: tax.active,
  };
}

function sameRate(a: string, b: string): boolean {
  return percentInputText(a) === percentInputText(b);
}

function changesOf(tax: WithholdingTax, values: WithholdingTaxFormValues): UpdateWithholdingTaxBody {
  const body: UpdateWithholdingTaxBody = {};
  if (values.name !== tax.name) body.name = values.name;
  if (!sameRate(values.rate, tax.rate)) body.rate = values.rate;
  if (values.withheld_by_default !== tax.withheld_by_default) body.withheld_by_default = values.withheld_by_default;
  if (values.payee_id !== null && values.payee_id !== tax.payee_id) body.payee_id = values.payee_id;
  if (values.due_day !== tax.due_day) body.due_day = values.due_day;
  if (values.active !== tax.active) body.active = values.active;
  return body;
}

function WithholdingTaxForm({ tax }: { tax: WithholdingTax | null }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const activeHelpId = useId();
  const canReadPartners = useCan("partner:read");
  const register = useRegisterWithholdingTax();
  const update = useUpdateWithholdingTax();
  const alertRef = useRef<HTMLDivElement>(null);
  const [current, setCurrent] = useState(tax);
  const [conflict, setConflict] = useState<string | null>(null);
  const editing = current !== null;
  const payeeEditable = canReadPartners;
  const schema = useMemo(
    () => withholdingTaxFormSchema({ payeeRequired: payeeEditable }),
    [payeeEditable],
  );
  const form = useForm<WithholdingTaxFormInput, unknown, WithholdingTaxFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(tax),
  });
  const blocked = !editing && !canReadPartners;

  useEffect(() => {
    if (!editing) form.setFocus("name");
  }, [editing, form]);

  useEffect(() => {
    if (conflict) alertRef.current?.focus();
  }, [conflict]);

  const refresh = async () => {
    if (!current) return;
    const fresh = await queryClient.fetchQuery({ ...withholdingTaxQueryOptions(current.id), staleTime: 0 });
    setCurrent(fresh);
    form.reset(defaultsOf(fresh));
    setConflict(null);
  };

  const onSubmit = async (values: WithholdingTaxFormValues) => {
    setConflict(null);
    if (blocked) return;
    try {
      if (!current) {
        await register.mutateAsync({
          name: values.name,
          rate: values.rate,
          withheld_by_default: values.withheld_by_default,
          payee_id: values.payee_id ?? "",
          due_day: values.due_day,
          active: true,
        });
        notify.success(WITHHOLDING_TAX_FORM_TEXTS.created);
        router.push(LIST_PATH);
        return;
      }
      const body = changesOf(current, values);
      if (Object.keys(body).length > 0) await update.mutateAsync({ id: current.id, body });
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setConflict(error.message);
      throw error;
    }
    notify.success(WITHHOLDING_TAX_FORM_TEXTS.saved);
    router.push(LIST_PATH);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
      {editing ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{WITHHOLDING_TAX_FORM_TEXTS.editNotice}</AlertDescription>
        </Alert>
      ) : null}
      {conflict ? <RefreshAlert alertRef={alertRef} message={conflict} onRefresh={() => void refresh()} /> : null}
      <InfoNotice messages={blocked ? [PARTNERS_NO_PERMISSION] : []} />
      <FormField
        control={form.control}
        name="name"
        label={WITHHOLDING_TAX_FORM_TEXTS.name}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            {...field}
            autoComplete="off"
            maxLength={200}
            placeholder={WITHHOLDING_TAX_FORM_TEXTS.namePlaceholder}
          />
        )}
      />
      <FormField
        control={form.control}
        name="rate"
        label={WITHHOLDING_TAX_FORM_TEXTS.rate}
        render={({ field, controlProps }) => (
          <PercentInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            className="max-w-32"
          />
        )}
      />
      <RadioField
        control={form.control}
        name="withheldByDefault"
        legend={WITHHOLDING_TAX_FORM_TEXTS.withheldByDefault}
        options={DEFAULT_OPTIONS}
        className="md:grid-cols-2"
      />
      {payeeEditable ? (
        <FormField
          control={form.control}
          name="payee"
          label={WITHHOLDING_TAX_FORM_TEXTS.payee}
          description={WITHHOLDING_TAX_FORM_TEXTS.payeeHelp}
          render={({ field, controlProps }) => (
            <PartnerCombobox
              {...controlProps}
              ref={field.ref}
              value={field.value}
              onChange={(next) => field.onChange(next)}
              onBlur={field.onBlur}
            />
          )}
        />
      ) : editing ? (
        <LabeledValueList>
          <LabeledValue label={WITHHOLDING_TAX_FORM_TEXTS.payee} value={current.payee_name ?? REMOVED_PARTNER_LABEL} />
        </LabeledValueList>
      ) : (
        <div className="flex flex-col gap-1">
          <p className="text-sm font-medium">{WITHHOLDING_TAX_FORM_TEXTS.payee}</p>
          <p className="text-sm text-muted-foreground">{PARTNERS_NO_PERMISSION}</p>
        </div>
      )}
      <FormField
        control={form.control}
        name="dueDay"
        label={WITHHOLDING_TAX_FORM_TEXTS.dueDay}
        description={WITHHOLDING_TAX_FORM_TEXTS.dueDayHelp}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onBlur={field.onBlur}
            onChange={(event) => field.onChange(event.target.value.replace(/\D/g, "").slice(0, 2))}
            inputMode="numeric"
            autoComplete="off"
            className="max-w-32 tabular-nums max-md:h-11"
          />
        )}
      />
      {editing ? (
        <Controller
          control={form.control}
          name="active"
          render={({ field }) => (
            <div className="flex flex-col gap-1">
              <label className="flex min-h-11 cursor-pointer items-center gap-2 text-sm font-medium md:min-h-9">
                <Checkbox
                  ref={field.ref}
                  checked={field.value}
                  aria-describedby={activeHelpId}
                  onBlur={field.onBlur}
                  onCheckedChange={(checked) => field.onChange(checked === true)}
                />
                {WITHHOLDING_TAX_FORM_TEXTS.active}
              </label>
              <p id={activeHelpId} className="text-sm text-muted-foreground">
                {WITHHOLDING_TAX_FORM_TEXTS.activeHelp}
              </p>
            </div>
          )}
        />
      ) : null}
      <FormActions
        submitLabel={editing ? WITHHOLDING_TAX_FORM_TEXTS.save : WITHHOLDING_TAX_FORM_TEXTS.register}
        pendingLabel={editing ? WITHHOLDING_TAX_FORM_TEXTS.saving : WITHHOLDING_TAX_FORM_TEXTS.registering}
        onCancel={() => router.push(LIST_PATH)}
        submitDisabled={blocked}
      />
    </Form>
  );
}

function WithholdingTaxReadOnly({ tax }: { tax: WithholdingTax }) {
  const router = useRouter();
  const texts = WITHHOLDING_TAX_FORM_TEXTS;
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label={texts.name} value={tax.name} />
        <LabeledValue label={texts.rate} value={formatPercent(tax.rate)} />
        <LabeledValue label={texts.newPurchases} value={tax.withheld_by_default ? texts.withheld : texts.notWithheld} />
        <LabeledValue label={texts.payee} value={tax.payee_name ?? REMOVED_PARTNER_LABEL} />
        <LabeledValue label={texts.due} value={dueSentence(tax.due_day)} />
        <LabeledValue label={texts.situation} value={<TaxActiveBadge active={tax.active} />} />
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:h-11 max-md:w-full"
          onClick={() => router.push(LIST_PATH)}
        >
          {texts.back}
        </Button>
      </div>
    </div>
  );
}

function WithholdingTaxEdit({ id }: { id: string }) {
  const router = useRouter();
  const tax = useWithholdingTax(id);
  const canUpdate = useCan("withholding_tax:update");
  const canDelete = useCan("withholding_tax:delete");
  const [confirming, setConfirming] = useState(false);

  if (tax.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current="Imposto" />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton blocks={5} />
      </div>
    );
  }
  if (isForbidden(tax.error)) return <ForbiddenState />;
  if (isNotFound(tax.error)) return <NotFoundState listName="impostos" listHref={LIST_PATH} />;
  if (!tax.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title="Imposto" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Imposto" />} />
        <ErrorAlert message={errorMessage(tax.error)} onRetry={() => void tax.refetch()} />
      </div>
    );
  }

  const data = tax.data;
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
              className="border-destructive text-destructive hover:text-destructive max-sm:h-11 max-sm:w-full"
              onClick={() => setConfirming(true)}
            >
              {WITHHOLDING_TAX_FORM_TEXTS.remove}
            </Button>
          ) : null
        }
      />
      {canUpdate ? <WithholdingTaxForm tax={data} /> : <WithholdingTaxReadOnly tax={data} />}
      <RemoveWithholdingTaxDialog
        target={{ id: data.id, name: data.name, active: data.active }}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={leave}
        onGone={leave}
      />
    </div>
  );
}

export function WithholdingTaxCreatePage() {
  const canCreate = useCan("withholding_tax:create");
  if (!canCreate) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={WITHHOLDING_TAX_FORM_TEXTS.newTitle}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={WITHHOLDING_TAX_FORM_TEXTS.newTitle} />}
      />
      <WithholdingTaxForm tax={null} />
    </div>
  );
}

export function WithholdingTaxEditPage({ id }: { id: string }) {
  const canRead = useCan("withholding_tax:read");
  return canRead ? <WithholdingTaxEdit id={id} /> : <ForbiddenState />;
}
