"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { ChevronRight, Info, Plus } from "lucide-react";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { toast } from "sonner";
import { useEffect, useId, useRef, useState, type ReactNode, type RefObject } from "react";
import { Controller, useForm, useFormContext, useFormState, useWatch } from "react-hook-form";

import { ADDRESS_LABELS, AddressFields } from "@/components/shared/address-fields";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentInput } from "@/components/shared/document-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FocusedAlert, FocusedAlertAction } from "@/components/shared/focused-alert";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FieldErrorMessage, FieldLabelText, FormField } from "@/components/shared/form-field";
import { Document, Phone } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Field, FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  isFirstAnswerLost,
  isLostAnswer,
  useRegisterKey,
} from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { EMPTY_ADDRESS, addressFormValues, type AddressValue } from "@/lib/form-schemas";
import { maskCep } from "@/lib/masks";
import { SUCCESS_TOAST_DURATION, notify } from "@/lib/notify";
import {
  PARTNER_TYPE_LABELS,
  partnerQueryOptions,
  type Partner,
  type PartnerType,
} from "@/lib/records/partners";
import { stateLabel } from "@/lib/states";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { fetchNotePartner, useNotePartner, type NoteSource } from "../api/note-partner";
import {
  REGISTER_PARTNER_PATH,
  findSameNamePartners,
  usePartner,
  useRegisterPartner,
  useRemovePartner,
  useUpdatePartner,
  type PartnerPhoneInput,
  type RegisterPartnerBody,
  type UpdatePartnerBody,
} from "../api/partners";
import { prefillOf, type NoteField, type NoteMark, type NotePrefill } from "../lib/note-prefill";
import { noteSourceOf, returnPathOf, withPartner } from "../lib/partner-link";
import {
  PARTNER_FORM_TYPES,
  STATE_REGISTRATION_EXEMPT,
  partnerSchema,
  typedStateRegistration,
  type PartnerInput,
  type PartnerValues,
} from "../schemas/partner-schema";
import { READ_ONLY_TEXT } from "./member-form";
import { PartnerDuplicateDialog } from "./partner-duplicate-dialog";
import { IncompleteBadge, MissingFieldsBanner, focusFirstMissing } from "./partner-incomplete";
import { PartnerPersonKindField, isDocumentEmpty } from "./partner-person-kind-field";
import { PARTNERS_PATH, PARTNER_INCOMPLETE_TEXTS, newPaymentAccountPath } from "./partner-labels";
import { PHONE_LABEL_ENABLED, PartnerPhonesField } from "./partner-phones-field";
import { PartnerSectionNav } from "./partner-section-nav";
import { NEW_PAYMENT_ACCOUNT_LABEL } from "./payment-account-labels";

export const NEW_PARTNER_TITLE = "Novo parceiro";
export const SAVE_ANOTHER_LABEL = "Salvar e cadastrar outro";
export const CLEARED_STATUS = "Parceiro cadastrado. Formulário limpo.";
const TYPES_HELP = "Escolha pelo menos um.";
const STATE_REGISTRATION_HELP = "Necessária nas notas emitidas para este parceiro, quando ele tem.";
const ADDRESS_TITLE = "Endereço";
const ADDRESS_HELP = "Necessário para emitir notas para este parceiro.";

const TRAIL = [{ label: "Parceiros", href: PARTNERS_PATH }] as const;

const ADDRESS_ERROR_FIELDS = {
  zip: "address.zip",
  street: "address.street",
  number: "address.number",
  complement: "address.complement",
  district: "address.district",
  state: "address.state",
  city: "address.city",
  city_code: "address.city_code",
} as const;

const DUPLICATE_DECLINED = "duplicate_name_declined";
const DOCUMENT_IN_USE = "partner_document_in_use";

const NOTE_TEXTS = {
  filled: "Dados da nota.",
  nameAdjusted: "O nome foi ajustado para maiúsculas e minúsculas: confira.",
  unavailable: "Não foi possível trazer os dados da nota. Preencha o cadastro.",
  registered: (name: string) => `Já existe o parceiro ${name} com este documento.`,
  removed: (name: string) => `O parceiro ${name} com este documento foi removido.`,
  untouched: "Da nota.",
  written: (text: string) => `Na nota: ${text}`,
  types: (labels: string) => `Sugestão pela nota: ${labels}.`,
  back: "Voltar",
  owner: (name: string) => `É ${name}.`,
  backWithOwner: "Voltar com este parceiro",
};

type DuplicateAsk = { matches: Partner[]; resolve: (continueSaving: boolean) => void };

const API_ERRORS: ApiErrorOptions<PartnerInput> = {
  fields: ADDRESS_ERROR_FIELDS,
  codes: {
    [DOCUMENT_IN_USE]: "document",
    conflict: "none",
    network: "alert",
    [DUPLICATE_DECLINED]: "none",
    ...REGISTER_KEY_ERRORS,
  },
};

function defaultsOf(partner: Partner | null): PartnerInput {
  const registration = partner?.state_registration ?? "";
  return {
    name: partner?.name ?? "",
    document: partner?.document ?? "",
    person_kind: partner?.person_kind ?? null,
    phones: partner
      ? partner.phones.map((row) => ({ phone: row.phone, label: row.label, is_main: row.is_main }))
      : [],
    types: partner ? [...partner.types] : [],
    state_registration: registration,
    exempt: registration === STATE_REGISTRATION_EXEMPT,
    address: addressFormValues(partner?.address),
  };
}

function phoneBody(rows: PartnerValues["phones"]): PartnerPhoneInput[] {
  return rows.map((row) => ({ phone: row.phone, label: cleanLabel(row.label), is_main: row.is_main }));
}

function cleanLabel(label: string | null | undefined): string | null {
  return label?.trim() ? label.trim() : null;
}

function samePhones(next: PartnerPhoneInput[], current: Partner["phones"]): boolean {
  return (
    next.length === current.length &&
    next.every(
      (row, index) =>
        row.phone === current[index]?.phone &&
        row.is_main === current[index]?.is_main &&
        cleanLabel(row.label) === cleanLabel(current[index]?.label),
    )
  );
}

function registerBody(values: PartnerValues): RegisterPartnerBody {
  return {
    name: values.name,
    ...(values.document === null
      ? { person_kind: values.person_kind }
      : { document: values.document }),
    phones: phoneBody(values.phones),
    types: values.types,
    ...(values.state_registration ? { state_registration: values.state_registration } : {}),
    ...(values.address ? { address: values.address } : {}),
  };
}

function sameTypes(left: readonly PartnerType[], right: readonly PartnerType[]): boolean {
  return left.length === right.length && left.every((type) => right.includes(type));
}

function sameAddress(next: AddressValue | null, current: Partner["address"]): boolean {
  if (!next || !current) return next === current;
  return (
    next.zip === current.zip &&
    next.street === current.street &&
    next.number === current.number &&
    (next.complement ?? "") === (current.complement ?? "") &&
    next.district === current.district &&
    next.state === current.state &&
    next.city === current.city &&
    next.city_code === current.city_code
  );
}

function updateBody(base: Partner, values: PartnerValues): UpdatePartnerBody {
  const body: UpdatePartnerBody = {};
  if (values.name !== base.name) body.name = values.name;
  if (values.document !== base.document) body.document = values.document;
  if (
    values.document === null &&
    (values.document !== base.document || values.person_kind !== base.person_kind)
  ) {
    body.person_kind = values.person_kind;
  }
  const phones = phoneBody(values.phones);
  if (!samePhones(phones, base.phones)) body.phones = phones;
  if (!sameTypes(values.types, base.types)) body.types = values.types;
  if (values.state_registration !== base.state_registration) {
    body.state_registration = values.state_registration;
  }
  if (!sameAddress(values.address, base.address)) body.address = values.address;
  return body;
}

function notifySaved(title: string, partner: Partner): void {
  if (!partner.incomplete) {
    notify.success(title);
    return;
  }
  toast.warning(title, {
    description: PARTNER_INCOMPLETE_TEXTS.toastTitleDescription,
    duration: SUCCESS_TOAST_DURATION * 2,
  });
}

function NoteText({ field, mark }: { field: NoteField; mark: NoteMark }) {
  const { control } = useFormContext<PartnerInput>();
  const current = useWatch({ control, name: field });
  return <>{JSON.stringify(current) === mark.value ? NOTE_TEXTS.untouched : NOTE_TEXTS.written(mark.text)}</>;
}

function TypesField({ form, suggested }: { form: ReturnType<typeof usePartnerForm>; suggested: PartnerType[] }) {
  const errorId = useId();
  const helpId = useId();
  const noteId = useId();
  return (
    <Controller
      control={form.control}
      name="types"
      render={({ field, fieldState }) => {
        const message = fieldState.error?.message;
        return (
          <FieldSet
            data-invalid={message ? true : undefined}
            aria-describedby={`${message ? errorId : helpId}${suggested.length > 0 ? ` ${noteId}` : ""}`}
            className="gap-0"
          >
            <FieldLegend variant="label">Tipo de parceiro</FieldLegend>
            <div className="flex flex-col md:flex-row md:flex-wrap md:gap-x-6">
              {PARTNER_FORM_TYPES.map((type, index) => (
                <label
                  key={type}
                  className="flex min-h-11 cursor-pointer items-center gap-2 text-sm md:min-h-9"
                >
                  <Checkbox
                    ref={index === 0 ? field.ref : undefined}
                    checked={field.value.includes(type)}
                    aria-invalid={message ? true : undefined}
                    onBlur={field.onBlur}
                    onCheckedChange={(checked) =>
                      field.onChange(
                        checked === true
                          ? [...field.value, type]
                          : field.value.filter((each) => each !== type),
                      )
                    }
                  />
                  {PARTNER_TYPE_LABELS[type]}
                </label>
              ))}
            </div>
            <Field className="mt-2">
              {message ? (
                <FieldErrorMessage id={errorId} message={message} />
              ) : (
                <FieldDescription id={helpId}>{TYPES_HELP}</FieldDescription>
              )}
              {suggested.length > 0 ? (
                <FieldDescription id={noteId}>
                  {NOTE_TEXTS.types(suggested.map((type) => PARTNER_TYPE_LABELS[type]).join(", "))}
                </FieldDescription>
              ) : null}
            </Field>
          </FieldSet>
        );
      }}
    />
  );
}

function StateRegistrationField({ form, note }: { form: ReturnType<typeof usePartnerForm>; note?: ReactNode }) {
  const exempt = useWatch({ control: form.control, name: "exempt" });
  return (
    <FormField
      control={form.control}
      name="state_registration"
      label="Inscrição estadual"
      optional
      description={STATE_REGISTRATION_HELP}
      note={note}
      render={({ field, controlProps }) => (
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
          <Input
            {...controlProps}
            name={field.name}
            ref={field.ref}
            value={field.value}
            onChange={(event) => field.onChange(typedStateRegistration(event.target.value))}
            onBlur={field.onBlur}
            disabled={exempt}
            autoComplete="off"
            className="tabular-nums md:max-w-64"
          />
          <Controller
            control={form.control}
            name="exempt"
            render={({ field: exemptField }) => (
              <label className="flex min-h-11 cursor-pointer items-center gap-2 text-sm md:min-h-9">
                <Checkbox
                  ref={exemptField.ref}
                  aria-label="Isento de inscrição estadual"
                  checked={exemptField.value}
                  onCheckedChange={(checked) => {
                    const on = checked === true;
                    exemptField.onChange(on);
                    form.setValue("state_registration", on ? STATE_REGISTRATION_EXEMPT : "", {
                      shouldDirty: true,
                      shouldValidate: form.formState.isSubmitted,
                    });
                  }}
                />
                Isento
              </label>
            )}
          />
        </div>
      )}
    />
  );
}

function AddressSection({
  form,
  initiallyOpen,
  note,
}: {
  form: ReturnType<typeof usePartnerForm>;
  initiallyOpen: boolean;
  note?: ReactNode;
}) {
  const noteId = useId();
  const [open, setOpen] = useState(initiallyOpen);
  const content = useRef<HTMLDivElement>(null);
  const { errors } = useFormState({ control: form.control, name: "address" });
  const expanded = open || Boolean(errors.address);

  const changeOpen = (next: boolean) => {
    setOpen(next);
    if (next) {
      window.requestAnimationFrame(() => content.current?.scrollIntoView({ block: "nearest" }));
    }
  };

  const clear = () => {
    form.setValue("address", EMPTY_ADDRESS, { shouldDirty: true });
    form.clearErrors("address");
  };

  return (
    <Collapsible open={expanded} onOpenChange={changeOpen} className="flex flex-col gap-1">
      <CollapsibleTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          className="group -ml-2.5 self-start"
          aria-describedby={note ? noteId : undefined}
        >
          <ChevronRight
            aria-hidden="true"
            data-icon="inline-start"
            className="transition-transform group-data-[state=open]:rotate-90 motion-reduce:transition-none"
          />
          <FieldLabelText label={ADDRESS_TITLE} optional />
        </Button>
      </CollapsibleTrigger>
      <p className="text-sm text-muted-foreground">{ADDRESS_HELP}</p>
      {note ? (
        <p id={noteId} className="text-sm wrap-anywhere text-muted-foreground">
          {note}
        </p>
      ) : null}
      <CollapsibleContent ref={content} className="flex flex-col gap-4 pt-4">
        <AddressFields control={form.control} name="address" />
        <Button type="button" variant="ghost" className="self-end" onClick={clear}>
          Limpar endereço
        </Button>
      </CollapsibleContent>
    </Collapsible>
  );
}

function usePartnerForm(partner: Partner | null, prefill: NotePrefill | null) {
  return useForm<PartnerInput, unknown, PartnerValues>({
    resolver: zodResolver(partnerSchema),
    mode: "onTouched",
    defaultValues: prefill?.values ?? defaultsOf(partner),
  });
}

function submitAnother(formId: string, anotherRef: RefObject<boolean>): void {
  const element = document.getElementById(formId);
  if (!(element instanceof HTMLFormElement)) return;
  anotherRef.current = true;
  element.requestSubmit();
}

function PartnerForm({
  partner,
  formId,
  anotherRef,
  returnPath = null,
  source = null,
  prefill = null,
}: {
  partner: Partner | null;
  formId: string;
  anotherRef: RefObject<boolean>;
  returnPath?: string | null;
  source?: NoteSource | null;
  prefill?: NotePrefill | null;
}) {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const register = useRegisterPartner();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_PARTNER_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const lastAnother = useRef(false);
  const confirmed = useRef<string | null>(null);
  const update = useUpdatePartner(partner?.id ?? "");
  const form = usePartnerForm(partner, prefill);
  const { isSubmitting } = useFormState({ control: form.control });
  const [base, setBase] = useState(partner);
  const [conflict, setConflict] = useState<string | null>(null);
  const [status, setStatus] = useState("");
  const [round, setRound] = useState(0);
  const focusedRound = useRef(0);
  const anotherSubmit = useRef(false);
  const opener = useRef<HTMLElement | null>(null);
  const canReadPartners = useCan("partner:read");
  const homePath = canReadPartners ? PARTNERS_PATH : "/";
  const leavePath = returnPath ?? homePath;
  const [duplicates, setDuplicates] = useState<DuplicateAsk | null>(null);
  const [registered, setRegistered] = useState<{ id: string; name: string } | null>(null);

  useEffect(() => {
    if (round === focusedRound.current || isSubmitting) return;
    focusedRound.current = round;
    form.setFocus("name");
  }, [round, isSubmitting, form]);

  const refresh = async () => {
    if (!base) return;
    try {
      const fresh = await queryClient.fetchQuery({ ...partnerQueryOptions(base.id), staleTime: 0 });
      setBase(fresh);
      form.reset(defaultsOf(fresh));
      setConflict(null);
    } catch (error) {
      notify.error(errorMessage(error));
    }
  };

  const onSubmit = async (values: PartnerValues) => {
    const keepGoing = anotherSubmit.current;
    setConflict(null);
    setStatus("");
    if (base) {
      let saved = base;
      try {
        const body = updateBody(base, values);
        if (Object.keys(body).length > 0) saved = await update.mutateAsync(body);
      } catch (error) {
        if (isApiError(error) && error.code === "conflict") setConflict(error.message);
        throw error;
      }
      notifySaved("Alterações salvas.", saved);
      router.push(PARTNERS_PATH);
      return;
    }
    lastAnother.current = keepGoing;
    const typed = JSON.stringify(values);
    if (values.document === null && canReadPartners && confirmed.current !== typed) {
      const matches = await findDuplicates(values.name);
      if (matches.length > 0 && !(await askDuplicate(matches))) {
        throw new ApiError({ status: 0, code: DUPLICATE_DECLINED, message: "" });
      }
    }
    confirmed.current = typed;
    let saved: { partner: Partner; alreadySaved: boolean };
    try {
      saved = await register.mutateAsync({ ...registerBody(values), answerLost: answerLost.current });
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (!isLostAnswer(error)) confirmed.current = null;
      if (outcome.refusedAfterLeaving(error)) return;
      setRegistered(null);
      if (
        source &&
        isApiError(error) &&
        error.code === DOCUMENT_IN_USE &&
        values.document === prefill?.values.document
      ) {
        setRegistered(await findRegistered(source));
      }
      throw error;
    }
    answerLost.current = false;
    confirmed.current = null;
    const { partner: created, alreadySaved } = saved;
    if (alreadySaved || !created.incomplete) outcome.saved(alreadySaved, "Parceiro cadastrado.");
    else if (!outcome.signedOut()) notifySaved("Parceiro cadastrado.", created);
    const activeCompanyId = getActiveCompanyId();
    const switched = Boolean(activeCompanyId) && activeCompanyId !== companyId;
    if (!keepGoing || switched) {
      router.push(returnPath && !switched ? withPartner(returnPath, created.id) : homePath);
      return;
    }
    form.reset(defaultsOf(null));
    setRound((count) => count + 1);
    if (alreadySaved) setStatus(`${ALREADY_SAVED_MESSAGE} Formulário limpo.`);
    else setStatus(created.incomplete ? PARTNER_INCOMPLETE_TEXTS.clearedStatus : CLEARED_STATUS);
  };

  const findRegistered = async (note: NoteSource) => {
    try {
      const { partner: found } = await fetchNotePartner(note, companyId);
      return found?.removed ? null : found;
    } catch {
      return null;
    }
  };

  const findDuplicates = async (name: string): Promise<Partner[]> => {
    try {
      return await findSameNamePartners(queryClient, name);
    } catch {
      return [];
    }
  };

  const askDuplicate = (matches: Partner[]) =>
    new Promise<boolean>((resolve) => setDuplicates({ matches, resolve }));

  const answerDuplicate = (continueSaving: boolean) => {
    duplicates?.resolve(continueSaving);
    setDuplicates(null);
  };

  const noteOf = (field: NoteField) => {
    const mark = prefill?.marks[field];
    return mark ? <NoteText field={field} mark={mark} /> : undefined;
  };

  return (
    <div
      onSubmitCapture={(event) => {
        anotherSubmit.current = anotherRef.current;
        anotherRef.current = false;
        const submitter = event.nativeEvent instanceof SubmitEvent ? event.nativeEvent.submitter : null;
        const active = document.activeElement;
        opener.current = submitter ?? (active instanceof HTMLElement ? active : null);
      }}
    >
      <Form id={formId} form={form} onSubmit={onSubmit} apiErrors={API_ERRORS}>
        {conflict ? (
          <FocusedAlert
            message={conflict}
            action={
              <FocusedAlertAction onClick={() => void refresh()}>Atualizar</FocusedAlertAction>
            }
          />
        ) : null}
        <EarlierRecordActions
          href={canReadPartners ? PARTNERS_PATH : undefined}
          label="Ver parceiros"
          onRegisterAsNew={() => {
            renewKey();
            answerLost.current = false;
            anotherRef.current = lastAnother.current;
          }}
        />
        <FormField
          control={form.control}
          name="name"
          label="Nome"
          note={noteOf("name")}
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} autoComplete="off" autoFocus={!partner} />
          )}
        />
        <div className="grid items-start gap-6 sm:min-h-44 sm:grid-cols-2">
          <FormField
            control={form.control}
            name="document"
            label={PARTNER_INCOMPLETE_TEXTS.documentLabel}
            optional
            description={PARTNER_INCOMPLETE_TEXTS.documentHelp}
            errorHint={(type) =>
              type === DOCUMENT_IN_USE && registered && returnPath ? (
                <>
                  {NOTE_TEXTS.owner(registered.name)}{" "}
                  <TextLink href={withPartner(returnPath, registered.id)}>{NOTE_TEXTS.backWithOwner}</TextLink>
                </>
              ) : null
            }
            note={noteOf("document")}
            render={({ field, controlProps }) => (
              <DocumentInput
                {...controlProps}
                {...field}
                onChange={(value) => {
                  field.onChange(value);
                  if (!isDocumentEmpty(value)) {
                    form.clearErrors("person_kind");
                  }
                }}
              />
            )}
          />
          <PartnerPersonKindField />
        </div>
        <PartnerPhonesField note={noteOf("phones")} />
        <TypesField form={form} suggested={prefill?.values.types ?? []} />
        <StateRegistrationField form={form} note={noteOf("state_registration")} />
        <AddressSection
          key={round}
          form={form}
          initiallyOpen={Boolean(partner?.address ?? prefill?.marks.address?.value)}
          note={noteOf("address")}
        />
        <FormActions
          submitLabel={partner ? "Salvar" : "Cadastrar parceiro"}
          pendingLabel={partner ? "Salvando…" : "Cadastrando…"}
          onCancel={() => router.push(leavePath)}
          secondaryAction={
            partner || source ? undefined : (
              <Button
                type="button"
                variant="secondary"
                onClick={() => submitAnother(formId, anotherRef)}
              >
                {SAVE_ANOTHER_LABEL}
              </Button>
            )
          }
        />
        <p aria-live="polite" className="sr-only">
          {status}
        </p>
      </Form>
      <PartnerDuplicateDialog
        matches={duplicates?.matches ?? null}
        onBack={() => answerDuplicate(false)}
        onContinue={() => answerDuplicate(true)}
        returnFocusTo={opener}
      />
    </div>
  );
}

function stateRegistrationText(value: string | null): string {
  if (!value) return "Sem inscrição";
  return value === STATE_REGISTRATION_EXEMPT ? "Isento" : value;
}

function ReadOnlyPartner({ partner }: { partner: Partner }) {
  const address = partner.address;
  return (
    <div className="flex flex-col gap-6">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label="Nome" value={partner.name} />
        <LabeledValue label="CPF ou CNPJ" value={<Document value={partner.document} />} />
        <LabeledValue
          label={PARTNER_INCOMPLETE_TEXTS.personKindLegend}
          value={PARTNER_INCOMPLETE_TEXTS[partner.person_kind]}
        />
        <LabeledValue
          label={partner.phones.length === 1 ? "Telefone" : "Telefones"}
          value={
            partner.phones.length === 0 ? (
              <span className="text-muted-foreground">Nenhum telefone cadastrado.</span>
            ) : (
            <ul className="flex flex-col gap-1">
              {partner.phones.map((row) => (
                <li key={row.phone} className="flex flex-wrap items-center gap-2">
                  <Phone value={row.phone} />
                  {row.is_main && partner.phones.length > 1 ? <Badge variant="outline">Principal</Badge> : null}
                  {PHONE_LABEL_ENABLED && row.label ? (
                    <span className="text-muted-foreground">{`· ${row.label}`}</span>
                  ) : null}
                </li>
              ))}
            </ul>
            )
          }
        />
        <LabeledValue
          label="Tipo de parceiro"
          value={
            <span className="flex flex-wrap gap-1">
              {partner.types.map((type) => (
                <Badge key={type} variant="outline">
                  {PARTNER_TYPE_LABELS[type]}
                </Badge>
              ))}
            </span>
          }
        />
        <LabeledValue
          label="Inscrição estadual"
          value={<span className="tabular-nums">{stateRegistrationText(partner.state_registration)}</span>}
        />
        {address ? (
          <>
            <LabeledValue
              label={ADDRESS_LABELS.zip}
              value={<span className="tabular-nums">{maskCep(address.zip)}</span>}
            />
            <LabeledValue label={ADDRESS_LABELS.street} value={address.street} />
            <LabeledValue label={ADDRESS_LABELS.number} value={address.number} />
            <LabeledValue label={ADDRESS_LABELS.complement} value={address.complement} />
            <LabeledValue label={ADDRESS_LABELS.district} value={address.district} />
            <LabeledValue label={ADDRESS_LABELS.state} value={stateLabel(address.state)} />
            <LabeledValue label={ADDRESS_LABELS.city} value={address.city} />
            <LabeledValue
              label={ADDRESS_LABELS.cityCode}
              value={<span className="tabular-nums">{address.city_code}</span>}
            />
          </>
        ) : (
          <LabeledValue label={ADDRESS_TITLE} value={null} />
        )}
      </LabeledValueList>
      <div>
        <Button asChild variant="outline">
          <Link href={PARTNERS_PATH}>Voltar</Link>
        </Button>
      </div>
    </div>
  );
}

function Shell({
  title,
  actions,
  badges,
  nav,
  children,
}: {
  title: string;
  actions?: ReactNode;
  badges?: ReactNode;
  nav?: ReactNode;
  children: ReactNode;
}) {
  const canReadPartners = useCan("partner:read");
  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader
        title={title}
        badges={badges}
        actions={actions}
        breadcrumb={<PageBreadcrumb trail={canReadPartners ? TRAIL : [{ label: TRAIL[0].label }]} current={title} />}
      />
      {nav}
      {children}
    </div>
  );
}

function NoteAlert({ text }: { text: string }) {
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription>{text}</AlertDescription>
    </Alert>
  );
}

function PartnerFromNote({
  source,
  returnPath,
  formId,
  anotherRef,
}: {
  source: NoteSource;
  returnPath: string | null;
  formId: string;
  anotherRef: RefObject<boolean>;
}) {
  const homePath = useCan("partner:read") ? PARTNERS_PATH : "/";
  const note = useNotePartner(source);
  if (note.isPending) return <FormSkeleton />;

  const partner = note.data?.partner;
  if (partner && !partner.removed) {
    return (
      <div className="flex flex-col items-start gap-6">
        <NoteAlert text={NOTE_TEXTS.registered(partner.name)} />
        <Button asChild variant="outline">
          <Link href={returnPath ? withPartner(returnPath, partner.id) : homePath}>{NOTE_TEXTS.back}</Link>
        </Button>
      </div>
    );
  }

  const draft = note.data?.draft;
  const filled = note.data?.nameAdjusted
    ? `${NOTE_TEXTS.filled} ${NOTE_TEXTS.nameAdjusted}`
    : NOTE_TEXTS.filled;
  const withoutDraft = partner ? NOTE_TEXTS.removed(partner.name) : NOTE_TEXTS.unavailable;
  return (
    <div className="flex flex-col gap-6">
      <NoteAlert text={draft ? filled : withoutDraft} />
      <PartnerForm
        partner={null}
        formId={formId}
        anotherRef={anotherRef}
        returnPath={returnPath}
        source={source}
        prefill={draft ? prefillOf(draft, defaultsOf(null)) : null}
      />
    </div>
  );
}

export function PartnerNewPage() {
  const canCreate = useCan("partner:create");
  const formId = useId();
  const anotherRef = useRef(false);
  const companyId = useActiveCompany()?.company.id;
  const search = useSearchParams();
  if (!canCreate) return <ForbiddenState />;
  const source = noteSourceOf(search);
  const returnPath = returnPathOf(search);
  const key = `${companyId}?${search}`;
  return (
    <Shell
      title={NEW_PARTNER_TITLE}
      actions={
        source ? undefined : (
          <Button
            type="button"
            variant="outline"
            className="w-full md:hidden"
            onClick={() => submitAnother(formId, anotherRef)}
          >
            {SAVE_ANOTHER_LABEL}
          </Button>
        )
      }
    >
      {source ? (
        <PartnerFromNote
          key={key}
          source={source}
          returnPath={returnPath}
          formId={formId}
          anotherRef={anotherRef}
        />
      ) : (
        <PartnerForm
          key={key}
          partner={null}
          formId={formId}
          anotherRef={anotherRef}
          returnPath={returnPath}
        />
      )}
    </Shell>
  );
}

function RemovePartnerButton({ partner }: { partner: Partner }) {
  const router = useRouter();
  const remove = useRemovePartner();
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button
        type="button"
        variant="outline"
        className="text-destructive hover:text-destructive"
        onClick={() => setOpen(true)}
      >
        Remover parceiro
      </Button>
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        title={`Remover o parceiro ${partner.name}?`}
        description="Ele sai da lista de parceiros. Esta ação não pode ser desfeita."
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        onConfirm={async () => {
          await remove.mutateAsync(partner.id);
          notify.success("Parceiro removido.");
          router.push(PARTNERS_PATH);
        }}
      />
    </>
  );
}

function FormSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-16" />
      <div className="grid gap-6 md:grid-cols-2">
        <Skeleton className="h-16" />
        <Skeleton className="h-16" />
      </div>
      <Skeleton className="h-20" />
      <Skeleton className="h-16" />
      <Skeleton className="h-10" />
    </div>
  );
}

function NewPaymentAccountButton({ partnerId }: { partnerId: string }) {
  return (
    <Button asChild variant="outline" className="max-sm:w-full">
      <Link href={newPaymentAccountPath(partnerId)}>
        <Plus aria-hidden="true" data-icon="inline-start" />
        {NEW_PAYMENT_ACCOUNT_LABEL}
      </Link>
    </Button>
  );
}

function PartnerEditor({ id }: { id: string }) {
  const canUpdate = useCan("partner:update");
  const canDelete = useCan("partner:delete");
  const canCreateAccounts = useCan("partner_payment_account:create");
  const canReadAccounts = useCan("partner_payment_account:read");
  const formId = useId();
  const anotherRef = useRef(false);
  const content = useRef<HTMLDivElement>(null);
  const query = usePartner(id);
  const status = query.isLoadingError && isApiError(query.error) ? query.error.status : null;

  if (status === 403) return <ForbiddenState />;
  if (status === 404) return <NotFoundState listName="parceiros" listHref={PARTNERS_PATH} />;

  if (!query.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-6">
          <Skeleton className="h-8 w-56" />
        </div>
        {query.isPending ? (
          <FormSkeleton />
        ) : (
          <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
        )}
      </div>
    );
  }

  const partner = query.data;
  return (
    <Shell
      title={partner.name}
      badges={partner.incomplete ? <IncompleteBadge /> : undefined}
      actions={
        (canCreateAccounts && !canReadAccounts) || canDelete ? (
          <>
            {canCreateAccounts && !canReadAccounts ? (
              <NewPaymentAccountButton partnerId={partner.id} />
            ) : null}
            {canDelete ? <RemovePartnerButton partner={partner} /> : null}
          </>
        ) : undefined
      }
      nav={<PartnerSectionNav partnerId={partner.id} />}
    >
      <DocumentTitle title={partner.name} />
      <div ref={content}>
        <MissingFieldsBanner
          partner={partner}
          onComplete={() => focusFirstMissing(partner, content.current)}
        />
        {canUpdate ? (
          <PartnerForm key={partner.id} partner={partner} formId={formId} anotherRef={anotherRef} />
        ) : (
          <ReadOnlyPartner partner={partner} />
        )}
      </div>
    </Shell>
  );
}

export function PartnerEditPage({ id }: { id: string }) {
  const canRead = useCan("partner:read");
  if (!canRead) return <ForbiddenState />;
  return <PartnerEditor id={id} />;
}
