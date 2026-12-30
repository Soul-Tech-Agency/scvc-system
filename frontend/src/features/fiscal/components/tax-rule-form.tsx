"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { useForm, useWatch, type Control, type UseFormReturn } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { NcmInput } from "@/components/shared/fiscal-inputs";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { Ncm } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StepForm, type StepDefinition } from "@/components/shared/step-form";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Separator } from "@/components/ui/separator";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { sayReadError } from "@/lib/api/say-read-error";
import { maskNcm } from "@/lib/fiscal-formats";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { onlyDigits } from "@/lib/masks";
import { notify } from "@/lib/notify";
import { useFormRouter } from "@/lib/use-form-router";

import {
  taxRuleKeys,
  taxRuleQueryOptions,
  useRegisterTaxRule,
  useRemoveTaxRule,
  useTaxRule,
  useTaxRules,
  useUpdateTaxRule,
  TAX_RULE_PAGE_SIZE,
  type TaxRule,
  type UpdateTaxRuleBody,
} from "../api/tax-rules";
import { taxProfileKeys, useTaxProfiles } from "../api/tax-profiles";
import { DESTINATIONS, DESTINATION_LABELS, REMOVED_PROFILE_LABEL, asDestination } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { ruleTaxesBody, ruleTaxesInput, sameRuleTaxes } from "../lib/rule-taxes";
import {
  ADDITIONAL_INFO_MAX_LENGTH,
  CFOP_LENGTH,
  FISCAL_OPERATIONS,
  FISCAL_OPERATION_LABELS,
  NATURE_MAX_LENGTH,
  TAX_RULE_NAME_MAX_LENGTH,
  asFiscalOperation,
  taxRuleSchema,
  type TaxRuleInput,
  type TaxRuleValues,
} from "../schemas/tax-rule-schema";
import { AlertButton, BlocksSkeleton, ErrorNotice, InfoNotice, ReadOnlyNotice, REFRESH_LABEL, TitleSkeleton } from "./page-parts";
import { RadioField } from "@/components/shared/radio-field";
import { TAX_PROFILES_NO_PERMISSION, TaxProfileSelect } from "./tax-profile-select";
import { TextLink } from "@/components/shared/text-link";
import { TaxRuleTaxesFields, TaxRuleTaxesValues, WarningNotice, pendingTaxesText } from "./tax-rule-taxes";

const LIST_PATH = "/fiscal/regras";
const TRAIL = [{ label: "Regras fiscais", href: LIST_PATH }] as const;

export const TAX_RULE_FORM_TEXTS = {
  newTitle: "Nova regra fiscal",
  newCrumb: "Nova regra",
  accountant: "Preencha com os dados do seu contador. O sistema não sugere códigos nem alíquotas.",
  editNotice: "Mudar esta regra vale para as próximas notas. As notas já emitidas não mudam.",
  scope: "A que se aplica",
  operation: "Operação",
  profile: "Tipo de cliente",
  destination: "Destino",
  ncm: "NCM",
  ncmHelp:
    "Deixe vazio para valer para todos os produtos. Preencha só quando o contador disser que esta cultura tem tributação diferente.",
  name: "Nome da regra",
  output: "O que sai na nota",
  nature: "Natureza da operação",
  cfop: "CFOP",
  additionalInfo: "Texto legal da nota",
  taxes: "Tributos",
  taxesHelp: "Preencha com os dados do seu contador.",
  change: "Trocar",
  register: "Cadastrar regra",
  registering: "Cadastrando…",
  registered: "Regra cadastrada.",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Alterações salvas.",
  remove: "Remover regra",
  removed: "Regra removida.",
  removeText:
    "As próximas notas não usam mais esta regra, e as vendas para este tipo de cliente ficam sem regra até você cadastrar outra. As notas já emitidas não mudam.",
  openRule: "Abrir a regra",
  backToList: "regras fiscais",
} as const;

const SCOPE_IN_USE = "tax_rule_scope_in_use";

const API_ERRORS: ApiErrorOptions<TaxRuleInput> = {
  codes: { tax_rule_name_in_use: "name", [SCOPE_IN_USE]: "none", conflict: "none", not_found: "profile_id" },
};

const DESTINATION_OPTIONS = DESTINATIONS.map((value) => ({ value, label: DESTINATION_LABELS[value] }));

type Scope = Pick<TaxRuleInput, "operation" | "profile_id" | "destination" | "ncm">;

export function suggestedName(scope: Scope, profileName: string | null): string | null {
  const operation = asFiscalOperation(scope.operation);
  const destination = asDestination(scope.destination);
  if (!operation || !destination || !profileName) return null;
  const ncm = onlyDigits(scope.ncm).length === 8 ? ` de ${maskNcm(scope.ncm)}` : "";
  return `${FISCAL_OPERATION_LABELS[operation]}${ncm} a ${profileName.toLocaleLowerCase("pt-BR")} ${DESTINATION_LABELS[destination].toLocaleLowerCase("pt-BR")}`;
}

export function scopeConflictText(rule: TaxRule): string {
  const destination = asDestination(rule.destination);
  const where = destination ? DESTINATION_LABELS[destination].toLocaleLowerCase("pt-BR") : rule.destination;
  const ncm = rule.ncm ? ` e o NCM ${maskNcm(rule.ncm)}` : "";
  return `Já existe uma regra para ${rule.profile_name ?? REMOVED_PROFILE_LABEL}, ${where}${ncm}: ${rule.name}.`;
}

type TopAlert = { message: string; ruleId: string | null; refresh: boolean };
type TaxRuleControl = Control<TaxRuleInput, unknown, TaxRuleValues>;
type Preset = { operation: string | null; profile: string | null; destination: string | null };

const NO_PRESET: Preset = { operation: null, profile: null, destination: null };
const FORM_ID = "regra-fiscal";
const DRAFT_VERSION = 2;

function NcmField({ control }: { control: TaxRuleControl }) {
  return (
    <FormField
      control={control}
      name="ncm"
      label={TAX_RULE_FORM_TEXTS.ncm}
      optional
      description={TAX_RULE_FORM_TEXTS.ncmHelp}
      render={({ field, controlProps }) => (
        <NcmInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
          className="max-md:h-11 max-md:max-w-none"
        />
      )}
    />
  );
}

function NameField({ control, onType }: { control: TaxRuleControl; onType?: () => void }) {
  return (
    <FormField
      control={control}
      name="name"
      label={TAX_RULE_FORM_TEXTS.name}
      render={({ field, controlProps }) => (
        <Input
          {...controlProps}
          {...field}
          onChange={(event) => {
            onType?.();
            field.onChange(event);
          }}
          maxLength={TAX_RULE_NAME_MAX_LENGTH}
          autoComplete="off"
          className="max-md:h-11"
        />
      )}
    />
  );
}

function OutputFields({ control }: { control: TaxRuleControl }) {
  return (
    <>
      <div className="grid gap-4 md:grid-cols-[1fr_8rem]">
        <FormField
          control={control}
          name="nature"
          label={TAX_RULE_FORM_TEXTS.nature}
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} maxLength={NATURE_MAX_LENGTH} autoComplete="off" className="max-md:h-11" />
          )}
        />
        <FormField
          control={control}
          name="cfop"
          label={TAX_RULE_FORM_TEXTS.cfop}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              onChange={(event) => field.onChange(onlyDigits(event.target.value).slice(0, CFOP_LENGTH))}
              inputMode="numeric"
              autoComplete="off"
              className="max-w-32 tabular-nums max-md:h-11 max-md:max-w-none"
            />
          )}
        />
      </div>
      <FormField
        control={control}
        name="additional_info"
        label={TAX_RULE_FORM_TEXTS.additionalInfo}
        optional
        render={({ field, controlProps }) => (
          <Textarea {...controlProps} {...field} rows={3} maxLength={ADDITIONAL_INFO_MAX_LENGTH} />
        )}
      />
    </>
  );
}

function TopAlertView({ top, onRefresh }: { top: TopAlert; onRefresh: () => void }) {
  return (
    <ErrorNotice message={top.message}>
      {top.ruleId ? <TextLink href={`/fiscal/regras/${top.ruleId}`}>{TAX_RULE_FORM_TEXTS.openRule}</TextLink> : null}
      {top.refresh ? <AlertButton onClick={onRefresh}>{REFRESH_LABEL}</AlertButton> : null}
    </ErrorNotice>
  );
}

function useNameSuggestion(form: UseFormReturn<TaxRuleInput, unknown, TaxRuleValues>, enabled: boolean) {
  const typed = useRef(!enabled);
  const canReadProfiles = useCan("tax_profile:read");
  const profiles = useTaxProfiles({ enabled: enabled && canReadProfiles });
  const scope = useWatch({ control: form.control, name: ["operation", "profile_id", "destination", "ncm"] });
  const [operation, profileId, destination, ncm] = scope;
  const profileName = (profiles.data?.data ?? []).find((profile) => profile.id === profileId)?.name ?? null;
  const suggestion = suggestedName({ operation, profile_id: profileId, destination, ncm }, profileName);

  useEffect(() => {
    if (typed.current || suggestion === null) return;
    if (form.getValues("name") !== suggestion) form.setValue("name", suggestion, { shouldDirty: true });
  }, [suggestion, form]);

  return () => {
    typed.current = true;
  };
}

function ScopeFields({
  control,
  fromCell = false,
  onChangeScope,
}: {
  control: TaxRuleControl;
  fromCell?: boolean;
  onChangeScope?: () => void;
}) {
  const [operation, profileId, destination] = useWatch({ control, name: ["operation", "profile_id", "destination"] });
  const canReadProfiles = useCan("tax_profile:read");
  const profiles = useTaxProfiles({ enabled: canReadProfiles });
  if (fromCell) {
    const profileName = (profiles.data?.data ?? []).find((profile) => profile.id === profileId)?.name ?? null;
    const destinationValue = asDestination(destination);
    const operationValue = asFiscalOperation(operation);
    return (
      <div className="flex flex-col gap-3">
        <LabeledValueList>
          <LabeledValue label={TAX_RULE_FORM_TEXTS.operation} value={operationValue ? FISCAL_OPERATION_LABELS[operationValue] : null} />
          <LabeledValue label={TAX_RULE_FORM_TEXTS.profile} value={profileName} />
          <LabeledValue label={TAX_RULE_FORM_TEXTS.destination} value={destinationValue ? DESTINATION_LABELS[destinationValue] : null} />
        </LabeledValueList>
        <Button type="button" variant="link" className="h-auto self-start px-0 max-md:min-h-11" onClick={onChangeScope}>
          {TAX_RULE_FORM_TEXTS.change}
        </Button>
      </div>
    );
  }
  return (
    <div className="flex flex-col gap-4">
      <div className="grid gap-4 md:grid-cols-2">
        <FormField
          control={control}
          name="operation"
          label={TAX_RULE_FORM_TEXTS.operation}
          render={({ field, controlProps }) => (
            <Select value={field.value ?? ""} onValueChange={field.onChange} disabled={FISCAL_OPERATIONS.length === 1}>
              <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                <SelectValue>
                  {asFiscalOperation(field.value) ? FISCAL_OPERATION_LABELS[asFiscalOperation(field.value) ?? "sale"] : null}
                </SelectValue>
              </SelectTrigger>
              <SelectContent position="popper" align="start">
                {FISCAL_OPERATIONS.map((value) => (
                  <SelectItem key={value} value={value}>
                    {FISCAL_OPERATION_LABELS[value]}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        />
        <FormField
          control={control}
          name="profile_id"
          label={TAX_RULE_FORM_TEXTS.profile}
          render={({ field, controlProps }) => (
            <TaxProfileSelect
              {...controlProps}
              ref={field.ref}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
            />
          )}
        />
      </div>
      {!canReadProfiles ? <InfoNotice>{TAX_PROFILES_NO_PERMISSION}</InfoNotice> : null}
      <RadioField inline control={control} name="destination" legend={TAX_RULE_FORM_TEXTS.destination} options={DESTINATION_OPTIONS} />
    </div>
  );
}

function inputOf(rule: TaxRule | null, preset: Preset): TaxRuleInput {
  return {
    operation: rule?.operation ?? asFiscalOperation(preset.operation) ?? "sale",
    profile_id: rule?.profile_id ?? preset.profile,
    destination: rule?.destination ?? asDestination(preset.destination),
    ncm: rule?.ncm ?? "",
    name: rule?.name ?? "",
    nature: rule?.nature ?? "",
    cfop: rule?.cfop ?? "",
    additional_info: rule?.additional_info ?? "",
    taxes: ruleTaxesInput(rule?.taxes),
  };
}

function changesOf(values: TaxRuleValues, rule: TaxRule): UpdateTaxRuleBody {
  return {
    ...(values.operation !== rule.operation ? { operation: values.operation } : {}),
    ...(values.profile_id !== rule.profile_id ? { profile_id: values.profile_id } : {}),
    ...(values.destination !== rule.destination ? { destination: values.destination } : {}),
    ...(values.ncm !== rule.ncm ? { ncm: values.ncm } : {}),
    ...(values.name !== rule.name ? { name: values.name } : {}),
    ...(values.nature !== rule.nature ? { nature: values.nature } : {}),
    ...(values.cfop !== rule.cfop ? { cfop: values.cfop } : {}),
    ...(values.additional_info !== rule.additional_info ? { additional_info: values.additional_info } : {}),
    ...(sameRuleTaxes(values.taxes, ruleTaxesInput(rule.taxes)) ? {} : { taxes: ruleTaxesBody(values.taxes) }),
  };
}

function useScopeHolder(ruleId: string | null) {
  const canRead = useCan("tax_rule:read");
  const loaded = useTaxRules({ operation: "sale", per_page: TAX_RULE_PAGE_SIZE }, { enabled: canRead });
  return (values: TaxRuleValues) =>
    (loaded.data?.data ?? []).find(
      (item) =>
        item.id !== ruleId &&
        item.operation === values.operation &&
        item.profile_id === values.profile_id &&
        item.destination === values.destination &&
        item.ncm === values.ncm,
    );
}

function conflictAlert(error: unknown, holderOf: () => TaxRule | undefined): TopAlert | null {
  if (!isApiError(error) || (error.code !== SCOPE_IN_USE && error.code !== "conflict")) return null;
  const holder = error.code === SCOPE_IN_USE ? holderOf() : undefined;
  return holder
    ? { message: scopeConflictText(holder), ruleId: holder.id, refresh: false }
    : { message: error.message, ruleId: null, refresh: true };
}

function TaxRuleCreateForm({ preset }: { preset: Preset }) {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const register = useRegisterTaxRule();
  const holderOf = useScopeHolder(null);
  const [top, setTop] = useState<TopAlert | null>(null);
  const fromCellStart = preset.profile !== null && asDestination(preset.destination) !== null;
  const [fromCell, setFromCell] = useState(fromCellStart);
  const form = useForm<TaxRuleInput, unknown, TaxRuleValues>({
    resolver: zodResolver(taxRuleSchema()),
    mode: "onTouched",
    defaultValues: inputOf(null, preset),
  });
  const nameTyped = useNameSuggestion(form, true);
  const leave = () => router.push(LIST_PATH);

  useEffect(() => {
    if (fromCellStart) form.setFocus("nature");
  }, [fromCellStart, form]);

  const onSubmit = async (values: TaxRuleValues) => {
    setTop(null);
    try {
      await register.mutateAsync({ ...values, taxes: ruleTaxesBody(values.taxes) });
    } catch (error) {
      setTop(conflictAlert(error, () => holderOf(values)));
      if (isNotFound(error)) {
        setFromCell(false);
        void queryClient.invalidateQueries({ queryKey: taxProfileKeys.all });
      }
      throw error;
    }
    notify.success(TAX_RULE_FORM_TEXTS.registered);
    leave();
  };

  const refresh = () => {
    setTop(null);
    void queryClient.invalidateQueries({ queryKey: taxRuleKeys.lists() });
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-6">
      <InfoNotice>{TAX_RULE_FORM_TEXTS.accountant}</InfoNotice>
      {top ? <TopAlertView top={top} onRefresh={refresh} /> : null}
      <section aria-labelledby="a-que-se-aplica" className="flex flex-col gap-4">
        <h2 id="a-que-se-aplica" className="text-lg font-semibold tracking-tight">
          {TAX_RULE_FORM_TEXTS.scope}
        </h2>
        <ScopeFields control={form.control} fromCell={fromCell} onChangeScope={() => setFromCell(false)} />
        <NcmField control={form.control} />
      </section>
      <Separator />
      <NameField control={form.control} onType={nameTyped} />
      <Separator />
      <section aria-labelledby="o-que-sai-na-nota" className="flex flex-col gap-4">
        <h2 id="o-que-sai-na-nota" className="text-lg font-semibold tracking-tight">
          {TAX_RULE_FORM_TEXTS.output}
        </h2>
        <OutputFields control={form.control} />
      </section>
      <Separator />
      <section aria-labelledby="tributos" className="flex flex-col gap-4">
        <h2 id="tributos" className="text-lg font-semibold tracking-tight">
          {TAX_RULE_FORM_TEXTS.taxes}
        </h2>
        <p className="text-sm text-muted-foreground">{TAX_RULE_FORM_TEXTS.taxesHelp}</p>
        <TaxRuleTaxesFields control={form.control} />
      </section>
      <FormActions
        submitLabel={TAX_RULE_FORM_TEXTS.register}
        pendingLabel={TAX_RULE_FORM_TEXTS.registering}
        onCancel={leave}
      />
    </Form>
  );
}

function TaxRuleEditForm({ rule }: { rule: TaxRule }) {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const canReadProfiles = useCan("tax_profile:read");
  const update = useUpdateTaxRule(rule.id);
  const holderOf = useScopeHolder(rule.id);
  const [top, setTop] = useState<TopAlert | null>(null);
  const form = useForm<TaxRuleInput, unknown, TaxRuleValues>({
    resolver: zodResolver(taxRuleSchema(ruleTaxesInput(rule.taxes))),
    mode: "onTouched",
    defaultValues: inputOf(rule, NO_PRESET),
  });
  const leave = () => router.push(LIST_PATH);

  const onSubmit = async (values: TaxRuleValues) => {
    setTop(null);
    try {
      await update.mutateAsync(changesOf(values, rule));
    } catch (error) {
      setTop(conflictAlert(error, () => holderOf(values)));
      if (isNotFound(error)) {
        void queryClient.invalidateQueries({ queryKey: taxProfileKeys.all });
        void queryClient.invalidateQueries({ queryKey: taxRuleKeys.detail(rule.id) });
      }
      throw error;
    }
    notify.success(TAX_RULE_FORM_TEXTS.saved);
    leave();
  };

  const refresh = async () => {
    void queryClient.invalidateQueries({ queryKey: taxRuleKeys.lists() });
    const fresh = await queryClient.fetchQuery({ ...taxRuleQueryOptions(rule.id), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    setTop(null);
    form.reset(inputOf(fresh, NO_PRESET));
  };

  const steps: StepDefinition<TaxRuleInput>[] = [
    {
      id: "escopo",
      title: TAX_RULE_FORM_TEXTS.scope,
      fields: ["operation", "profile_id", "destination", "ncm"],
      render: () => (
        <>
          <ScopeFields control={form.control} />
          <NcmField control={form.control} />
        </>
      ),
    },
    {
      id: "nota",
      title: TAX_RULE_FORM_TEXTS.output,
      fields: ["name", "nature", "cfop", "additional_info"],
      render: () => (
        <>
          <NameField control={form.control} />
          <OutputFields control={form.control} />
        </>
      ),
    },
    {
      id: "tributos",
      title: TAX_RULE_FORM_TEXTS.taxes,
      description: TAX_RULE_FORM_TEXTS.taxesHelp,
      fields: ["taxes"],
      render: () => <TaxRuleTaxesFields control={form.control} />,
    },
  ];

  return (
    <div className="flex flex-col gap-6">
      <InfoNotice>{TAX_RULE_FORM_TEXTS.accountant}</InfoNotice>
      <InfoNotice>{TAX_RULE_FORM_TEXTS.editNotice}</InfoNotice>
      <PendingTaxesNotice rule={rule} />
      {top ? <TopAlertView top={top} onRefresh={() => void refresh()} /> : null}
      <StepForm
        form={form}
        steps={steps}
        mode="page"
        formId={FORM_ID}
        draftVersion={DRAFT_VERSION}
        submitLabel={TAX_RULE_FORM_TEXTS.save}
        pendingLabel={TAX_RULE_FORM_TEXTS.saving}
        onSubmit={(values) => onSubmit(values)}
        onCancel={leave}
        apiErrors={API_ERRORS}
        submitDisabled={!canReadProfiles}
      />
    </div>
  );
}

function PendingTaxesNotice({ rule }: { rule: TaxRule }) {
  const pending = rule.current_version?.pending_taxes ?? [];
  return pending.length > 0 ? <WarningNotice>{pendingTaxesText(pending)}</WarningNotice> : null;
}

function TaxRuleReadOnly({ rule }: { rule: TaxRule }) {
  const destination = asDestination(rule.destination);
  const operation = asFiscalOperation(rule.operation);
  return (
    <div className="flex flex-col gap-6">
      <ReadOnlyNotice />
      <PendingTaxesNotice rule={rule} />
      <LabeledValueList>
        <LabeledValue label={TAX_RULE_FORM_TEXTS.operation} value={operation ? FISCAL_OPERATION_LABELS[operation] : rule.operation} />
        <LabeledValue label={TAX_RULE_FORM_TEXTS.profile} value={rule.profile_name ?? REMOVED_PROFILE_LABEL} />
        <LabeledValue label={TAX_RULE_FORM_TEXTS.destination} value={destination ? DESTINATION_LABELS[destination] : rule.destination} />
        <LabeledValue label={TAX_RULE_FORM_TEXTS.ncm} value={rule.ncm ? <Ncm value={rule.ncm} /> : null} />
        <LabeledValue label={TAX_RULE_FORM_TEXTS.name} value={rule.name} />
        <LabeledValue label={TAX_RULE_FORM_TEXTS.nature} value={rule.nature} />
        <LabeledValue label={TAX_RULE_FORM_TEXTS.cfop} value={<span className="tabular-nums">{rule.cfop}</span>} />
        <LabeledValue label={TAX_RULE_FORM_TEXTS.additionalInfo} value={rule.additional_info} />
      </LabeledValueList>
      <section aria-labelledby="tributos" className="flex flex-col gap-4">
        <h2 id="tributos" className="text-lg font-semibold tracking-tight">
          {TAX_RULE_FORM_TEXTS.taxes}
        </h2>
        <TaxRuleTaxesValues taxes={ruleTaxesInput(rule.taxes)} />
      </section>
      <div className="flex md:justify-end">
        <Button asChild variant="outline" className="max-md:w-full">
          <Link href={LIST_PATH}>Voltar</Link>
        </Button>
      </div>
    </div>
  );
}

function TaxRuleEdit({ id }: { id: string }) {
  const router = useRouter();
  const rule = useTaxRule(id);
  const canUpdate = useCan("tax_rule:update");
  const canDelete = useCan("tax_rule:delete");
  const remove = useRemoveTaxRule();
  const [confirming, setConfirming] = useState(false);

  if (rule.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current="Regra fiscal" />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton />
      </div>
    );
  }
  if (rule.isLoadingError && isForbidden(rule.error)) return <ForbiddenState />;
  if (rule.isLoadingError && isNotFound(rule.error)) return <NotFoundState listName={TAX_RULE_FORM_TEXTS.backToList} listHref={LIST_PATH} />;
  if (!rule.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Regra fiscal" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Regra fiscal" />} />
        <ErrorAlert message={errorMessage(rule.error)} onRetry={() => void rule.refetch()} />
      </div>
    );
  }

  const data = rule.data;
  return (
    <div className="mx-auto w-full max-w-3xl">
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
              {TAX_RULE_FORM_TEXTS.remove}
            </Button>
          ) : null
        }
      />
      {canUpdate ? <TaxRuleEditForm rule={data} /> : <TaxRuleReadOnly rule={data} />}
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={`Remover a regra ${data.name}?`}
        description={TAX_RULE_FORM_TEXTS.removeText}
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        onConfirm={async () => {
          await remove.mutateAsync(data.id);
          notify.success(TAX_RULE_FORM_TEXTS.removed);
          router.push(LIST_PATH);
        }}
      />
    </div>
  );
}

export function TaxRuleCreatePage({
  operation,
  profile,
  destination,
}: {
  operation?: string | null;
  profile?: string | null;
  destination?: string | null;
}) {
  const canCreate = useCan("tax_rule:create");
  if (!canCreate) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader
        title={TAX_RULE_FORM_TEXTS.newTitle}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={TAX_RULE_FORM_TEXTS.newCrumb} />}
      />
      <TaxRuleCreateForm
        preset={{ operation: operation ?? null, profile: profile ?? null, destination: destination ?? null }}
      />
    </div>
  );
}

export function TaxRuleEditPage({ id }: { id: string }) {
  const canRead = useCan("tax_rule:read");
  return canRead ? <TaxRuleEdit id={id} /> : <ForbiddenState />;
}
