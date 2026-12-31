"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryState } from "nuqs";
import { useMemo, useRef, useState } from "react";
import { useController, useForm, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FormField } from "@/components/shared/form-field";
import { HARVESTS_NO_PERMISSION, HARVEST_PAGE_SIZE, HarvestSelect } from "@/components/shared/harvest-select";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import {
  PLANTINGS_NO_PERMISSION,
  PLANTING_CLEARED_TEXT,
  PlantingCombobox,
  pickHarvestInProgress,
} from "@/components/shared/planting-picker";
import { QuantityInput } from "@/components/shared/quantity-input";
import { StepForm, type StepDefinition, type StepSubmitContext } from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  RENEWED_CODE,
  isFirstAnswerLost,
  useRegisterKey,
} from "@/lib/api/register-key";
import { sayReadError } from "@/lib/api/say-read-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { harvestKeys, harvestListQueryOptions, type Harvest } from "@/lib/records/harvests";
import { plantingKeys, plantingName, plantingQueryOptions, type Planting } from "@/lib/records/plantings";
import { formatQuantity } from "@/lib/units";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { useThrottledValue } from "@/lib/use-throttled-value";
import { isCalendarDate } from "@/lib/validators";

import {
  REGISTER_HARVEST_RECORD_PATH,
  harvestRecordQueryOptions,
  useRegisterHarvestRecord,
  useUpdateHarvestRecord,
  type HarvestRecord,
  type HarvestRecordTicket,
  type UpdateHarvestRecordBody,
} from "../api/harvest-records";
import { FARMING_PATHS, plantingPath } from "../lib/paths";
import type { TicketRemainder } from "../lib/ticket-remainder";
import { useFillFromPlanting, usePresetPlanting } from "../lib/use-preset-planting";
import {
  discountText,
  harvestRecordFormSchema,
  type ChosenTicket,
  type HarvestRecordFormInput,
  type HarvestRecordFormValues,
  type WeightUnit,
} from "../schemas/harvest-record-schema";
import { GrainMerchantTicketDialog, TICKET_DIALOG_TEXTS, ticketUseText } from "./grain-merchant-ticket-dialog";
import { HARVEST_NOT_CONFIRMED, useHarvestConfirm } from "./harvest-record-confirm";
import {
  HARVEST_RECORD_TEXTS,
  RemoveHarvestRecordDialog,
  harvestFieldName,
  harvestSeasonName,
} from "./harvest-record-parts";
import { PlantingDialog } from "@/components/shared/planting-dialog";

export const HARVEST_FORM_TEXTS = {
  title: "Registrar colheita",
  list: "Colheitas",
  submit: "Registrar colheita",
  pending: "Registrando…",
  save: "Salvar",
  saving: "Salvando…",
  confirmSubmit: "Confirmar e registrar",
  confirmSave: "Confirmar e salvar",
  another: "Registrar e adicionar outra carga",
  done: "Colheita registrada.",
  saved: "Alterações salvas.",
  anotherAnnouncement: "Colheita registrada. Formulário limpo para a próxima carga.",
  stepPlace: "De onde e para onde",
  stepLoad: "A carga",
  ticket: "Código do ticket",
  ticketHelp:
    "O número que está no ticket da cerealista. Um ticket que ela digitou à mão tem número próprio, que começa com M, diferente do papel.",
  net: "Peso líquido",
  netHelp: "Antes dos descontos.",
  final: "Peso final",
  finalHelp: "Depois dos descontos. É por ele que contamos as sacas.",
  netUnit: "Unidade do peso líquido",
  finalUnit: "Unidade do peso final",
  fixedField: (canRedo: boolean) =>
    `O talhão e a safra não podem ser trocados. Para isso, ${
      canRedo ? "remova a colheita e registre outra" : "peça a quem pode remover a colheita e registrar outra"
    }.`,
  readOnly: "Você pode ver estes dados, mas não pode alterá-los.",
  back: "Voltar",
  refresh: "Atualizar listas",
  noHarvest: "Nenhuma safra encontrada.",
  editTitle: "Colheita",
  removeRecord: "Remover colheita",
  linkedTicket: "Ticket da cerealista",
  unlink: "Tirar a ligação com o ticket",
  unlinked: "Ligação com o ticket retirada. A data, o código e os pesos ficaram como estavam.",
  ticketFilled: "Ticket escolhido. A data, o código e os pesos foram preenchidos.",
  ticketPartlyUsed: "Parte deste ticket já está em outra colheita. Preenchemos só o peso que falta.",
  ticketAllUsed: "Todo o peso deste ticket já está em outra colheita. Confira antes de digitar o peso.",
  ticketUsedUnknown: "Este ticket já está em outra colheita. Digite só o peso desta carga.",
  ticketChanged:
    "A cerealista corrigiu este ticket depois. Nada mudou nesta colheita. Para usar os dados novos, escolha o ticket de novo.",
  ticketGone: "Este ticket não está mais entre os da fazenda na cerealista. Nada mudou nesta colheita.",
};

const API_ERRORS: ApiErrorOptions<HarvestRecordFormInput> = {
  fields: {
    planting_id: "planting",
    harvested_on: "harvestedOn",
    destination_id: "destination",
    net_grams: "netWeight",
    final_grams: "finalWeight",
    ticket_code: "ticketCode",
    notes: "notes",
  },
  codes: {
    field_removed: "planting",
    not_found: "none",
    forbidden: "alert",
    conflict: "toast",
    [HARVEST_NOT_CONFIRMED]: "none",
    ...REGISTER_KEY_ERRORS,
  },
};

function defaultsOf(today: string, preset: Planting | null, safra: string | null): HarvestRecordFormInput {
  return {
    harvest: preset?.harvest_id ?? safra,
    planting: preset?.id ?? null,
    harvestedOn: today,
    destination: null,
    ticketCode: "",
    ticket: null,
    netWeight: null,
    netUnit: "kg",
    finalWeight: null,
    finalUnit: "kg",
    notes: "",
  };
}

function recordDefaults(record: HarvestRecord): HarvestRecordFormInput {
  return {
    harvest: record.harvest_id,
    planting: record.planting_id,
    harvestedOn: record.harvested_on,
    destination: record.destination_id,
    ticketCode: record.ticket_code ?? "",
    ticket: record.ticket,
    netWeight: record.net_grams,
    netUnit: "kg",
    finalWeight: record.final_grams,
    finalUnit: "kg",
    notes: record.notes ?? "",
  };
}

const ANNOUNCE_INTERVAL_MS = 1_000;

const WEIGHT_UNIT_CHOICES: readonly WeightUnit[] = ["kg", "sc"];

function WeightFields({ form }: { form: ReturnType<typeof useForm<HarvestRecordFormInput, unknown, HarvestRecordFormValues>> }) {
  const [netWeight, finalWeight, netUnit, finalUnit] = useWatch({
    control: form.control,
    name: ["netWeight", "finalWeight", "netUnit", "finalUnit"],
  });
  const discount = discountText(netWeight, finalWeight);
  const final = typeof finalWeight === "number" ? finalWeight : null;
  const line =
    discount !== null && final !== null
      ? `Descontos: ${formatQuantity(discount, "kg")} · Peso final: ${formatQuantity(final, "sc")}`
      : "";
  const announced = useThrottledValue(line, ANNOUNCE_INTERVAL_MS);
  return (
    <>
      <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
        <FormField
          control={form.control}
          name="netWeight"
          label={HARVEST_FORM_TEXTS.net}
          description={HARVEST_FORM_TEXTS.netHelp}
          render={({ field, controlProps }) => (
            <QuantityInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              unit={netUnit}
              units={WEIGHT_UNIT_CHOICES}
              unitLabel={HARVEST_FORM_TEXTS.netUnit}
              onUnitChange={(unit) => form.setValue("netUnit", unit as WeightUnit)}
              onChange={field.onChange}
              onBlur={field.onBlur}
            />
          )}
        />
        <FormField
          control={form.control}
          name="finalWeight"
          label={HARVEST_FORM_TEXTS.final}
          description={HARVEST_FORM_TEXTS.finalHelp}
          render={({ field, controlProps }) => (
            <QuantityInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              unit={finalUnit}
              units={WEIGHT_UNIT_CHOICES}
              unitLabel={HARVEST_FORM_TEXTS.finalUnit}
              onUnitChange={(unit) => form.setValue("finalUnit", unit as WeightUnit)}
              onChange={field.onChange}
              onBlur={field.onBlur}
            />
          )}
        />
      </div>
      <p className="min-h-5 text-sm tabular-nums">{line}</p>
      <p role="status" aria-live="polite" className="sr-only">
        {announced}
      </p>
    </>
  );
}

type HarvestRecordForm = ReturnType<typeof useForm<HarvestRecordFormInput, unknown, HarvestRecordFormValues>>;

function linkedTicketText(ticket: ChosenTicket): string {
  return [
    ticket.grain_merchant_name,
    `ticket ${ticket.code}`,
    formatCalendarDate(ticket.weighed_on),
    `líquido ${formatQuantity(ticket.net_grams, "kg")}`,
    `final ${formatQuantity(ticket.final_grams, "kg")}`,
  ]
    .filter(Boolean)
    .join(" · ");
}

function isSameTicket(one: ChosenTicket | null, other: ChosenTicket | null): boolean {
  if (one === null || other === null) return one === other;
  return (
    one.grain_merchant_id === other.grain_merchant_id &&
    one.code === other.code &&
    one.weighed_on === other.weighed_on &&
    one.net_grams === other.net_grams &&
    one.final_grams === other.final_grams
  );
}

function remainderNote({ uses, net }: TicketRemainder): string | null {
  if (uses.length === 0) return net === null ? HARVEST_FORM_TEXTS.ticketUsedUnknown : null;
  return net === null ? HARVEST_FORM_TEXTS.ticketAllUsed : HARVEST_FORM_TEXTS.ticketPartlyUsed;
}

function TicketStateAlert({ ticket }: { ticket: HarvestRecordTicket | null }) {
  if (ticket?.state !== "changed" && ticket?.state !== "gone") return null;
  return (
    <Alert variant="warning">
      <Info aria-hidden="true" />
      <AlertDescription>
        {ticket.state === "changed" ? HARVEST_FORM_TEXTS.ticketChanged : HARVEST_FORM_TEXTS.ticketGone}
      </AlertDescription>
    </Alert>
  );
}

function TicketLink({ form, record }: { form: HarvestRecordForm; record?: HarvestRecord }) {
  const saved = record?.ticket ?? null;
  const [remainder, setRemainder] = useState<TicketRemainder | null>(null);
  const [open, setOpen] = useState(false);
  const [status, setStatus] = useState("");
  const {
    field: { value: ticket },
  } = useController({ control: form.control, name: "ticket" });

  const note = remainder ? remainderNote(remainder) : null;

  const choose = (chosen: ChosenTicket, left: TicketRemainder) => {
    const options = { shouldDirty: true };
    form.setValue("ticket", chosen, options);
    form.setValue("harvestedOn", chosen.weighed_on, options);
    form.setValue("ticketCode", chosen.code, options);
    form.setValue("netUnit", "kg", options);
    form.setValue("netWeight", left.net, options);
    form.setValue("finalUnit", "kg", options);
    form.setValue("finalWeight", left.final, options);
    form.clearErrors(["harvestedOn", "ticketCode", "netWeight", "finalWeight"]);
    setRemainder(left);
    setStatus(remainderNote(left) ?? HARVEST_FORM_TEXTS.ticketFilled);
  };

  const unlink = () => {
    form.setValue("ticket", null, { shouldDirty: true });
    form.setFocus("ticketCode");
    setStatus(HARVEST_FORM_TEXTS.unlinked);
  };

  return (
    <div className="flex flex-col items-start gap-2">
      <Button type="button" variant="outline" className="max-sm:w-full" onClick={() => setOpen(true)}>
        {TICKET_DIALOG_TEXTS.open}
      </Button>
      {ticket ? (
        <>
          <p className="text-sm tabular-nums wrap-anywhere">
            {`${HARVEST_FORM_TEXTS.linkedTicket}: ${linkedTicketText(ticket)}`}
          </p>
          {note ? (
            <Alert variant="warning">
              <Info aria-hidden="true" />
              <AlertDescription>
                <p>{note}</p>
                {remainder?.uses.map((use) => (
                  <p key={use.harvest_record_id}>{ticketUseText(use)}</p>
                ))}
              </AlertDescription>
            </Alert>
          ) : null}
          {isSameTicket(ticket, saved) ? <TicketStateAlert ticket={saved} /> : null}
          <Button type="button" variant="outline" size="sm" onClick={unlink}>
            {HARVEST_FORM_TEXTS.unlink}
          </Button>
        </>
      ) : null}
      <p role="status" className="sr-only">
        {status}
      </p>
      <GrainMerchantTicketDialog open={open} recordId={record?.id} onOpenChange={setOpen} onChoose={choose} />
    </div>
  );
}

function CargoFields({ form, record }: { form: HarvestRecordForm; record?: HarvestRecord }) {
  return (
    <>
      <FormField
        control={form.control}
        name="ticketCode"
        label={HARVEST_FORM_TEXTS.ticket}
        optional
        description={HARVEST_FORM_TEXTS.ticketHelp}
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} type="text" autoComplete="off" inputMode="text" />
        )}
      />
      <TicketLink form={form} record={record} />
      <WeightFields form={form} />
      <FormField
        control={form.control}
        name="notes"
        label="Observações"
        optional
        render={({ field, controlProps }) => <Textarea {...controlProps} {...field} rows={2} />}
      />
    </>
  );
}

function PartnerPicker({
  form,
  onChosen,
}: {
  form: HarvestRecordForm;
  onChosen?: (name: string | null) => void;
}) {
  return (
    <FormField
      control={form.control}
      name="destination"
      label="Destino"
      optional
      render={({ field, controlProps }) => (
        <PartnerCombobox
          {...controlProps}
          ref={field.ref}
          typeFirst="grain_merchant"
          clearLabel="Sem destino"
          value={field.value}
          onChange={(next, partner) => {
            onChosen?.(partner?.name ?? null);
            field.onChange(next);
          }}
          onBlur={field.onBlur}
        />
      )}
    />
  );
}

function ticketBody({ grain_merchant_id, id }: ChosenTicket) {
  return id ? { grain_merchant_id, id } : undefined;
}

function CreateBody() {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const preset = usePresetPlanting();
  const { plantio } = preset;
  const [safra] = useQueryState("safra", parseAsString);
  const [today] = useState(() => todayInBrasilia());
  const schema = useMemo(() => harvestRecordFormSchema(today), [today]);
  const form = useForm<HarvestRecordFormInput, unknown, HarvestRecordFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(today, preset.planting, plantio === null ? safra : null),
  });
  const stepsKey = useFillFromPlanting(
    form,
    preset,
    (arrived) => defaultsOf(today, arrived, null),
    (typed, filled) => ({ ...typed, harvest: filled.harvest, planting: filled.planting }),
  );
  const register = useRegisterHarvestRecord();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_HARVEST_RECORD_PATH);
  const outcome = useRegisterOutcome();
  const confirmation = useHarvestConfirm(HARVEST_FORM_TEXTS.confirmSubmit);
  const answerLost = useRef(false);
  const cleared = useRef("");
  const [missing, setMissing] = useState<string | null>(null);
  const [status, setStatus] = useState("");
  const [addingTo, setAddingTo] = useState<Harvest | null>(null);
  const [destinationName, setDestinationName] = useState<string | null>(null);
  const canReadRecords = useCan("field_harvest:read");
  const leavePath = canReadRecords ? FARMING_PATHS.harvestRecords : "/";
  const canReadHarvests = useCan("harvest:read");
  const canReadFields = useCan("field:read");
  const canReadPartners = useCan("partner:read");
  const harvests = useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE }),
    enabled: canReadHarvests,
  });
  const values = useWatch({ control: form.control });
  const plantingId = values.planting ?? null;
  const chosen = useQuery({
    ...plantingQueryOptions(plantingId ?? ""),
    enabled: canReadFields && plantingId !== null,
  });
  const blockers = [
    ...(canReadHarvests ? [] : [HARVESTS_NO_PERMISSION]),
    ...(canReadFields ? [] : [PLANTINGS_NO_PERMISSION]),
    ...(harvests.isSuccess && harvests.data.data.length === 0 ? [HARVEST_FORM_TEXTS.noHarvest] : []),
  ];

  const refreshPickers = () => {
    setMissing(null);
    void Promise.all([
      queryClient.invalidateQueries({ queryKey: plantingKeys.all }),
      queryClient.invalidateQueries({ queryKey: harvestKeys.all }),
    ]);
  };

  const onSubmit = async (valid: HarvestRecordFormValues, context: StepSubmitContext) => {
    setMissing(null);
    let alreadySaved: boolean;
    try {
      ({ alreadySaved } = await confirmation.save({
        typed: JSON.stringify(valid),
        netGrams: valid.net_grams,
        netChanged: true,
        send: (confirmations) =>
          register.mutateAsync({
            answerLost: answerLost.current,
            planting_id: valid.planting_id,
            harvested_on: valid.harvested_on,
            net_grams: valid.net_grams,
            final_grams: valid.final_grams,
            ...(valid.destination_id ? { destination_id: valid.destination_id } : {}),
            ...(valid.ticket_code ? { ticket_code: valid.ticket_code } : {}),
            ...(valid.ticket ? { ticket: ticketBody(valid.ticket) } : {}),
            ...(valid.notes ? { notes: valid.notes } : {}),
            ...confirmations,
          }),
      }));
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error) && error.status === 404 && error.code === "not_found" && !error.field) {
        setMissing(error.message);
      }
      if (outcome.refusedAfterLeaving(error)) throw new ApiError({ status: 422, code: RENEWED_CODE, message: "" });
      throw error;
    }
    answerLost.current = false;
    outcome.saved(alreadySaved, HARVEST_FORM_TEXTS.done);
    const activeCompanyId = getActiveCompanyId();
    if (activeCompanyId && activeCompanyId !== companyId) {
      router.push(leavePath);
      return;
    }
    if (!context.another) {
      router.push(plantio ? plantingPath(plantio) : leavePath);
      return;
    }
    cleared.current = HARVEST_FORM_TEXTS.anotherAnnouncement.replace(
      HARVEST_FORM_TEXTS.done,
      alreadySaved ? ALREADY_SAVED_MESSAGE : HARVEST_FORM_TEXTS.done,
    );
    form.reset({
      ...form.getValues(),
      ticketCode: "",
      ticket: null,
      netWeight: null,
      finalWeight: null,
      notes: "",
    });
    window.setTimeout(() => form.setFocus("ticketCode"), 0);
  };

  const planting = plantingId === null ? null : (chosen.data ?? null);
  const contextLine = [
    planting ? plantingName(planting) : null,
    values.harvestedOn && isCalendarDate(values.harvestedOn) ? formatCalendarDate(values.harvestedOn) : null,
    destinationName,
  ]
    .filter(Boolean)
    .join(" · ");

  const steps: StepDefinition<HarvestRecordFormInput>[] = [
    {
      id: "origem",
      title: HARVEST_FORM_TEXTS.stepPlace,
      fields: ["harvest", "planting", "harvestedOn", "destination"],
      render: () => (
        <>
          <p className="text-sm text-muted-foreground">{HARVEST_RECORD_TEXTS.noStock}</p>
          <FormField
            control={form.control}
            name="harvest"
            label="Safra"
            render={({ field, controlProps }) => (
              <HarvestSelect
                {...controlProps}
                ref={field.ref}
                required={preset.absent || field.value !== null}
                value={field.value}
                pickDefault={(list) => pickHarvestInProgress(list, today)}
                onChange={(next) => {
                  if (next !== field.value && form.getValues("planting") !== null) {
                    form.setValue("planting", null);
                    setStatus(PLANTING_CLEARED_TEXT);
                  }
                  field.onChange(next);
                }}
                onBlur={field.onBlur}
              />
            )}
          />
          <FormField
            control={form.control}
            name="planting"
            label="Talhão"
            render={({ field, controlProps }) =>
              preset.firstLoad ? (
                <Skeleton data-testid="planting-preset-skeleton" className="h-11 w-full md:h-10" />
              ) : (
                <PlantingCombobox
                  {...controlProps}
                  ref={field.ref}
                  harvestId={values.harvest ?? null}
                  value={field.value}
                  onAddPlanting={() => {
                    const harvest = harvests.data?.data.find((each) => each.id === values.harvest);
                    if (harvest) setAddingTo(harvest);
                  }}
                  onChange={(next, picked) => {
                    if (picked) queryClient.setQueryData(plantingQueryOptions(picked.id).queryKey, picked);
                    field.onChange(next);
                  }}
                  onBlur={field.onBlur}
                />
              )
            }
          />
          <FormField
            control={form.control}
            name="harvestedOn"
            label="Data da colheita"
            render={({ field, controlProps }) => (
              <DateInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
              />
            )}
          />
          {canReadPartners ? (
            <PartnerPicker form={form} onChosen={setDestinationName} />
          ) : (
            <p className="text-sm text-muted-foreground">{PARTNERS_NO_PERMISSION}</p>
          )}
          <p role="status" className="sr-only">
            {status}
          </p>
        </>
      ),
    },
    {
      id: "carga",
      title: HARVEST_FORM_TEXTS.stepLoad,
      fields: ["ticketCode", "netWeight", "finalWeight", "notes"],
      render: () => (
        <>
          <EarlierRecordActions
            href={canReadRecords ? FARMING_PATHS.harvestRecords : undefined}
            label="Ver colheitas"
            onRegisterAsNew={() => {
              renewKey();
              answerLost.current = false;
            }}
          />
          {contextLine ? <p className="text-sm text-muted-foreground">{contextLine}</p> : null}
          <CargoFields form={form} />
        </>
      ),
    },
  ];

  return (
    <>
      {blockers.length > 0 ? (
        <Alert variant="info" role="status" className="mb-4">
          <Info aria-hidden="true" />
          <AlertDescription>{blockers.join(" ")}</AlertDescription>
        </Alert>
      ) : null}
      {missing ? (
        <Alert variant="destructive" className="mb-4">
          <AlertDescription className="flex flex-wrap items-center justify-between gap-2">
            <span>{missing}</span>
            <Button type="button" variant="outline" size="sm" onClick={refreshPickers}>
              {HARVEST_FORM_TEXTS.refresh}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      {preset.failure ? <ErrorAlert message={preset.failure} onRetry={preset.retry} className="mb-4" /> : null}
      <StepForm
        key={stepsKey}
        form={form}
        steps={steps}
        mode="steps"
        formId="colheita"
        draftVersion={1}
        submitLabel={HARVEST_FORM_TEXTS.submit}
        pendingLabel={HARVEST_FORM_TEXTS.pending}
        onSubmit={onSubmit}
        onCancel={() => router.push(plantio ? plantingPath(plantio) : leavePath)}
        apiErrors={API_ERRORS}
        another={{
          label: HARVEST_FORM_TEXTS.another,
          pendingLabel: HARVEST_FORM_TEXTS.pending,
          announcement: () => cleared.current,
        }}
        hasPreset={!preset.absent}
        submitDisabled={blockers.length > 0 || (preset.loading && plantingId === null)}
      />
      {confirmation.dialog}
      <PlantingDialog
        mode={addingTo ? { kind: "from-harvest", harvest: addingTo } : null}
        onClose={() => setAddingTo(null)}
        onSaved={(created) => {
          if (!created) return;
          form.setValue("planting", created.id, { shouldValidate: true });
          queryClient.setQueryData(plantingQueryOptions(created.id).queryKey, created);
        }}
      />
    </>
  );
}

function CreateLoader() {
  const canReadRecords = useCan("field_harvest:read");
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={HARVEST_FORM_TEXTS.title}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: HARVEST_FORM_TEXTS.list, href: canReadRecords ? FARMING_PATHS.harvestRecords : undefined }]}
            current={HARVEST_FORM_TEXTS.title}
          />
        }
      />
      <CreateBody />
    </div>
  );
}

export function HarvestRecordCreatePage() {
  const canCreate = useCan("field_harvest:create");
  const companyId = useActiveCompany()?.company.id;
  return canCreate ? <CreateLoader key={companyId} /> : <ForbiddenState />;
}

function changedBody(record: HarvestRecord, valid: HarvestRecordFormValues): UpdateHarvestRecordBody {
  return {
    ...(valid.harvested_on !== record.harvested_on ? { harvested_on: valid.harvested_on } : {}),
    ...(valid.destination_id !== record.destination_id ? { destination_id: valid.destination_id } : {}),
    ...(valid.ticket_code !== record.ticket_code ? { ticket_code: valid.ticket_code } : {}),
    ...(isSameTicket(valid.ticket, record.ticket)
      ? {}
      : { ticket: valid.ticket ? ticketBody(valid.ticket) : null }),
    ...(valid.net_grams !== record.net_grams ? { net_grams: valid.net_grams } : {}),
    ...(valid.final_grams !== record.final_grams ? { final_grams: valid.final_grams } : {}),
    ...(valid.notes !== record.notes ? { notes: valid.notes } : {}),
  };
}

function EditForm({ record, onRefresh }: { record: HarvestRecord; onRefresh: () => void }) {
  const router = useFormRouter();
  const canDelete = useCan("field_harvest:delete");
  const canCreate = useCan("field_harvest:create");
  const canReadHarvests = useCan("harvest:read");
  const canReadFields = useCan("field:read");
  const canRedo = canDelete && canCreate && canReadHarvests && canReadFields;
  const [today] = useState(() => todayInBrasilia());
  const schema = useMemo(
    () => harvestRecordFormSchema(today, { savedNetGrams: record.net_grams }),
    [today, record.net_grams],
  );
  const form = useForm<HarvestRecordFormInput, unknown, HarvestRecordFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: recordDefaults(record),
  });
  const update = useUpdateHarvestRecord(record.id);
  const confirmation = useHarvestConfirm(HARVEST_FORM_TEXTS.confirmSave);
  const [conflict, setConflict] = useState<string | null>(null);
  const [missing, setMissing] = useState<string | null>(null);

  const onSubmit = async (valid: HarvestRecordFormValues) => {
    setConflict(null);
    setMissing(null);
    try {
      await confirmation.save({
        typed: JSON.stringify(valid),
        netGrams: valid.net_grams,
        netChanged: valid.net_grams !== record.net_grams,
        send: (confirmations) => update.mutateAsync({ ...changedBody(record, valid), ...confirmations }),
      });
    } catch (error) {
      if (isApiError(error) && error.status === 409) setConflict(error.message);
      if (isApiError(error) && error.status === 404 && error.code === "not_found" && !error.field) {
        setMissing(error.message);
      }
      throw error;
    }
    notify.success(HARVEST_FORM_TEXTS.saved);
    router.push(FARMING_PATHS.harvestRecords);
  };

  const steps: StepDefinition<HarvestRecordFormInput>[] = [
    {
      id: "origem",
      title: HARVEST_FORM_TEXTS.stepPlace,
      fields: ["harvestedOn", "destination"],
      render: () => (
        <>
          <LabeledValueList>
            <LabeledValue label="Safra" value={harvestSeasonName(record)} />
            <LabeledValue label="Talhão" value={harvestFieldName(record)} />
          </LabeledValueList>
          <p className="text-sm text-muted-foreground">{HARVEST_FORM_TEXTS.fixedField(canRedo)}</p>
          <FormField
            control={form.control}
            name="harvestedOn"
            label="Data da colheita"
            render={({ field, controlProps }) => (
              <DateInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
              />
            )}
          />
          <PartnerPicker form={form} />
        </>
      ),
    },
    {
      id: "carga",
      title: HARVEST_FORM_TEXTS.stepLoad,
      fields: ["ticketCode", "netWeight", "finalWeight", "notes"],
      render: () => <CargoFields form={form} record={record} />,
    },
  ];

  return (
    <>
      {conflict || missing ? (
        <Alert variant="destructive" className="mb-4">
          <AlertDescription className="flex flex-wrap items-center justify-between gap-2">
            <span>{conflict ?? missing}</span>
            <Button type="button" variant="outline" size="sm" onClick={onRefresh}>
              {conflict ? "Atualizar" : HARVEST_FORM_TEXTS.refresh}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      <StepForm
        form={form}
        steps={steps}
        mode="page"
        formId="colheita-edicao"
        draftVersion={1}
        submitLabel={HARVEST_FORM_TEXTS.save}
        pendingLabel={HARVEST_FORM_TEXTS.saving}
        onSubmit={onSubmit}
        onCancel={() => router.push(FARMING_PATHS.harvestRecords)}
        apiErrors={API_ERRORS}
      />
      {confirmation.dialog}
    </>
  );
}

function ReadOnlyView({ record }: { record: HarvestRecord }) {
  const router = useRouter();
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{HARVEST_FORM_TEXTS.readOnly}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label="Safra" value={harvestSeasonName(record)} />
        <LabeledValue label="Talhão" value={harvestFieldName(record)} />
        <LabeledValue label="Data da colheita" value={formatCalendarDate(record.harvested_on)} />
        <LabeledValue label="Destino" value={record.destination_name} />
        <LabeledValue label={HARVEST_FORM_TEXTS.ticket} value={record.ticket_code} />
        {record.ticket ? (
          <LabeledValue label={HARVEST_FORM_TEXTS.linkedTicket} value={linkedTicketText(record.ticket)} />
        ) : null}
        <LabeledValue label={HARVEST_FORM_TEXTS.net} value={formatQuantity(record.net_grams, "kg")} />
        <LabeledValue
          label={HARVEST_FORM_TEXTS.final}
          value={`${formatQuantity(record.final_grams, "kg")} (${formatQuantity(record.final_grams, "sc")})`}
        />
        <LabeledValue label="Observações" value={record.notes} />
      </LabeledValueList>
      <TicketStateAlert ticket={record.ticket} />
      <div>
        <Button type="button" variant="outline" onClick={() => router.push(FARMING_PATHS.harvestRecords)}>
          {HARVEST_FORM_TEXTS.back}
        </Button>
      </div>
    </div>
  );
}

function EditView({ record, onRefresh }: { record: HarvestRecord; onRefresh: () => void }) {
  const router = useRouter();
  const canUpdate = useCan("field_harvest:update");
  const canDelete = useCan("field_harvest:delete");
  const [removing, setRemoving] = useState(false);
  const heading = `${HARVEST_FORM_TEXTS.editTitle} de ${formatCalendarDate(record.harvested_on)}`;
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={heading} />
      <PageHeader
        title={heading}
        description={`${harvestFieldName(record)} · ${harvestSeasonName(record)}`}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: HARVEST_FORM_TEXTS.list, href: FARMING_PATHS.harvestRecords }]}
            current={heading}
          />
        }
        actions={
          canDelete ? (
            <Button type="button" variant="outline" onClick={() => setRemoving(true)}>
              {HARVEST_FORM_TEXTS.removeRecord}
            </Button>
          ) : null
        }
      />
      {canUpdate ? <EditForm key={record.id} record={record} onRefresh={onRefresh} /> : <ReadOnlyView record={record} />}
      <RemoveHarvestRecordDialog
        record={removing ? record : null}
        onClose={() => setRemoving(false)}
        onRemoved={() => router.push(FARMING_PATHS.harvestRecords)}
      />
    </div>
  );
}

function EditLoader({ id }: { id: string }) {
  const record = useQuery(harvestRecordQueryOptions(id));
  if (record.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageBreadcrumb
          trail={[{ label: HARVEST_FORM_TEXTS.list, href: FARMING_PATHS.harvestRecords }]}
          current={HARVEST_FORM_TEXTS.editTitle}
        />
        <Skeleton className="mt-6 h-48" />
      </div>
    );
  }
  if (record.isLoadingError && isApiError(record.error) && record.error.status === 403) return <ForbiddenState />;
  if (record.isLoadingError && isApiError(record.error) && record.error.status === 404) {
    return <NotFoundState listName="colheitas" listHref={FARMING_PATHS.harvestRecords} />;
  }
  if (!record.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title={HARVEST_FORM_TEXTS.editTitle} />
        <ErrorAlert message={errorMessage(record.error)} onRetry={() => void record.refetch()} />
      </div>
    );
  }
  return <EditView record={record.data} onRefresh={() => void record.refetch({ throwOnError: true }).catch(sayReadError)} />;
}

export function HarvestRecordPage({ id }: { id: string }) {
  const canRead = useCan("field_harvest:read");
  return canRead ? <EditLoader id={id} /> : <ForbiddenState />;
}
